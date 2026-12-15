//! Marking an area for redaction, and deleting a mark.

use super::RedactionsMut;
use crate::edit::*;

impl RedactionsMut<'_> {
    /// Author a `/Redact` redaction **mark** onto a page
    /// (§12.5.6.23) — the non-destructive first phase.
    ///
    /// The mark is a reviewable, saveable, round-trippable annotation
    /// (fuzzy-never-sneaky): the document can be saved marked-but-not-
    /// applied, and the operator can move or delete the mark before
    /// committing. The destructive removal is a **separate** operation
    /// ([`crate::redact::apply_redactions`], R52 — apply is never a side
    /// effect of marking, and is separately confirmed).
    ///
    /// Shares every guard, the R45 staging buffer, and the X7 `/Annots`
    /// copy-on-write path with [`EditSession::add_markup`]. The authored
    /// preview appearance is a **red outline** (never a solid fill), so a
    /// marked region can never be mistaken for a completed redaction.
    ///
    /// # Errors
    ///
    /// The same guards as [`EditSession::add_markup`].
    pub fn add_redaction(
        &mut self,
        page_index: usize,
        spec: &annot_author::RedactSpec,
    ) -> Result<ObjId, EditError> {
        Ok(pdfcer_redact::verbs::add_redaction(
            self.session,
            page_index,
            spec,
        )?)
    }

    /// Remove ONE unapplied `/Redact` mark from the document, as a single
    /// undoable command — the per-mark reject that makes a bulk
    /// [`Self::mark_redactions_by_search`] batch reviewable (rule 4), which
    /// a stack-shaped undo cannot.
    ///
    /// Refuses anything whose `/Subtype` is not `/Redact`; general deletion
    /// is `delete_annotation`.
    ///
    /// # What it changes
    ///
    /// 1. the reference is dropped from its page's `/Annots` (via
    ///    `remove_from_annots`, so inline, shared-indirect and
    ///    copy-on-write arrays are handled once);
    /// 2. the annotation and its `/AP` `/N` stream are marked deleted.
    ///
    /// **It changes nothing about the page's content**: an unapplied mark
    /// removed nothing, so there is nothing to restore. That is why this
    /// needs no confirmation while [`crate::redact::apply_redactions`] does.
    ///
    /// # Errors
    ///
    /// [`EditError::NotARedactionMark`] if `annot_id` is not a `/Redact`
    /// annotation listed on a page (including a stale id from an already-
    /// removed mark); [`EditError::DocumentEncrypted`];
    /// [`EditError::CertificationForbidsChange`];
    /// [`EditError::PageTree`]. Every refusal happens before any mutation.
    pub fn delete_redaction_mark(&mut self, annot_id: ObjId) -> Result<(), EditError> {
        Ok(pdfcer_redact::verbs::delete_redaction_mark(
            self.session,
            annot_id,
        )?)
    }
}
