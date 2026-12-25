//! Editing a text span in place, its preview, and the capability check.

use super::TextEditsMut;
#[allow(unused_imports)] // doc links name EditSession
use crate::edit::*;

impl TextEditsMut<'_> {
    /// Apply one in-place page-text REPLACE edit as a single undo-able command
    /// — the session-integrated sibling of
    /// [`text_edit::edit_text`](crate::text_edit::edit_text), sharing its
    /// locate / re-encode / relayout / font-on-edit-gate surgery (`plan_edit`)
    /// and returning the same [`EditReport`](crate::text_edit::EditReport).
    /// Bytes are produced later, at Save.
    ///
    /// Both exist because the free function returns saved bytes (right for the
    /// one-shot CLI) while an interactive shell needs each edit as one undo entry
    /// without a save-and-reparse per keystroke.
    ///
    /// The surgery walks the page's CURRENT content (a prior edit's staged
    /// stream, else the base), so sequential
    /// edits compose and each `before` restores the exact prior value. Saved
    /// output is minimal-diff (R32/R46): only the content stream object (and any
    /// collapsed extras) differs from the base.
    ///
    /// # Errors
    ///
    /// The same [`text_edit::EditError`](crate::text_edit::EditError) the free
    /// function raises: a named font-on-edit refusal, no match, an unsupported
    /// run, an encrypted document, or a content-parse failure. A refusal happens
    /// BEFORE any mutation (rule 4).
    pub fn edit_text(
        &mut self,
        req: &crate::text_edit::EditRequest,
        opts: &crate::text_edit::EditOptions,
    ) -> Result<crate::text_edit::EditReport, crate::text_edit::EditError> {
        pdfcer_text_edit::verbs::replace::edit_text(self.session, req, opts)
    }
}
