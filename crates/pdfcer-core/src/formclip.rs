//! Copy and paste a form field across documents: the field clipboard.
//!
//! The format, the closure walk and the paste plan live in
//! [`pdfcer_forms::formclip`]; the session verbs that produce and consume
//! them (`copy_field`, `paste_field`, `cut_field`) are on
//! [`EditSession`](crate::edit::EditSession), and [`FieldCut`] stays here
//! because it carries a session outcome.

pub use pdfcer_forms::formclip::*;

use crate::edit::FieldDeletion;
use crate::object::ObjId;
use std::collections::BTreeMap;

/// What a **cut** did: the clip that was carried, and the deletion that
/// made room for it (`Pass 168.0`).
///
/// Both halves are returned because both carry information the operator
/// needs and neither can be derived from the other. The clip says what is now
/// on the clipboard; the deletion says what leaving cost — a cleared
/// selection value, a pruned grouping node, how many widgets went.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct FieldCut {
    /// The field, on the clipboard. Serialise it with
    /// [`FieldClip::to_bytes`] to carry it to another document.
    pub clip: FieldClip,
    /// What removing it did to the form it left, including the disclosures
    /// `delete_field` owes: a `/V` that pointed at a state no remaining
    /// widget could show, and grouping nodes pruned because they became
    /// childless.
    pub deletion: FieldDeletion,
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
    /// [`FieldPastePolicy::NewField`], the existing one for
    /// [`FieldPastePolicy::AdditionalWidget`].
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
    /// For [`FieldPastePolicy::AdditionalWidget`] into a radio group: the
    /// new member's on-state (its export value). When the copied state was
    /// already a member's, this is the fresh name pdfcer chose (`A` -> `A1`)
    /// and the copied `/AP` `/N`, `/D` and `/R` keys were renamed to it.
    /// `None` for every other paste.
    pub radio_on_state: Option<String>,
    /// The field keys this paste wrote onto the new field because the
    /// source field had inherited them ([`FieldClip::inherited_keys`], minus
    /// any the paste then declined, such as `/V` without `copy_value`).
    /// Empty for [`FieldPastePolicy::AdditionalWidget`], which does not touch
    /// the field.
    pub materialized_keys: Vec<String>,
    /// Source-bound widget keys the paste dropped (`StructParent`, `Popup`,
    /// `IRT`), each with how many widgets lost it. Disclosed in
    /// [`Self::disclosures`].
    pub dropped_keys: BTreeMap<String, u64>,
    /// Actions the copy left out because they named an object of the source
    /// document ([`FieldClip::dropped_actions`]), counted over what this paste
    /// planted: the whole clip for a new field, the one chosen widget for
    /// [`FieldPastePolicy::AdditionalWidget`], and `0` when the paste declined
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
    /// [`FieldPastePolicy::NewField`], and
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
mod tests {
    use super::*;
    use crate::vector::ClipError;

    #[test]
    fn an_object_clip_is_refused_by_the_field_clip_magic() {
        // An OBJECT clip is the near miss that matters: same project, same
        // shell, same clipboard.
        let object_clip = crate::vector::ObjectClip {
            version: 1,
            items: Vec::new(),
            objects: BTreeMap::new(),
            bbox: crate::vector::Bounds::EMPTY,
            annotations: Vec::new(),
            replies_unthreaded: 0,
        }
        .to_bytes();
        assert_eq!(
            FieldClip::from_bytes(&object_clip),
            Err(ClipError::NotAClip),
            "the two pdfcer clipboard formats must not be confusable",
        );
    }
}
