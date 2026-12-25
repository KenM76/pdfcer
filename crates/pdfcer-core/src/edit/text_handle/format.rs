//! Restyling text and reflowing a text block.

use super::TextEditsMut;
use crate::edit::*;
use crate::text_edit::{FormatError, FormatOptions, FormatOutcome, FormatRequest};

impl TextEditsMut<'_> {
    /// Apply one in-place page-text FORMAT edit (size / fill-colour model /
    /// font family) as a single undo-able command — the session-integrated
    /// sibling of [`text_edit::set_format`](crate::text_edit::set_format),
    /// reusing the shared [`plan_format`](crate::text_edit::format::plan_format)
    /// surgery. See [`Self::edit_text`] for the accumulation / minimal-diff /
    /// why-both-exist rationale (identical, one class of command up).
    ///
    /// # Errors
    ///
    /// The same [`text_edit::FormatError`](crate::text_edit::FormatError) the
    /// free function raises: a no-op request, an invalid colour, a missing
    /// target font, a named coverage/classification refusal, no match, an
    /// unsupported run, an encrypted document, or a content-parse failure.
    /// A refusal happens BEFORE any mutation (rule 4).
    pub fn format_text(
        &mut self,
        req: &crate::text_edit::FormatRequest,
        opts: &crate::text_edit::FormatOptions,
    ) -> Result<crate::text_edit::FormatReport, crate::text_edit::FormatError> {
        format_text(self.session, req, opts)
    }

    /// Apply one within-block reflow as a single undo-able command — the
    /// session-integrated sibling of [`apply_reflow`](crate::text_edit::apply_reflow),
    /// sharing the [`plan_reflow_from_doc`](crate::text_edit::reflow_apply::plan_reflow_from_doc)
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
    /// The same [`ReflowApplyError`](crate::text_edit::ReflowApplyError) the free
    /// function raises — a named composite refusal, a rotated/shared/non-contiguous
    /// block, a missing-provenance or bad-index/width error. A refusal happens
    /// BEFORE any mutation (rule 4). `ReflowApplyError::PageEditedThisSession` is
    /// never produced.
    pub fn reflow_block(
        &mut self,
        page_index: usize,
        block_index: usize,
        req: &crate::text_edit::ReflowRequest,
    ) -> Result<crate::text_edit::ReflowApplyReport, crate::text_edit::ReflowApplyError> {
        reflow_block(self.session, page_index, block_index, req)
    }
}

fn format_text(
    this: &mut EditSession,
    req: &crate::text_edit::FormatRequest,
    opts: &crate::text_edit::FormatOptions,
) -> Result<crate::text_edit::FormatReport, crate::text_edit::FormatError> {
    pdfcer_text_edit::verbs::format::format_text(this, req, opts)
}

fn reflow_block(
    this: &mut EditSession,
    page_index: usize,
    block_index: usize,
    req: &crate::text_edit::ReflowRequest,
) -> Result<crate::text_edit::ReflowApplyReport, crate::text_edit::ReflowApplyError> {
    pdfcer_text_edit::verbs::format::reflow_block(this, page_index, block_index, req)
}

/// Format the page's own text in place: change the run's size, fill colour,
/// and/or font family — reusing Pass 14.1's advance-preserving surgery — and
/// save incrementally.
///
/// Returns the appended PDF bytes plus a
/// [`FormatReport`](crate::text_edit::FormatReport) carrying every
/// disclosure. A family change whose target cannot cover the run yields
/// [`FormatError::CoverageFailure`] BEFORE any save (nothing partially
/// applied, rule 4).
///
/// # Errors
///
/// See [`FormatError`]: a no-op, an invalid colour, a missing target font, a
/// named coverage/classification refusal, no match, an unsupported run, an
/// encrypted document, a parse/page-tree failure, or a save failure.
pub fn set_format(
    doc: &Document,
    req: &FormatRequest,
    opts: &FormatOptions,
) -> Result<FormatOutcome, FormatError> {
    if req.set_decoration.is_none() {
        return crate::text_edit::set_format_undecorated(doc, req, opts);
    }
    if req.is_empty() {
        return Err(FormatError::NoOp);
    }
    if crate::encryption_gate::forbids(doc, &[pdfcer_model::crypto::PermissionBit::ModifyContents])
    {
        return Err(FormatError::Encrypted);
    }
    set_format_in_session(doc, req, opts)
}

/// [`set_format`] for a decoration request: the rules are drawn by the edit
/// session's post-command refresh, so the one-shot path runs one.
fn set_format_in_session(
    doc: &Document,
    req: &FormatRequest,
    opts: &FormatOptions,
) -> Result<FormatOutcome, FormatError> {
    let copy = Document::from_bytes(doc.bytes().to_vec()).map_err(|e| {
        FormatError::Unsupported(format!(
            "the document could not be reopened for the edit: {e}"
        ))
    })?;
    let mut session = EditSession::new(copy);
    let report = session.text_mut().format_text(req, opts)?;
    let (bytes, _) = session.to_incremental_bytes(&pdfcer_model::writer::SaveOptions::identity())?;
    Ok(FormatOutcome::new(bytes, report))
}
