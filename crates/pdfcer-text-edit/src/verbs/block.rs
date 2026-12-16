//! Editing a recognised text block's words, and finding the block under a point.

use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::page_tree;
use pdfcer_session::apply;
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::{SessionCore, encryption_forbids};
use pdfcer_text::text_extract::{self, ExtractOptions};

use super::fontwrites::revisions;
use super::host::TextHost;
use super::splice::text_edit_command;
use crate::block_text::{
    BlockEditError, BlockEditOptions, BlockEditPreview, BlockEditReport, BlockHit, plan_block_text,
};
use crate::cause::UnsupportedCause;
use crate::edit::EditOptions;
use crate::model::{EditableTextModel, LineMarks, detect_cell_regions};
use crate::recognised_block::{
    RecognisedBlockEditPreview, RecognisedBlockEditReport, RecognisedBlockHit, plan_recognised,
    recognised_hit,
};
use crate::reflow::reflow_recognition_options;
use crate::reflow_apply::{ReflowApplyError, table_error};

fn refuse_if_encrypted(core: &SessionCore) -> Result<(), BlockEditError> {
    if encryption_forbids(&core.base, &[PermissionBit::ModifyContents]) {
        return Err(ReflowApplyError::Encrypted.into());
    }
    Ok(())
}

/// What replacing the whole text of block `block_index` would do, without
/// doing it.
///
/// # Errors
///
/// An encrypted document, or whatever planning the block refuses with.
pub fn edit_block_text_preview(
    core: &SessionCore,
    page_index: usize,
    block_index: usize,
    text: &str,
    opts: &BlockEditOptions,
) -> Result<BlockEditPreview, BlockEditError> {
    refuse_if_encrypted(core)?;
    Ok(plan_block_text(&core.view(), page_index, block_index, text, opts)?.preview)
}

/// The recognised block under page point (`x`, `y`), if any.
///
/// # Errors
///
/// A page index out of range, or a page that cannot be extracted.
pub fn block_at_point(
    core: &SessionCore,
    page_index: usize,
    x: f64,
    y: f64,
) -> Result<Option<BlockHit>, BlockEditError> {
    let view = core.view();
    let pages = page_tree::pages_in(&view).map_err(ReflowApplyError::from)?;
    let page = pages
        .get(page_index)
        .ok_or(ReflowApplyError::PageIndex(page_index))?;
    let options = ExtractOptions::default().with_provenance(true);
    let extracted = text_extract::extract_page_view(&view, page, page_index, &options)
        .map_err(ReflowApplyError::from)?;
    let cells = detect_cell_regions(&view, page_index).map_err(table_error)?;
    let content = pdfcer_model::content::ContentStream::from_page(&view, page)
        .map_err(ReflowApplyError::from)?;
    let model =
        EditableTextModel::recognize_with_cells(&extracted, &reflow_recognition_options(), &cells)
            .with_line_marks(LineMarks::scan(&content));
    let Some(block_index) = model.hit_test(x, y).and_then(|p| model.block_at(p)) else {
        return Ok(None);
    };
    Ok(model
        .blocks()
        .get(block_index)
        .map(|b| BlockHit::new(&view, page, &model, block_index, b)))
}

/// Replace the whole text of block `block_index` as one undo entry,
/// `CommandKind::EditBlockText`.
///
/// # Errors
///
/// As [`edit_block_text_preview`], plus a commit that cannot be built.
pub fn edit_block_text<H: TextHost>(
    host: &mut H,
    page_index: usize,
    block_index: usize,
    text: &str,
    opts: &BlockEditOptions,
) -> Result<BlockEditReport, BlockEditError> {
    refuse_if_encrypted(host.core())?;
    let pages = page_tree::pages_in(host.core()).map_err(ReflowApplyError::from)?;
    let page = pages
        .get(page_index)
        .ok_or(ReflowApplyError::PageIndex(page_index))?;
    let content_id = *page
        .contents
        .first()
        .ok_or(BlockEditError::unsupported(UnsupportedCause::NoContents))?;
    let plan = plan_block_text(&host.core().view(), page_index, block_index, text, opts)?;
    let mut report = plan.preview.report;
    let kind = CommandKind::EditBlockText {
        lines_before: report.lines_before,
        lines_after: report.lines_after,
    };
    let prior = revisions(host.core_mut(), plan.font_writes)?;
    let (command, decoupled) = text_edit_command(
        host.core_mut(),
        kind,
        content_id,
        page,
        plan.new_content,
        prior,
        &mut report.disclosures,
    )
    .map_err(|e| {
        BlockEditError::unsupported(UnsupportedCause::CommitFailed {
            detail: e.to_string(),
        })
    })?;
    if let Some(d) = decoupled {
        report.content_object = d.content_object;
        report.extra_objects_emptied = d.emptied;
    }
    apply::commit(host, command);
    Ok(report)
}

/// The recognised block (word-level) under page point (`x`, `y`), if any.
///
/// # Errors
///
/// A page index out of range, or a page that cannot be recognised.
pub fn recognised_block_at_point(
    core: &SessionCore,
    page_index: usize,
    x: f64,
    y: f64,
) -> Result<Option<RecognisedBlockHit>, BlockEditError> {
    recognised_hit(&core.view(), page_index, x, y)
}

/// What a word-level edit of block `block_index` would do, without doing it.
///
/// # Errors
///
/// An encrypted document, or whatever planning refuses with.
pub fn edit_recognised_block_text_preview(
    core: &SessionCore,
    page_index: usize,
    block_index: usize,
    text: &str,
    opts: &EditOptions,
) -> Result<RecognisedBlockEditPreview, BlockEditError> {
    refuse_if_encrypted(core)?;
    Ok(plan_recognised(&core.view(), page_index, block_index, text, opts)?.preview)
}

/// Apply a word-level edit of block `block_index` as one undo entry,
/// `CommandKind::EditRecognisedText`; an edit that changes nothing commits
/// nothing.
///
/// # Errors
///
/// As [`edit_recognised_block_text_preview`], plus a commit that cannot be
/// built.
pub fn edit_recognised_block_text<H: TextHost>(
    host: &mut H,
    page_index: usize,
    block_index: usize,
    text: &str,
    opts: &EditOptions,
) -> Result<RecognisedBlockEditReport, BlockEditError> {
    refuse_if_encrypted(host.core())?;
    let pages = page_tree::pages_in(host.core()).map_err(ReflowApplyError::from)?;
    let page = pages
        .get(page_index)
        .ok_or(ReflowApplyError::PageIndex(page_index))?;
    let content_id = *page
        .contents
        .first()
        .ok_or(BlockEditError::unsupported(UnsupportedCause::NoContents))?;
    let plan = plan_recognised(&host.core().view(), page_index, block_index, text, opts)?;
    let mut report = plan.preview.report;
    let Some(new_content) = plan.new_content else {
        return Ok(report);
    };
    let kind = CommandKind::EditRecognisedText {
        words_changed: report.words_replaced + report.words_deleted,
    };
    let prior = revisions(host.core_mut(), plan.font_writes)?;
    let (command, decoupled) = text_edit_command(
        host.core_mut(),
        kind,
        content_id,
        page,
        new_content,
        prior,
        &mut report.disclosures,
    )
    .map_err(|e| {
        BlockEditError::unsupported(UnsupportedCause::CommitFailed {
            detail: e.to_string(),
        })
    })?;
    report.content_object = decoupled
        .map(|d| d.content_object)
        .or(report.content_object);
    apply::commit(host, command);
    Ok(report)
}
