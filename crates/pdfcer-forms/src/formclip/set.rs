//! Several form fields on one clipboard: one shared object closure, so a
//! resource two fields use (a `/DR` font, a shared appearance) travels once
//! and lands once.

// Moved from pdfcer-core unchanged (decision 230); its arithmetic predates
// the lint and is baselined debt in tools/panic-allows-baseline.txt.
#![allow(clippy::arithmetic_side_effects)]

use super::{
    FIELD_CLIP_VERSION, FieldClip, PasteTooltip, Reader, put_bytes, put_objects, put_u32,
    read_objects,
};
use pdfcer_model::object::{Name, ObjId, Object};
use pdfcer_model::page_tree::Rect;
use pdfcer_model::span::ByteSpan;
use pdfcer_session::clip::{ClipError, ClipObject};
use std::collections::BTreeMap;

/// The 12-byte signature a [`FieldClipSet`] payload begins with. Distinct
/// from [`FIELD_CLIP_MAGIC`](super::FIELD_CLIP_MAGIC), so a single-field
/// payload is never misread as a set or the reverse.
pub const FIELD_CLIP_SET_MAGIC: &[u8; 12] = b"PDFCEFST\x00\x00\x00\x01";

/// The most fields one [`FieldClipSet`] carries — the undo-fold limit, since a
/// paste lands every field in one undo entry.
pub const MAX_CLIP_SET_FIELDS: usize = pdfcer_session::apply::MAX_UNDO_DEPTH;

/// How deep a `/AA` → `/C` → `/JS` reference chain is followed.
const MAX_JS_CHAIN: usize = 16;

/// Several copied form fields and the one object closure they share
/// (`EditSession::copy_fields`).
///
/// Each field keeps its source rectangles, so the selection's layout travels
/// with it; [`Self::bbox`] is the union a paste translates to its origin.
/// [`Self::to_bytes`] carries the set to another process, like
/// [`FieldClip::to_bytes`].
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct FieldClipSet {
    /// The fields, in copy order. Their own `objects` are empty; their
    /// clip-local references index [`Self::objects`].
    #[doc(hidden)]
    pub fields: Vec<FieldClip>,
    /// The shared closure.
    #[doc(hidden)]
    pub objects: BTreeMap<u32, ClipObject>,
}

impl FieldClipSet {
    /// Cross-crate constructor: the type is `#[non_exhaustive]`.
    #[doc(hidden)]
    #[must_use]
    pub const fn new(fields: Vec<FieldClip>, objects: BTreeMap<u32, ClipObject>) -> Self {
        Self { fields, objects }
    }

    /// How many fields the set carries.
    #[must_use]
    pub fn len(&self) -> usize {
        self.fields.len()
    }

    /// Whether the set carries no field.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.fields.is_empty()
    }

    /// The source fields' fully-qualified names, in copy order.
    #[must_use]
    pub fn source_names(&self) -> Vec<&str> {
        self.fields.iter().map(FieldClip::source_name).collect()
    }

    /// How many widgets the set carries across all its fields.
    #[must_use]
    pub fn widget_count(&self) -> usize {
        self.fields.iter().map(FieldClip::widget_count).sum()
    }

    /// How many objects the shared closure holds — a resource two fields
    /// share is counted once.
    #[must_use]
    pub fn object_count(&self) -> usize {
        self.objects.len()
    }

    /// The union of every source widget rectangle; `None` for an empty set.
    #[must_use]
    pub fn bbox(&self) -> Option<Rect> {
        self.fields
            .iter()
            .filter_map(FieldClip::bbox)
            .reduce(|a, b| Rect {
                llx: a.llx.min(b.llx),
                lly: a.lly.min(b.lly),
                urx: a.urx.max(b.urx),
                ury: a.ury.max(b.ury),
            })
    }

    /// Serialise the set: [`FIELD_CLIP_SET_MAGIC`], the format version, each
    /// field as a [`FieldClip`] payload with an empty object table, then the
    /// shared table once.
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(FIELD_CLIP_SET_MAGIC);
        put_u32(&mut out, FIELD_CLIP_VERSION);
        put_u32(
            &mut out,
            u32::try_from(self.fields.len()).unwrap_or(u32::MAX),
        );
        for field in &self.fields {
            put_bytes(&mut out, &field.to_bytes());
        }
        put_objects(&mut out, &self.objects);
        out
    }

    /// Parse a payload written by [`Self::to_bytes`].
    ///
    /// # Errors
    ///
    /// [`ClipError::NotAClip`] when the magic does not match (checked first);
    /// [`ClipError::NewerFormat`] for a newer build's payload;
    /// [`ClipError::ClipTooLarge`] when a count exceeds
    /// [`MAX_CLIP_SET_FIELDS`] or [`MAX_CLIP_OBJECTS`](super::MAX_CLIP_OBJECTS);
    /// [`ClipError::Truncated`] / [`ClipError::Content`] for a malformed body,
    /// including a member that carries its own objects.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, ClipError> {
        let mut r = Reader::new(bytes);
        if r.take(FIELD_CLIP_SET_MAGIC.len())? != FIELD_CLIP_SET_MAGIC.as_slice() {
            return Err(ClipError::NotAClip);
        }
        super::check_version(r.u32()?)?;
        let count = r.u32()? as usize;
        if count > MAX_CLIP_SET_FIELDS {
            return Err(ClipError::ClipTooLarge {
                found: count,
                limit: MAX_CLIP_SET_FIELDS,
            });
        }
        let mut fields = Vec::with_capacity(count);
        for _ in 0..count {
            let field = FieldClip::from_bytes(&r.bytes()?)?;
            if !field.objects.is_empty() {
                return Err(ClipError::Content(
                    "a field in a field set carries its own objects".to_owned(),
                ));
            }
            fields.push(field);
        }
        let objects = read_objects(&mut r)?;
        Ok(Self { fields, objects })
    }

    /// Run `f` on member `index` with the shared object table lent to it, so
    /// the single-field paste path sees a self-contained clip. `None` when
    /// `index` is out of range.
    #[doc(hidden)]
    pub fn with_member<R>(&mut self, index: usize, f: impl FnOnce(&FieldClip) -> R) -> Option<R> {
        let member = self.fields.get_mut(index)?;
        member.objects = std::mem::take(&mut self.objects);
        let out = f(member);
        self.objects = std::mem::take(&mut member.objects);
        Some(out)
    }

    /// Point every member's calculate script (`/AA /C /JS`) at the renamed
    /// copies: a quoted string literal equal to a key of `renames` becomes its
    /// value. Returns the source names of the members whose script changed.
    ///
    /// Only whole quoted literals are rewritten — `"A"` and `'A'`, never `A`
    /// inside a longer token — so a script that names a field the batch does
    /// not carry is left alone.
    #[doc(hidden)]
    pub fn repoint_calculations(&mut self, renames: &BTreeMap<String, String>) -> Vec<String> {
        let mut changed = Vec::new();
        for field in &mut self.fields {
            let mut value = Object::Dict(std::mem::take(&mut field.field));
            let keys: [&[u8]; 3] = [b"AA", b"C", b"JS"];
            if rewrite_path(&mut value, None, &mut self.objects, &keys, renames, 0) {
                changed.push(field.source_name.clone());
            }
            if let Object::Dict(dict) = value {
                field.field = dict;
            }
        }
        changed
    }
}

/// Follow `keys` from `value` through clip-local references, rewriting the
/// script at the end. `payload` is the stream data when `value` is a whole
/// clip object.
fn rewrite_path(
    value: &mut Object,
    payload: Option<&mut Option<Vec<u8>>>,
    objects: &mut BTreeMap<u32, ClipObject>,
    keys: &[&[u8]],
    renames: &BTreeMap<String, String>,
    depth: usize,
) -> bool {
    if depth > MAX_JS_CHAIN {
        return false;
    }
    if let Object::Reference(id) = value {
        // Taken out while it is walked: a reference cycle then finds nothing.
        let Some(mut entry) = objects.remove(&id.num) else {
            return false;
        };
        let hit = rewrite_path(
            &mut entry.value,
            Some(&mut entry.payload),
            objects,
            keys,
            renames,
            depth + 1,
        );
        objects.insert(id.num, entry);
        return hit;
    }
    let Some((key, rest)) = keys.split_first() else {
        return rewrite_script(value, payload, renames);
    };
    let Object::Dict(dict) = value else {
        return false;
    };
    dict.0
        .iter_mut()
        .find(|(k, _)| k.as_bytes() == *key)
        .is_some_and(|(_, v)| rewrite_path(v, None, objects, rest, renames, depth + 1))
}

/// Rewrite a `/JS` value: a string in place, a stream by decoding it and
/// storing the result unfiltered.
fn rewrite_script(
    value: &mut Object,
    payload: Option<&mut Option<Vec<u8>>>,
    renames: &BTreeMap<String, String>,
) -> bool {
    match value {
        Object::String(script) => match rewrite_js(script, renames) {
            Some(new) => {
                *script = new;
                true
            }
            None => false,
        },
        Object::Stream(stream) => {
            let Some(slot) = payload else {
                return false;
            };
            let Some(raw) = slot.as_ref() else {
                return false;
            };
            let Ok(decoded) = pdfcer_model::filters::decode_stream(&stream.dict, raw) else {
                return false;
            };
            let Some(new) = rewrite_js(&decoded, renames) else {
                return false;
            };
            stream.dict.remove(b"Filter");
            stream.dict.remove(b"DecodeParms");
            stream.dict.insert(
                Name::from(b"Length"),
                Object::Integer(i64::try_from(new.len()).unwrap_or(i64::MAX)),
            );
            stream.data_span = ByteSpan::new(0, new.len());
            *slot = Some(new);
            true
        }
        _ => false,
    }
}

/// `js` with every quoted literal naming a renamed field replaced, or `None`
/// when nothing matched. A UTF-16BE script (BOM) is decoded and re-encoded.
fn rewrite_js(js: &[u8], renames: &BTreeMap<String, String>) -> Option<Vec<u8>> {
    if js.starts_with(&[0xFE, 0xFF]) {
        let text = pdfcer_fonts::textstring::decode_text_string(js).text;
        let out = rewrite_literals(text.as_bytes(), renames)?;
        return Some(pdfcer_fonts::textstring::encode_text_string(
            &String::from_utf8_lossy(&out),
        ));
    }
    rewrite_literals(js, renames)
}

/// The literal scan: every `"…"` / `'…'` run (backslash escapes skipped) whose
/// content is a key of `renames` is replaced, all in one pass, so `A → B`
/// beside `B → C` never chains.
fn rewrite_literals(src: &[u8], renames: &BTreeMap<String, String>) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(src.len());
    let mut changed = false;
    let mut i = 0;
    while let Some(&b) = src.get(i) {
        if b != b'"' && b != b'\'' {
            out.push(b);
            i += 1;
            continue;
        }
        let start = i + 1;
        let mut j = start;
        while let Some(&c) = src.get(j) {
            if c == b'\\' {
                j += 2;
            } else if c == b || c == b'\n' {
                break;
            } else {
                j += 1;
            }
        }
        if src.get(j) != Some(&b) {
            // Unterminated: copy the rest as it is.
            out.extend_from_slice(src.get(i..).unwrap_or_default());
            break;
        }
        let inner = src.get(start..j).unwrap_or_default();
        out.push(b);
        match std::str::from_utf8(inner).ok().and_then(|s| renames.get(s)) {
            Some(new) => {
                out.extend_from_slice(new.as_bytes());
                changed = true;
            }
            None => out.extend_from_slice(inner),
        }
        out.push(b);
        i = j + 1;
    }
    changed.then_some(out)
}

/// How a copy's name is derived from a source name already in use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum FieldCopyNaming {
    /// Continue a trailing number, keeping its width (`Text1` → `Text2`,
    /// `Rev2000` → `Rev2001`, `Item09` → `Item10`), else append one from 2
    /// (`Drawn By` → `Drawn By2`); the next free one is taken.
    #[default]
    ContinueNumber,
    /// Append `_2`, `_3`, … (`Text1` → `Text1_2`), the next free one.
    Underscore,
}

impl FieldCopyNaming {
    /// The first name not in `taken` this rule derives from `base`.
    #[must_use]
    pub fn free_name(self, base: &str, taken: &std::collections::BTreeSet<String>) -> String {
        let (stem, start, width) = match self {
            Self::Underscore => (format!("{base}_"), 2, 0),
            Self::ContinueNumber => {
                let digits = base.len() - base.trim_end_matches(|c: char| c.is_ascii_digit()).len();
                let (stem, tail) = base.split_at(base.len() - digits);
                match tail.parse::<u64>() {
                    Ok(n) if n < u64::MAX - 20_000 => (stem.to_owned(), n + 1, digits),
                    _ => (base.to_owned(), 2, 0),
                }
            }
        };
        (start..start + 10_000)
            .map(|n| format!("{stem}{n:0width$}"))
            .find(|c| !taken.contains(c))
            .unwrap_or_else(|| format!("{stem}{}", start + 10_000 + taken.len() as u64))
    }
}

/// What a paste did, and everything about it the operator must be told.
///
/// # Why sentences rather than a struct of booleans
///
/// `FieldAuthorDisclosures` is a fixed
/// set of flags because the things field *creation* can surprise you with are
/// a closed set: pdfcer chose every value, so it knows in advance what it might
/// have to say.
///
/// A paste's disclosures are not closed. What a clip carries — and therefore
/// what could be dropped, renamed, translated or degraded — depends on the
/// document it came from. A boolean per possibility would either be a struct
/// that grows on every real-world file, or a `dropped_something: bool` that
/// tells the operator nothing actionable. So this returns the sentences.
///
/// They are **off-canvas** disclosures in the sense of `CLAUDE.md` rule 4 as
/// narrowed by decision 059: the pasted field renders exactly as a
/// saved-and-reopened one will, with nothing drawn on the page to mark it as
/// pdfcer's guess, and these strings belong in a status line or a report.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct FieldPasteOutcome {
    /// The field the paste landed in — a fresh one for
    /// [`super::FieldPastePolicy::NewField`], the existing one for
    /// [`super::FieldPastePolicy::AdditionalWidget`].
    pub field_id: ObjId,
    /// The widget annotation(s) now on the page, in placement order.
    ///
    /// For a merged (Shape A) single-widget paste this holds
    /// [`Self::field_id`] itself, because §12.5.6.19 lets one dictionary be
    /// both — the same shape every `add_*_field` verb writes.
    pub widget_ids: Vec<ObjId>,
    /// Whether the new field is the merged Shape A form.
    pub merged: bool,
    /// Whether a NEW field was created (`Ctrl+V`) rather than a widget added
    /// to an existing one (`Ctrl+Shift+V`).
    ///
    /// The one fact a shell needs to phrase its own confirmation correctly:
    /// *"a new field"* and *"another copy of the same field"* are different
    /// sentences, and getting them the wrong way round is exactly the
    /// confusion the two chords exist to remove.
    pub created: bool,
    /// Everything the operator must be told, in plain sentences.
    pub disclosures: Vec<String>,
    /// For [`super::FieldPastePolicy::AdditionalWidget`] into a radio group: the
    /// new member's on-state (its export value). When the copied state was
    /// already a member's, this is the fresh name pdfcer chose (`A` -> `A1`)
    /// and the copied `/AP` `/N`, `/D` and `/R` keys were renamed to it.
    /// `None` for every other paste.
    pub radio_on_state: Option<String>,
    /// The field keys this paste wrote onto the new field because the
    /// source field had inherited them ([`FieldClip::inherited_keys`], minus
    /// any the paste then declined, such as `/V` without `copy_value`).
    /// Empty for [`super::FieldPastePolicy::AdditionalWidget`], which does not touch
    /// the field.
    pub materialized_keys: Vec<String>,
    /// Source-bound widget keys the paste dropped (`StructParent`, `Popup`,
    /// `IRT`), each with how many widgets lost it. Disclosed in
    /// [`Self::disclosures`].
    pub dropped_keys: BTreeMap<String, u64>,
    /// Actions the copy left out because they named an object of the source
    /// document ([`FieldClip::dropped_actions`]), counted over what this paste
    /// planted: the whole clip for a new field, the one chosen widget for
    /// [`super::FieldPastePolicy::AdditionalWidget`], and `0` when the paste declined
    /// the actions altogether. Disclosed in [`Self::disclosures`].
    pub dropped_actions: usize,
    /// The `/DR /Font` resources this paste installed under a fresh name
    /// because the destination already bound the copied name to a different
    /// font: copied name to installed name. Every pasted `/DA` that named the
    /// copied name was rewritten to the installed one, so the field keeps its
    /// face (§12.7.3.3). Each is disclosed in [`Self::disclosures`].
    pub font_renames: BTreeMap<String, String>,
}

/// What a set paste did.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct FieldSetPasteOutcome {
    /// One outcome per paste step: per field for
    /// [`FieldSetPastePolicy::NewFields`], per widget for
    /// [`FieldSetPastePolicy::AdditionalWidgets`]. Their own `disclosures`
    /// are empty — every sentence is in [`Self::disclosures`], once.
    pub fields: Vec<FieldPasteOutcome>,
    /// The fully-qualified name each copied field landed under, in copy
    /// order.
    pub names: Vec<String>,
    /// Everything the operator must be told, each sentence once.
    pub disclosures: Vec<String>,
}

impl FieldSetPasteOutcome {
    /// The outcome of pasting an empty set: nothing placed, nothing to say.
    #[must_use]
    pub fn empty() -> Self {
        Self {
            fields: Vec::new(),
            names: Vec::new(),
            disclosures: Vec::new(),
        }
    }
}

/// What [`FieldClipSet`] paste should do with each field.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum FieldSetPastePolicy {
    /// **Ctrl+V** — every field becomes a new, independent field, named by
    /// `names` when given, else as `naming` derives a free name from a
    /// source name already in use (in the document or earlier in the batch);
    /// each derived name is disclosed and reported in
    /// `FieldSetPasteOutcome::names`. The other three fields mean what
    /// they mean on
    /// [`super::FieldPastePolicy::NewField`], and
    /// apply to every field.
    NewFields {
        /// The fully-qualified name for each copy, one per member in copy
        /// order. Each must be free in the document and in the batch, or the
        /// paste refuses with `FieldNameTaken`; a calculate script re-pointed
        /// under `copy_actions` names these. `None` derives them by `naming`.
        names: Option<Vec<String>>,
        /// How a taken source name is changed when `names` is `None`.
        naming: FieldCopyNaming,
        /// The accessibility-name decision (R105), for every field.
        tooltip: PasteTooltip,
        /// Carry each source field's `/V`.
        copy_value: bool,
        /// Carry each source field's `/AA` and widget `/A`. Calculate
        /// scripts naming another field of the batch are re-pointed at its
        /// copy.
        copy_actions: bool,
    },
    /// **Ctrl+Shift+V** — every copied widget becomes another widget of the
    /// field bearing its source name here. A radio member whose on-state is
    /// taken takes a fresh one, chosen against the group and the batch.
    AdditionalWidgets,
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn renames(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
            .collect()
    }

    #[test]
    fn literals_are_rewritten_in_one_pass_and_nothing_else_is() {
        let map = renames(&[("A", "B"), ("B", "C")]);
        let out = rewrite_js(
            b"AFSimple_Calculate(\"SUM\", new Array(\"A\", 'B', \"AB\")); var A = 1;",
            &map,
        )
        .unwrap();
        assert_eq!(
            out,
            b"AFSimple_Calculate(\"SUM\", new Array(\"B\", 'C', \"AB\")); var A = 1;".to_vec()
        );
        assert!(rewrite_js(b"event.value = 1;", &map).is_none());
        assert!(rewrite_js(b"\"A", &map).is_none());
    }
}
