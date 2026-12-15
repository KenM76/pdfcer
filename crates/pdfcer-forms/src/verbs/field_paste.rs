//! Pure parts of the two field-paste branches: the `/AcroForm` job list,
//! `/DA` font renaming, naming and marking of pasted fields and widgets,
//! and the disclosures a paste prints (ISO 32000-1 §12.7.3).

use std::collections::BTreeMap;

use crate::formclip::FieldClip;
use pdfcer_fonts::textstring::encode_text_string;
use pdfcer_model::object::{Dict, Name, ObjId, Object};

use super::author_spec::TooltipChoice;

/// Widget keys a clip carries as `null` markers (they named source objects)
/// and the paste drops, counting each into
/// `FieldPasteOutcome::dropped_keys`.
pub const PASTE_DROPPED_WIDGET_KEYS: &[&[u8]] = &[b"StructParent", b"Popup", b"IRT"];

/// The `/AcroForm` jobs of one `Ctrl+V`, applied in a single write: two
/// whole-dictionary writes to one object in one command do not compose.
pub struct AcroFormJobs {
    pub register_root: Option<ObjId>,
    pub dr_fonts: Vec<(Vec<u8>, ObjId)>,
    pub calculation: Option<ObjId>,
    pub sig_flag: bool,
}

impl AcroFormJobs {
    /// Applies the planned field-paste writes to the session core.
    pub fn apply(&self, af: &mut Dict) {
        // §12.7.3.1 makes `/Fields` the ROOT list; a node with a `/Parent`
        // must not appear there, or the walk gives it two names.
        if let Some(root) = self.register_root {
            append_to_array(af, b"Fields", root);
        }
        insert_dr_fonts(af, &self.dr_fonts);
        if let Some(field_id) = self.calculation {
            append_to_array(af, b"CO", field_id);
        }
        if self.sig_flag {
            let current = af.get(b"SigFlags").and_then(Object::as_int).unwrap_or(0);
            af.insert(Name::from(b"SigFlags"), Object::Integer(current | 1));
        }
    }
}

/// Bind each `(name, font)` in the form's `/DR /Font`.
pub fn insert_dr_fonts(af: &mut Dict, fonts: &[(Vec<u8>, ObjId)]) {
    if fonts.is_empty() {
        return;
    }
    let mut dr = direct_dict(af, b"DR");
    let mut table = direct_dict(&dr, b"Font");
    for (name, id) in fonts {
        table.insert(Name::from(name.as_slice()), Object::Reference(*id));
    }
    dr.insert(Name::from(b"Font"), Object::Dict(table));
    af.insert(Name::from(b"DR"), Object::Dict(dr));
}

/// Appends a reference to an array-valued key, creating the array when absent.
pub fn append_to_array(dict: &mut Dict, key: &[u8], id: ObjId) {
    let mut items = match dict.get(key) {
        Some(Object::Array(a)) => a.clone(),
        _ => Vec::new(),
    };
    items.push(Object::Reference(id));
    dict.insert(Name::from(key), Object::Array(items));
}

/// Returns the object as a direct dictionary, or `None`.
pub fn direct_dict(dict: &Dict, key: &[u8]) -> Dict {
    match dict.get(key) {
        Some(Object::Dict(d)) => d.clone(),
        _ => Dict::new(),
    }
}

/// The font resource name a direct `/DA` string selects with `Tf`.
pub fn own_da_font(dict: &Dict) -> Option<Vec<u8>> {
    match dict.get(b"DA")? {
        Object::String(da) => pdfcer_fonts::vartext::parse_default_appearance(da)
            .ok()
            .map(|parsed| parsed.font_name),
        _ => None,
    }
}

/// Rewrite the `Tf` font of `dict`'s `/DA` when `renames` maps it.
pub fn rename_da(dict: &mut Dict, renames: &BTreeMap<Vec<u8>, Vec<u8>>) {
    let Some(from) = own_da_font(dict) else {
        return;
    };
    let (Some(to), Some(Object::String(da))) = (renames.get(&from), dict.get(b"DA")) else {
        return;
    };
    let rewritten = rewrite_da_font(da, &from, to);
    dict.insert(Name::from(b"DA"), Object::String(rewritten));
}

/// `FieldPasteOutcome::font_renames` from the byte-keyed rename map.
pub fn font_renames(renames: &BTreeMap<Vec<u8>, Vec<u8>>) -> BTreeMap<String, String> {
    renames
        .iter()
        .map(|(from, to)| {
            (
                String::from_utf8_lossy(from).into_owned(),
                String::from_utf8_lossy(to).into_owned(),
            )
        })
        .collect()
}

/// `/T`, `/Parent` and `/TU` for the new field: its identity is the paste's.
pub fn name_pasted_field(
    field: &mut Dict,
    partial: &str,
    parent: Option<ObjId>,
    tooltip: &TooltipChoice,
) {
    field.insert(
        Name::from(b"T"),
        Object::String(encode_text_string(partial)),
    );
    if let Some(p) = parent {
        field.insert(Name::from(b"Parent"), Object::Reference(p));
    }
    match tooltip.text() {
        Some(t) => {
            field.insert(Name::from(b"TU"), Object::String(encode_text_string(t)));
        }
        None => {
            field.remove(b"TU");
        }
    }
}

/// `/Type`, `/Subtype`, `/P` and `/Rect` every pasted widget gets.
pub fn mark_widget(widget: &mut Dict, page_id: ObjId, rect: Object) {
    widget.insert(Name::from(b"Type"), Object::Name(Name::from(b"Annot")));
    widget.insert(Name::from(b"Subtype"), Object::Name(Name::from(b"Widget")));
    widget.insert(Name::from(b"P"), Object::Reference(page_id));
    widget.insert(Name::from(b"Rect"), rect);
}

/// Fold a widget half over its field for a merged paste. The widget wins
/// every key but `/AA`, whose trigger entries are merged (field triggers
/// and annotation triggers share one dictionary in a merged field, Table
/// 194/196); a trigger both define, or an `/AA` either holds by reference,
/// keeps the field's and is disclosed.
pub fn fold_widget_into_field(field: &mut Dict, widget: Dict, disclosures: &mut Vec<String>) {
    let mut lost = false;
    for (key, value) in widget.iter() {
        let Some(own) = field.get(b"AA").filter(|_| key.as_bytes() == b"AA") else {
            field.insert(key.clone(), value.clone());
            continue;
        };
        match (own, value) {
            (Object::Dict(own), Object::Dict(theirs)) => {
                let mut merged = own.clone();
                for (trigger, action) in theirs.iter() {
                    match merged.get(trigger.as_bytes()) {
                        None => {
                            merged.insert(trigger.clone(), action.clone());
                        }
                        Some(existing) => lost |= existing != action,
                    }
                }
                field.insert(Name::from(b"AA"), Object::Dict(merged));
            }
            _ => lost |= own != value,
        }
    }
    if lost {
        disclosures.push(
            "paste: the copied field and its widget both defined actions (/AA) for the same trigger; the pasted single-widget field holds one /AA, so the field's was kept and the widget's dropped."
                .to_owned(),
        );
    }
}

/// The inherited keys the new field carries, disclosed (§12.7.3.1: the
/// pasted field has no parent to inherit them from).
pub fn materialized_keys(
    clip: &FieldClip,
    field: &Dict,
    disclosures: &mut Vec<String>,
) -> Vec<String> {
    let keys: Vec<String> = clip
        .inherited_keys()
        .iter()
        .filter(|k| field.contains_key(k.as_bytes()))
        .cloned()
        .collect();
    if !keys.is_empty() {
        let names: Vec<String> = keys.iter().map(|k| format!("/{k}")).collect();
        disclosures.push(format!(
            "paste: the copied field inherited {} from a parent field or the form's defaults (ISO 32000-1 12.7.3.1), which did not travel, so the pasted field carries them itself. Changing the source's parent will not change this copy.",
            names.join(" ")
        ));
    }
    keys
}

/// A new field's `FieldPasteOutcome::dropped_actions`: the clip's count
/// when its actions were asked for, else 0; disclosed when non-zero.
pub fn disclose_dropped_actions(
    clip: &FieldClip,
    copy_actions: bool,
    disclosures: &mut Vec<String>,
) -> usize {
    let count = if copy_actions {
        clip.dropped_actions()
    } else {
        0
    };
    disclosures.extend(dropped_actions_disclosure(clip, count));
    count
}

/// The disclosure for `FieldPasteOutcome::dropped_actions`, naming the
/// source field so a set paste keeps one sentence per field.
pub fn dropped_actions_disclosure(clip: &FieldClip, count: usize) -> Option<String> {
    (count > 0).then(|| {
        let (n, verb) = match count {
            1 => ("1 action".to_owned(), "it"),
            _ => (format!("{count} actions"), "they"),
        };
        format!(
            "paste: {n} on the copied field \"{}\" did not travel, because {verb} named a page, annotation, field or other object of the document it was copied from (ISO 32000-1 12.6.4), which does not exist here. Actions chained before them were kept; nothing on the page shows that a button now does less.",
            clip.source_name()
        )
    })
}

/// The disclosure for `FieldPasteOutcome::dropped_keys`. A dropped
/// `/StructParent` in a tagged document is already disclosed by the
/// placement sentence.
pub fn field_dropped_keys_disclosure(
    dropped: &BTreeMap<String, u64>,
    tagged: bool,
) -> Option<String> {
    let what = |key: &str| match key {
        "StructParent" if !tagged => Some("its structure-tree entry (/StructParent)"),
        "Popup" => Some("its pop-up window (/Popup)"),
        "IRT" => Some("its in-reply-to link (/IRT)"),
        _ => None,
    };
    let parts: Vec<String> = dropped
        .iter()
        .filter_map(|(k, n)| what(k).map(|w| format!("{n} lost {w}")))
        .collect();
    (!parts.is_empty()).then(|| {
        format!(
            "paste: pasted widgets named objects in the document they were copied from, which were not carried: {}",
            parts.join("; ")
        )
    })
}

/// The clip widget an added view plants (`widget`, else the first) and its
/// left-out action count, disclosing both a multi-widget clip planting one
/// and the count.
pub fn planted_widget(
    clip: &FieldClip,
    widget: Option<usize>,
    disclosures: &mut Vec<String>,
) -> (usize, usize) {
    if clip.widget_count() > 1 && widget.is_none() {
        disclosures.push(format!(
            "paste: the copied field had {} widgets; ONE was added here. Pasting them all would have given this field several views carrying the same export values, which for a radio group means buttons that select together.",
            clip.widget_count()
        ));
    }
    let index = widget.unwrap_or(0);
    let dropped_actions = clip
        .widgets()
        .get(index)
        .map_or(0, |w| w.dropped_actions as usize);
    disclosures.extend(dropped_actions_disclosure(clip, dropped_actions));
    (index, dropped_actions)
}

/// Rewrite the font name in a `/DA` string, leaving everything else alone.
///
/// SS12.7.3.3's `/DA` is a content-stream fragment whose `Tf` operator takes a
/// resource name and a size. Only the name immediately preceding a `Tf` is
/// touched, so a `/DA` that happens to mention the same word elsewhere (in a
/// colour-space name, say) is not corrupted.
pub fn rewrite_da_font(da: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    let text = da.to_vec();
    let mut out: Vec<u8> = Vec::with_capacity(text.len().saturating_add(to.len()));
    let tokens: Vec<&[u8]> = text
        .split(|b| b.is_ascii_whitespace())
        .filter(|t| !t.is_empty())
        .collect();
    let mut replaced: Vec<Vec<u8>> = tokens.iter().map(|t| (*t).to_vec()).collect();
    let mut wanted = Vec::with_capacity(from.len().saturating_add(1));
    wanted.push(b'/');
    wanted.extend_from_slice(from);
    let mut fresh = Vec::with_capacity(to.len().saturating_add(1));
    fresh.push(b'/');
    fresh.extend_from_slice(to);
    // The positions to rewrite are collected first, so the scan reads and the
    // rewrite writes -- no index is used to do both, and none can be out of
    // range by construction.
    let targets: Vec<usize> = replaced
        .iter()
        .enumerate()
        .filter(|(i, token)| {
            *i >= 2
                && token.as_slice() == b"Tf"
                && replaced
                    .get(i.saturating_sub(2))
                    .is_some_and(|name| *name == wanted)
        })
        .map(|(i, _)| i.saturating_sub(2))
        .collect();
    for at in targets {
        if let Some(slot) = replaced.get_mut(at) {
            slot.clone_from(&fresh);
        }
    }
    for (i, token) in replaced.iter().enumerate() {
        if i > 0 {
            out.push(b' ');
        }
        out.extend_from_slice(token);
    }
    out
}
