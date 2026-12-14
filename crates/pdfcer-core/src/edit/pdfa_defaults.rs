//! PDF/A colour the output intent does not cover: `DeviceRGB` converted to
//! the intent through a supplied converter, and at PDF/A-2 and -3 default
//! colour spaces. With the latter, a device family the output intent
//! does not cover becomes device-independent through a `/Default*` entry
//! (ISO 19005-2 §6.2.4.3; spec RAG `pdfa__req__output_intent_colour.md`
//! PAI-CS-4 to CS-6). The lookup is per resource dictionary (ISO 32000-2
//! §8.6.5.6, RAG `DEF-4`), so every dictionary gets the entry: pages and
//! page-tree nodes, forms, tiling patterns and Type 3 fonts alike. A
//! dictionary whose content never paints the family is unaffected by it.

use super::{CommandKind, EditError, EditSession};
use crate::editable::EditableSource;
use crate::object::{Dict, Name, ObjId, Object};
use crate::preflight::walk::{self, Event};
use crate::preflight::{
    ColourFamily, PdfaConversion, PdfaConversionReport, PdfaIntent, PdfaLevel, pdfa_intent_space,
};
use crate::prepress::{ColourConversion, ColourConverter, ColourDestination, ConvertScope};
use crate::view::DocumentView;
use pdfcer_preflight::verbs::name;
use std::collections::{BTreeMap, BTreeSet};

/// One device family: its label, `Default*` key, ICC data colour space and
/// component count.
struct Family {
    family: ColourFamily,
    label: &'static str,
    key: &'static [u8],
    space: &'static [u8; 4],
    n: i64,
}

const FAMILIES: [Family; 3] = [
    Family {
        family: ColourFamily::DeviceRgb,
        label: "DeviceRGB",
        key: b"DefaultRGB",
        space: b"RGB ",
        n: 3,
    },
    Family {
        family: ColourFamily::DeviceCmyk,
        label: "DeviceCMYK",
        key: b"DefaultCMYK",
        space: b"CMYK",
        n: 4,
    },
    Family {
        family: ColourFamily::DeviceGray,
        label: "DeviceGray",
        key: b"DefaultGray",
        space: b"GRAY",
        n: 1,
    },
];

impl EditSession {
    /// Install [`PdfaConversion::default_profiles`] for each device family
    /// the document paints and its PDF/A output intent does not cover.
    pub(super) fn settle_pdfa_defaults(
        &mut self,
        level: PdfaLevel,
        conversion: &PdfaConversion,
        report: &mut PdfaConversionReport,
    ) -> Result<(), EditError> {
        if conversion.default_profiles.is_empty() {
            return Ok(());
        }
        let (intent, used) = {
            let view = self.view();
            (pdfa_intent_space(&view), used_families(&view))
        };
        let mut wanted = Vec::new();
        for f in &FAMILIES {
            if !used.contains(&f.family) || covered(intent, f) {
                continue;
            }
            let Some(icc) = conversion
                .default_profiles
                .iter()
                .find(|p| p.get(16..20) == Some(f.space.as_slice()))
            else {
                continue;
            };
            if level == PdfaLevel::A1b {
                report.disclosures.push(format!(
                    "The /{} profile was not used: whether a default colour space satisfies \
                     PDF/A-1 is not sourced.",
                    String::from_utf8_lossy(f.key)
                ));
                continue;
            }
            if let Some(problem) = profile_problem(icc) {
                report.disclosures.push(format!(
                    "The /{} profile was not used: {problem}.",
                    String::from_utf8_lossy(f.key)
                ));
                continue;
            }
            wanted.push((f, icc.as_slice()));
        }
        if wanted.is_empty() {
            return Ok(());
        }
        let mut objects = Vec::new();
        let mut entries = Vec::new();
        for (f, icc) in wanted {
            let id = ObjId::new(self.alloc_number()?, 0);
            objects.push(self.profile_stream(id, icc, f.n));
            entries.push((
                f.key,
                Object::Array(vec![name(b"ICCBased"), Object::Reference(id)]),
            ));
            let label = crate::prepress::describe_profile(icc).unwrap_or_else(|| "Custom".into());
            report.disclosures.push(format!(
                "{} now renders through \"{label}\" as /{}.",
                f.label,
                String::from_utf8_lossy(f.key)
            ));
        }
        let (edits, dictionaries) = self.default_space_edits(&entries);
        report.steps.push(format!(
            "Added {} default colour space(s) to {dictionaries} resource dictionar{}.",
            entries.len(),
            if dictionaries == 1 { "y" } else { "ies" }
        ));
        for (id, after) in edits {
            objects.push(self.write_of(id, after));
        }
        self.commit_writes(CommandKind::ConvertToPdfa, objects);
        Ok(())
    }

    /// Convert painted `DeviceRGB` the PDF/A output intent does not cover
    /// to the intent's profile through `converter`, unless a
    /// [`PdfaConversion::default_profiles`] entry will cover it at 2b/3b.
    /// Uncovered `DeviceCMYK` beside a non-CMYK intent converts the same
    /// way when a CMYK profile was supplied, read as that profile's device
    /// values (PAI-CS-5); without one it is disclosed and left.
    pub(super) fn convert_pdfa_colours(
        &mut self,
        level: PdfaLevel,
        conversion: &PdfaConversion,
        converter: Option<&dyn ColourConverter>,
        report: &mut PdfaConversionReport,
    ) -> Result<(), EditError> {
        let (intent, used) = {
            let view = self.view();
            (pdfa_intent_space(&view), used_families(&view))
        };
        let PdfaIntent::Space(space) = intent else {
            return Ok(());
        };
        let supplied = |f: &Family| {
            conversion
                .default_profiles
                .iter()
                .find(|p| p.get(16..20) == Some(f.space.as_slice()))
        };
        let defaulted = |f: &Family| level != PdfaLevel::A1b && supplied(f).is_some();
        let [rgb, cmyk, _] = &FAMILIES;
        let rgb_due = used.contains(&rgb.family) && &space != rgb.space && !defaulted(rgb);
        let cmyk_due = used.contains(&cmyk.family) && &space != cmyk.space && !defaulted(cmyk);
        let cmyk_source = supplied(cmyk).filter(|_| cmyk_due).cloned();
        if cmyk_due && cmyk_source.is_none() {
            report.disclosures.push(
                "DeviceCMYK is painted and the output intent is not CMYK; no CMYK profile \
                 was supplied to read it through, so it was left."
                    .to_owned(),
            );
        }
        if !rgb_due && cmyk_source.is_none() {
            return Ok(());
        }
        let Some(converter) = converter else {
            report.disclosures.push(
                "Device colour is painted that the output intent does not cover; no colour \
                 converter was supplied, so it was left."
                    .to_owned(),
            );
            return Ok(());
        };
        let inferred_cmyk = cmyk_source.is_some();
        let mut colours = ColourConversion::new(ColourDestination::OutputIntent);
        colours.icc_rgb = false;
        colours.cal_rgb = false;
        colours.lab = false;
        colours.device_rgb = rgb_due;
        colours.device_cmyk = cmyk_source;
        let done = self.convert_colours(&ConvertScope::All, &colours, converter)?;
        let what = match (rgb_due, inferred_cmyk) {
            (true, true) => "DeviceRGB and DeviceCMYK",
            (false, _) => "DeviceCMYK",
            (true, false) => "DeviceRGB",
        };
        report.steps.push(format!(
            "Converted {what} to the output intent's profile ({} object(s) changed).",
            done.changed.len()
        ));
        for u in &done.unconverted {
            report.disclosures.push(match u.object {
                Some(id) => format!("Not converted, {id} R: {}", u.reason),
                None => format!("Not converted: {}", u.reason),
            });
        }
        report.disclosures.extend(done.disclosures.iter().cloned());
        report.colours = Some(done);
        Ok(())
    }

    /// The objects changed by adding `entries` to every resource
    /// dictionary's `/ColorSpace`, and how many dictionaries were reached.
    fn default_space_edits(&self, entries: &[(&[u8], Object)]) -> (BTreeMap<ObjId, Object>, usize) {
        let mut shared = BTreeSet::new();
        let mut holders = Vec::new();
        for id in self.object_ids() {
            match self
                .value(id)
                .and_then(Object::as_dict)
                .and_then(|d| d.get(b"Resources"))
            {
                Some(Object::Reference(r)) => {
                    shared.insert(*r);
                }
                Some(Object::Dict(_)) => holders.push(id),
                _ => {}
            }
        }
        let reached = shared.len() + holders.len();
        let mut edits = BTreeMap::new();
        let mut colour_dicts = BTreeSet::new();
        for id in shared {
            let Some(mut obj) = self.value(id).cloned() else {
                continue;
            };
            if let Some(res) = dict_mut(&mut obj)
                && add_to_resources(res, entries, &mut colour_dicts)
            {
                edits.insert(id, obj);
            }
        }
        for id in holders {
            let Some(mut obj) = self.value(id).cloned() else {
                continue;
            };
            let res = dict_mut(&mut obj).and_then(|d| entry_mut(d, b"Resources"));
            if let Some(Object::Dict(res)) = res
                && add_to_resources(res, entries, &mut colour_dicts)
            {
                edits.insert(id, obj);
            }
        }
        for id in colour_dicts {
            let Some(mut obj) = edits.get(&id).or_else(|| self.value(id)).cloned() else {
                continue;
            };
            if dict_mut(&mut obj).is_some_and(|cs| insert_missing(cs, entries)) {
                edits.insert(id, obj);
            }
        }
        (edits, reached)
    }
}

/// Every device family any page paints, through forms, patterns and
/// annotation appearances.
fn used_families(view: &DocumentView<'_>) -> Vec<ColourFamily> {
    let mut used = Vec::new();
    let Ok(pages) = crate::page_tree::pages_in(view.graph()) else {
        return used;
    };
    for page in &pages {
        for (_, event) in walk::page_events(view, page) {
            if let Event::Colour(u) = event
                && !used.contains(&u.family)
            {
                used.push(u.family);
            }
        }
    }
    used
}

/// Whether the PDF/A output intent covers `f`: any intent covers grey; RGB
/// and CMYK need a profile of their own space. An unreadable profile counts
/// as covering, so nothing is added on a guess.
fn covered(intent: PdfaIntent, f: &Family) -> bool {
    match intent {
        PdfaIntent::Absent => false,
        PdfaIntent::Unread => true,
        PdfaIntent::Space(s) => f.family == ColourFamily::DeviceGray || &s == f.space,
    }
}

/// Why `icc` cannot be a PDF/A-2 input profile (PAI-CS-2), if it cannot.
fn profile_problem(icc: &[u8]) -> Option<String> {
    if icc.len() < 128 {
        return Some("it is too short to be an ICC profile".to_owned());
    }
    if !matches!(icc.get(12..16), Some(b"prtr" | b"mntr" | b"scnr" | b"spac")) {
        return Some("its device class is not input, display, output or colour space".to_owned());
    }
    let major = icc.get(8).copied().unwrap_or(0);
    (major >= 5).then(|| format!("it is ICC version {major}, which PDF/A-2 and -3 do not allow"))
}

/// Add `entries` to `res`'s `/ColorSpace` when it is direct, or queue the
/// indirect one; true when `res` itself changed. A `/ColorSpace` that is
/// neither a dictionary nor a reference is left alone.
fn add_to_resources(
    res: &mut Dict,
    entries: &[(&[u8], Object)],
    colour_dicts: &mut BTreeSet<ObjId>,
) -> bool {
    match entry_mut(res, b"ColorSpace") {
        Some(Object::Reference(r)) => {
            colour_dicts.insert(*r);
            false
        }
        Some(Object::Dict(cs)) => insert_missing(cs, entries),
        Some(_) => false,
        None => {
            let mut cs = Dict::new();
            insert_missing(&mut cs, entries);
            res.insert(Name::from(b"ColorSpace"), Object::Dict(cs));
            true
        }
    }
}

/// Insert each entry `cs` lacks; an existing `Default*` is kept.
fn insert_missing(cs: &mut Dict, entries: &[(&[u8], Object)]) -> bool {
    let mut changed = false;
    for (key, value) in entries {
        if !cs.contains_key(key) {
            cs.insert(Name::from(*key), value.clone());
            changed = true;
        }
    }
    changed
}

fn dict_mut(obj: &mut Object) -> Option<&mut Dict> {
    match obj {
        Object::Dict(d) => Some(d),
        Object::Stream(s) => Some(&mut s.dict),
        _ => None,
    }
}

fn entry_mut<'d>(dict: &'d mut Dict, key: &[u8]) -> Option<&'d mut Object> {
    dict.0
        .iter_mut()
        .find(|(k, _)| k.as_bytes() == key)
        .map(|(_, v)| v)
}
