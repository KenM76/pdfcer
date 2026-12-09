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
    use crate::text_edit::FormatError as FmtError;
    use crate::text_edit::format::plan_format;

    // The pre-checks `plan_format` assumes (mirrors the free
    // `set_format`): a no-op request and encryption are refused before
    // any surgery.
    //
    // `FormatRequest::is_empty` is the one emptiness predicate, shared with
    // the free function so a new operation field cannot become a phantom
    // `NoOp` on one path only.
    if req.is_empty() {
        return Err(FmtError::NoOp);
    }
    if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::ModifyContents]) {
        return Err(FmtError::Encrypted);
    }
    let pages = this.pages()?;
    let page = pages
        .get(req.page_index)
        .ok_or(FmtError::PageIndex(req.page_index))?
        .clone();

    // The page's own `/Contents` first, for the same reason
    // `Self::edit_text` keeps this branch separate: this
    // path reads the session's ALREADY-EDITED raw stream through
    // `current_page_content`, which is what makes sequential format edits
    // accumulate, and that read is not interchangeable with a fresh decode.
    let mut page_attempt = if matches!(
        req.target,
        crate::text_edit::EditTarget::Auto | crate::text_edit::EditTarget::PageContents
    ) {
        match page.contents.first().copied() {
            Some(content_id) => {
                let stream = this
                    .current_page_content(&page)
                    .map_err(FmtError::Content)?;
                match plan_format(&this.view(), &page, &stream, req, opts) {
                    Ok(plan) => {
                        let mut report = plan.report;
                        let mut prior = Vec::new();
                        // The plan may require a `/Font`
                        // resource that does not exist yet. It goes into
                        // the SAME command, so one undo removes both the
                        // restyle and the resource it needed -- an undo
                        // that left the font behind would leave an
                        // orphaned object the operator never asked for.
                        if let Some(created) = plan.created_font {
                            let (writes, shared) = this
                                .font_resource_writes(page.id, true, &created)
                                .map_err(|e| {
                                    // The only realistic failure is
                                    // object-number exhaustion. Named
                                    // rather than collapsed into a
                                    // generic refusal, because "this
                                    // document cannot take another
                                    // object" is actionable and "the
                                    // font change failed" is not.
                                    FmtError::Unsupported(format!(
                                        "the new font resource could not be allocated: {e}"
                                    ))
                                })?;
                            prior = writes;
                            if shared {
                                report.disclosures.push(
                                    "font: this page's /Resources is an object SHARED with \
                                     other pages, so the new font resource is visible to \
                                     them too. It is unreferenced there and changes nothing \
                                     about how they render -- pdfcer patches the shared \
                                     dictionary rather than cloning it, because cloning \
                                     would silently restructure the document as a side \
                                     effect of a restyle."
                                        .to_owned(),
                                );
                            }
                        }
                        this.bind_alpha_writes(
                            &mut prior,
                            page.id,
                            true,
                            &plan.created_alphas,
                            &mut report.disclosures,
                        );
                        let (command, decoupled) = this
                            .text_edit_command(
                                CommandKind::FormatText,
                                content_id,
                                &page,
                                plan.new_content,
                                prior,
                                &mut report.disclosures,
                            )
                            .map_err(|e| FmtError::Unsupported(e.to_string()))?;
                        if let Some(d) = decoupled {
                            report.content_object = d.content_object;
                            report.extra_objects_emptied = d.emptied;
                        }
                        this.commit(command);
                        this.take_structure_notes(&mut report.disclosures);
                        return Ok(report);
                    }
                    Err(e) => Some(e),
                }
            }
            None => None,
        }
    } else {
        None
    };
    if let Some(e) = page_attempt {
        if crate::text_edit::format::is_locational_format_error(&e) {
            page_attempt = Some(e);
        } else {
            return Err(e);
        }
    }
    if matches!(req.target, crate::text_edit::EditTarget::PageContents) {
        return Err(page_attempt
            .unwrap_or_else(|| FmtError::Unsupported("the page has no /Contents".to_owned())));
    }

    this.format_text_in_form(&page, req, opts, page_attempt)
}

fn reflow_block(
    this: &mut EditSession,
    page_index: usize,
    block_index: usize,
    req: &crate::text_edit::ReflowRequest,
) -> Result<crate::text_edit::ReflowApplyReport, crate::text_edit::ReflowApplyError> {
    use crate::text_edit::ReflowApplyError as RErr;
    use crate::text_edit::reflow_apply::plan_reflow_from_doc;

    if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::ModifyContents]) {
        return Err(RErr::Encrypted);
    }
    let pages = this.pages()?;
    let page = pages.get(page_index).ok_or(RErr::PageIndex(page_index))?;
    let content_id = *page.contents.first().ok_or(RErr::Unsupported(
        crate::text_edit::UnsupportedCause::NoContents,
    ))?;

    // The planner reads the SESSION VIEW, and `ContentStream::from_page`
    // concatenates every `/Contents` entry, so text appended this session is
    // in the plan's source and survives the consolidation. If the planner
    // ever reads less than the whole page, a guard must return; the test
    // `reflow_keeps_text_added_this_session` asserts the surviving text.

    let mut plan = plan_reflow_from_doc(&this.view(), page_index, block_index, req)?;
    let kind = CommandKind::ReflowBlock {
        lines_before: plan.report.lines_before,
        lines_after: plan.report.lines_after,
    };
    let (command, decoupled) = this
        .text_edit_command(
            kind,
            content_id,
            page,
            plan.new_content,
            Vec::new(),
            &mut plan.report.disclosures,
        )
        .map_err(|e| {
            crate::text_edit::ReflowApplyError::Unsupported(
                crate::text_edit::UnsupportedCause::CommitFailed {
                    detail: e.to_string(),
                },
            )
        })?;
    if let Some(d) = decoupled {
        plan.report.content_object = d.content_object;
        plan.report.extra_objects_emptied = d.emptied;
    }
    this.commit(command);
    Ok(plan.report)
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
    if crate::encryption_gate::forbids(doc, &[crate::crypto::PermissionBit::ModifyContents]) {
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
    let (bytes, _) = session.to_incremental_bytes(&crate::writer::SaveOptions::identity())?;
    Ok(FormatOutcome::new(bytes, report))
}
