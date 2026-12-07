//! The annotation step of [`EditSession::convert_to_pdfa`]: annotation
//! flags and the shape of the appearance dictionary (spec RAG
//! `pdfa__req__interactive.md` rows IA-1 to IA-10).
//!
//! A changed `/AP` is written as a direct dictionary on the annotation, so
//! an appearance dictionary shared with another annotation is never edited.

use super::{CommandKind, EditError, EditSession};
use crate::object::{Dict, Name, ObjId, Object};
use crate::preflight::{PdfaConversionReport, PdfaLevel, annotation_subtype_permitted};
use std::collections::HashSet;

const INVISIBLE: i64 = 1;
const HIDDEN: i64 = 2;
const PRINT: i64 = 4;
const NO_VIEW: i64 = 32;
const TOGGLE_NO_VIEW: i64 = 256;

/// `/Parent` links followed to find an inherited `/FT`.
const MAX_PARENTS: usize = 32;

/// What the step changed, counted per annotation.
#[derive(Default)]
struct Tally {
    flagged: usize,
    revealed: usize,
    opaque: usize,
    trimmed: usize,
    wrapped: usize,
    picked: usize,
    unpicked: Vec<String>,
}

impl EditSession {
    /// Make every page annotation's `/F` and `/AP` conform to `level`, as
    /// one commit, and report it (rule 4: annotations made visible and
    /// appearance states removed are disclosed).
    pub(super) fn settle_pdfa_annotations(
        &mut self,
        level: PdfaLevel,
        report: &mut PdfaConversionReport,
    ) -> Result<(), EditError> {
        let mut tally = Tally::default();
        let mut writes = Vec::new();
        let mut seen = HashSet::new();
        for page in self.pages()? {
            let Some(page_dict) = self.value(page.id).and_then(Object::as_dict) else {
                continue;
            };
            let Some(annots) = page_dict.get(b"Annots") else {
                continue;
            };
            let (holder, items) = match annots {
                Object::Reference(id) => match self.value(*id) {
                    Some(Object::Array(items)) => (Some(*id), items),
                    _ => continue,
                },
                Object::Array(items) => (None, items),
                _ => continue,
            };
            let mut direct_changed = false;
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                match item {
                    Object::Reference(id) => {
                        let settled = seen
                            .insert(*id)
                            .then(|| self.value(*id).and_then(Object::as_dict))
                            .flatten()
                            .and_then(|d| self.settle_annotation(level, d, &mut tally));
                        if let Some(d) = settled {
                            writes.push(self.write_of(*id, Object::Dict(d)));
                        }
                        out.push(item.clone());
                    }
                    Object::Dict(d) => match self.settle_annotation(level, d, &mut tally) {
                        Some(new) => {
                            direct_changed = true;
                            out.push(Object::Dict(new));
                        }
                        None => out.push(item.clone()),
                    },
                    other => out.push(other.clone()),
                }
            }
            if direct_changed {
                writes.push(match holder {
                    Some(id) => self.write_of(id, Object::Array(out)),
                    None => {
                        let mut d = page_dict.clone();
                        d.insert(Name::from(b"Annots"), Object::Array(out));
                        self.write_of(page.id, Object::Dict(d))
                    }
                });
            }
        }
        self.commit_writes(CommandKind::ConvertToPdfa, writes);
        tally.report(report);
        Ok(())
    }

    /// IA-7: write the look pdfcer draws as the `/AP` of every markup
    /// annotation with none ([`Self::bake_missing_appearances`]), disclosed
    /// as inferred. Runs before IA-1/2, so a forbidden one is burned rather
    /// than deleted. One that cannot be derived is left for the validation.
    pub(super) fn bake_pdfa_appearances(
        &mut self,
        report: &mut PdfaConversionReport,
    ) -> Result<(), EditError> {
        let outcome = self.bake_missing_appearances(Default::default())?;
        if outcome.baked.is_empty() {
            return Ok(());
        }
        let n = outcome.baked.len();
        report
            .steps
            .push(format!("Generated {n} missing annotation appearance(s)."));
        report.disclosures.push(format!(
            "{n} annotation(s) had no appearance; pdfcer generated one from the annotation's \
             own geometry and colours, the look it already drew on screen."
        ));
        for b in &outcome.baked {
            if b.rect_changed {
                report.disclosures.push(format!(
                    "The /Rect of /{} {} R was widened to hold its generated appearance.",
                    b.subtype, b.annot_id
                ));
            }
            for note in &b.notes {
                report
                    .disclosures
                    .push(format!("/{} {} R: {note}", b.subtype, b.annot_id));
            }
        }
        Ok(())
    }

    /// IA-1, IA-2: burn each annotation of a subtype `level` forbids into
    /// its page ([`Self::flatten_annotations`]), or delete it when it cannot
    /// be burned; both disclosed. A direct one is left and disclosed.
    pub(super) fn remove_forbidden_annotations(
        &mut self,
        level: PdfaLevel,
        report: &mut PdfaConversionReport,
    ) -> Result<(), EditError> {
        let mut burned = 0;
        let mut popups = 0;
        for (index, page) in self.pages()?.into_iter().enumerate() {
            let forbidden: Vec<(Option<ObjId>, Vec<u8>)> = self
                .page_annots(page.id)
                .iter()
                .filter_map(|item| {
                    let d = self.deref(item)?.as_dict()?;
                    let subtype = self.name_of(d, b"Subtype").unwrap_or_default();
                    (!annotation_subtype_permitted(level.part(), &subtype))
                        .then(|| (item.as_reference(), subtype))
                })
                .collect();
            for (id, subtype) in forbidden {
                let what = format!("A /{} annotation", String::from_utf8_lossy(&subtype));
                let Some(id) = id else {
                    report.disclosures.push(format!(
                        "{what} on page {} is forbidden but is a direct object; it was left.",
                        index + 1
                    ));
                    continue;
                };
                match self
                    .annotations_mut()
                    .flatten_annotations(index, Some(&[id]))
                {
                    Ok(outcome) => {
                        burned += outcome.flattened;
                        popups += outcome.popups_removed;
                    }
                    Err(EditError::AnnotationNotFlattenable { reason, .. }) => {
                        let line = match self.annotations_mut().delete_annotation(id) {
                            Ok(_) => format!(
                                "{what} ({id} R) is forbidden and was deleted: it could not be \
                                 burned into the page because {reason}."
                            ),
                            Err(e) => format!("{what} ({id} R) is forbidden and was left: {e}."),
                        };
                        report.disclosures.push(line);
                    }
                    Err(e) => report
                        .disclosures
                        .push(format!("{what} ({id} R) is forbidden and was left: {e}.")),
                }
            }
        }
        if burned > 0 {
            report.steps.push(format!(
                "Burned {burned} annotation(s) of a subtype PDF/A forbids into the page."
            ));
            report.disclosures.push(format!(
                "{burned} annotation(s) of a forbidden subtype are now page content, no \
                 longer annotations; {popups} pop-up(s) went with them."
            ));
        }
        Ok(())
    }

    /// The page's `/Annots` entries, through one reference.
    pub(super) fn page_annots(&self, page: ObjId) -> Vec<Object> {
        let annots = self
            .value(page)
            .and_then(Object::as_dict)
            .and_then(|d| d.get(b"Annots"));
        match annots.and_then(|o| self.deref(o)) {
            Some(Object::Array(items)) => items.clone(),
            _ => Vec::new(),
        }
    }

    /// `annot` with its `/F` and `/AP` settled; `None` when unchanged.
    fn settle_annotation(&self, level: PdfaLevel, annot: &Dict, t: &mut Tally) -> Option<Dict> {
        let mut out = annot.clone();
        let opacity_changed = level.part() == 1 && self.settle_opacity(&mut out, t);
        let flags_changed = self.settle_flags(level, &mut out, t);
        let ap_changed = self.settle_appearance(&mut out, t);
        (opacity_changed || flags_changed || ap_changed).then_some(out)
    }

    /// IA-3 (1b): `/CA` absent or 1.0; a translucent annotation is made
    /// opaque (disclosed: its appearance changes).
    fn settle_opacity(&self, a: &mut Dict, t: &mut Tally) -> bool {
        let ca = a
            .get(b"CA")
            .and_then(|o| self.deref(o))
            .and_then(Object::as_number);
        if ca.is_none_or(|v| v >= 1.0) {
            return false;
        }
        a.insert(Name::from(b"CA"), Object::Real(1.0));
        t.opaque += 1;
        true
    }

    /// IA-4 (1b), IA-5 and IA-6 (2b/3b): `/F` present with Print set and
    /// the hiding flags clear. A Popup without `/F` is exempt at 2b/3b.
    fn settle_flags(&self, level: PdfaLevel, a: &mut Dict, t: &mut Tally) -> bool {
        let flags = a
            .get(b"F")
            .and_then(|o| self.deref(o))
            .and_then(Object::as_int);
        let popup = self.name_of(a, b"Subtype").as_deref() == Some(b"Popup".as_slice());
        if flags.is_none() && popup && level.part() > 1 {
            return false;
        }
        let f = flags.unwrap_or(0);
        let mut hiding = INVISIBLE | HIDDEN | NO_VIEW;
        if level.part() > 1 {
            hiding |= TOGGLE_NO_VIEW;
        }
        let new = (f | PRINT) & !hiding;
        if flags == Some(new) {
            return false;
        }
        if f & (INVISIBLE | HIDDEN | NO_VIEW) != 0 {
            t.revealed += 1;
        }
        t.flagged += 1;
        a.insert(Name::from(b"F"), Object::Integer(new));
        true
    }

    /// IA-8 to IA-10: `/AP` holds only `/N`; a button's `/N` is a state
    /// dictionary, every other annotation's `/N` a stream.
    fn settle_appearance(&self, a: &mut Dict, t: &mut Tally) -> bool {
        let Some(mut ap) = a
            .get(b"AP")
            .and_then(|o| self.deref(o))
            .and_then(Object::as_dict)
            .cloned()
        else {
            return false;
        };
        let mut changed = false;
        if ap.len() > 1 || !ap.contains_key(b"N") {
            let extra: Vec<Name> = ap
                .iter()
                .map(|(k, _)| k.clone())
                .filter(|k| k.as_bytes() != b"N")
                .collect();
            if !extra.is_empty() {
                for k in &extra {
                    ap.remove(k.as_bytes());
                }
                t.trimmed += 1;
                changed = true;
            }
        }
        if let Some(n) = ap.get(b"N").cloned()
            && let Some(new) = self.settle_normal(a, &n, t)
        {
            ap.insert(Name::from(b"N"), new);
            changed = true;
        }
        if changed {
            a.insert(Name::from(b"AP"), Object::Dict(ap));
        }
        changed
    }

    /// The `/N` entry `n` reshaped for IA-9 / IA-10; `None` when it
    /// already conforms or cannot be settled (the latter is disclosed).
    fn settle_normal(&self, a: &mut Dict, n: &Object, t: &mut Tally) -> Option<Object> {
        let button = self.name_of(a, b"Subtype").as_deref() == Some(b"Widget".as_slice())
            && self.field_type(a).as_deref() == Some(b"Btn".as_slice());
        match (button, self.deref(n)?) {
            (true, Object::Stream(_)) => {
                let state = self
                    .name_of(a, b"AS")
                    .or_else(|| self.name_of(a, b"V"))
                    .unwrap_or_else(|| b"Off".to_vec());
                if !a.contains_key(b"AS") {
                    a.insert(
                        Name::from(b"AS"),
                        Object::Name(Name::from(state.as_slice())),
                    );
                }
                let mut states = Dict::new();
                states.insert(Name::from(state.as_slice()), n.clone());
                t.wrapped += 1;
                Some(Object::Dict(states))
            }
            (false, Object::Dict(states)) => {
                let picked = match self.name_of(a, b"AS") {
                    Some(s) => states.get(&s).cloned(),
                    None if states.len() == 1 => states.iter().next().map(|(_, v)| v.clone()),
                    None => None,
                };
                if picked.is_none() {
                    t.unpicked.push(self.label(a));
                } else {
                    t.picked += 1;
                }
                picked
            }
            _ => None,
        }
    }

    /// `/FT`, following `/Parent` (ISO 32000-2 §12.7.4.1 inheritance).
    fn field_type(&self, a: &Dict) -> Option<Vec<u8>> {
        let mut d = a.clone();
        for _ in 0..MAX_PARENTS {
            if let Some(ft) = self.name_of(&d, b"FT") {
                return Some(ft);
            }
            d = d
                .get(b"Parent")
                .and_then(|o| self.deref(o))
                .and_then(Object::as_dict)?
                .clone();
        }
        None
    }

    /// The name at `key`, following one reference.
    pub(super) fn name_of(&self, d: &Dict, key: &[u8]) -> Option<Vec<u8>> {
        d.get(key)
            .and_then(|o| self.deref(o))
            .and_then(Object::as_name)
            .map(|n| n.as_bytes().to_vec())
    }

    /// `value`, following one reference.
    pub(super) fn deref<'v>(&'v self, value: &'v Object) -> Option<&'v Object> {
        match value {
            Object::Reference(id) => self.value(*id),
            other => Some(other),
        }
    }

    /// The annotation named for a disclosure: its subtype and, when it
    /// has one, `/T` or `/NM`.
    fn label(&self, a: &Dict) -> String {
        let subtype = self.name_of(a, b"Subtype").unwrap_or_default();
        let name = [b"T".as_slice(), b"NM"]
            .into_iter()
            .find_map(|k| match a.get(k) {
                Some(Object::String(s)) => Some(String::from_utf8_lossy(s).into_owned()),
                _ => None,
            });
        let subtype = String::from_utf8_lossy(&subtype);
        match name {
            Some(n) => format!("a {subtype} annotation \"{n}\""),
            None => format!("a {subtype} annotation"),
        }
    }
}

impl Tally {
    fn report(self, report: &mut PdfaConversionReport) {
        if self.flagged > 0 {
            report.steps.push(format!(
                "Set the annotation flags PDF/A requires on {} annotation(s).",
                self.flagged
            ));
        }
        if self.revealed > 0 {
            report.disclosures.push(format!(
                "{} annotation(s) were hidden or not viewable and are now shown and \
                 printed: PDF/A requires every annotation to print.",
                self.revealed
            ));
        }
        if self.opaque > 0 {
            report.steps.push(format!(
                "Made {} translucent annotation(s) opaque.",
                self.opaque
            ));
            report.disclosures.push(format!(
                "{} annotation(s) were translucent and are now drawn opaque: PDF/A-1 \
                 forbids annotation transparency.",
                self.opaque
            ));
        }
        if self.trimmed > 0 {
            report.steps.push(format!(
                "Removed rollover and down appearances from {} annotation(s).",
                self.trimmed
            ));
            report.disclosures.push(
                "Rollover and down appearances were removed; the normal (printed) \
                 appearance is unchanged."
                    .to_owned(),
            );
        }
        if self.wrapped > 0 {
            report.steps.push(format!(
                "Put {} button appearance(s) under a named state.",
                self.wrapped
            ));
        }
        if self.picked > 0 {
            report.steps.push(format!(
                "Kept the selected appearance state of {} annotation(s).",
                self.picked
            ));
        }
        for who in self.unpicked {
            report.disclosures.push(format!(
                "{who} has several appearance states and none is selected; it was left \
                 for the validation to report."
            ));
        }
    }
}
