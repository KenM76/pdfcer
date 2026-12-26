//! Restyling text and reflowing a text block.

use super::{TextEditsMut, TextMutHost};

impl<H: TextMutHost> TextEditsMut<'_, H> {
    /// Apply one in-place page-text FORMAT edit (size / fill-colour model /
    /// font family) as a single undo-able command — the session-integrated
    /// sibling of [`text_edit::set_format`](crate::set_format),
    /// reusing the shared [`plan_format`](crate::format::plan_format)
    /// surgery. See [`Self::edit_text`] for the accumulation / minimal-diff /
    /// why-both-exist rationale (identical, one class of command up).
    ///
    /// # Errors
    ///
    /// The same [`text_edit::FormatError`](crate::FormatError) the
    /// free function raises: a no-op request, an invalid colour, a missing
    /// target font, a named coverage/classification refusal, no match, an
    /// unsupported run, an encrypted document, or a content-parse failure.
    /// A refusal happens BEFORE any mutation (rule 4).
    pub fn format_text(
        &mut self,
        req: &crate::FormatRequest,
        opts: &crate::FormatOptions,
    ) -> Result<crate::FormatReport, crate::FormatError> {
        crate::verbs::format::format_text(self.session, req, opts)
    }

    /// Apply one within-block reflow as a single undo-able command — the
    /// session-integrated sibling of [`apply_reflow`](crate::apply_reflow),
    /// sharing the [`plan_reflow_from_doc`](crate::reflow_apply::plan_reflow_from_doc)
    /// surgery. Block `block_index` on page `page_index` is re-wrapped under `req`
    /// (width/alignment/leading, all optional) and its content stream re-emitted;
    /// the change lands as ONE [`CommandKind::ReflowBlock`] whose `before` restores
    /// the byte-identical stream on undo (decision 015 §3.4/R75).
    ///
    /// The reflow is planned against the **session view** — the page's CURRENT
    /// content — so it composes with [`Self::edit_text`]/[`Self::format_text`] and
    /// with structural page edits in the same session. Every `/Contents` entry is
    /// read (§7.8.2 lets a producer split a page across streams, and CAD exporters
    /// do); the extras are emptied after their content is folded into the first,
    /// which the report discloses.
    ///
    /// # Errors
    ///
    /// The same [`ReflowApplyError`](crate::ReflowApplyError) the free
    /// function raises — a named composite refusal, a rotated/shared/non-contiguous
    /// block, a missing-provenance or bad-index/width error. A refusal happens
    /// BEFORE any mutation (rule 4). `ReflowApplyError::PageEditedThisSession` is
    /// never produced.
    pub fn reflow_block(
        &mut self,
        page_index: usize,
        block_index: usize,
        req: &crate::ReflowRequest,
    ) -> Result<crate::ReflowApplyReport, crate::ReflowApplyError> {
        crate::verbs::format::reflow_block(self.session, page_index, block_index, req)
    }
}
