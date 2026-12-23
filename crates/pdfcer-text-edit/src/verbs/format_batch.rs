//! Many format requests as one command (request G227).

use pdfcer_model::content::ContentStream;
use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::page_tree;
use pdfcer_session::apply::{self, MAX_UNDO_DEPTH};
use pdfcer_session::checkpoint::{abandon, checkpoint, pushed_since};
use pdfcer_session::fold;
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::encryption_forbids;

use super::format::format_text;
use super::host::TextHost;
use super::splice::text_edit_command;
use crate::edit::EditPlanTarget;
use crate::edit::EditTarget;
use crate::format::{
    PlannedFormat, is_locational_format_error, plan_format_target, walk_target,
};
use crate::format_plan::splice_batch;
use crate::{
    FormatBatch, FormatBatchError, FormatError, FormatOptions, FormatReport, FormatRequest,
};

/// `(request indices, plans)` in application order.
type OncePlans = (Vec<usize>, Vec<PlannedFormat>);

fn at(index: usize, error: FormatError) -> FormatBatchError {
    FormatBatchError::Request {
        index,
        error: Box::new(error),
    }
}

/// The one-walk path; `Ok(None)` when the batch is not eligible for it.
fn format_texts_once<H: TextHost>(
    host: &mut H,
    reqs: &[FormatRequest],
    opts: &FormatOptions,
) -> Result<Option<FormatBatch>, FormatBatchError> {
    let Some(order) = once_order(reqs) else {
        return Ok(None);
    };
    let page_index = reqs.first().map_or(0, |r| r.page_index);
    let pages = page_tree::pages_in(host.core()).map_err(|e| at(0, FormatError::from(e)))?;
    let page = pages
        .get(page_index)
        .ok_or(at(0, FormatError::PageIndex(page_index)))?
        .clone();
    let Some(content_id) = page.contents.first().copied() else {
        return Ok(None);
    };
    let stream = ContentStream::from_page(&host.core().view(), &page)
        .map_err(|e| at(0, FormatError::Content(e)))?;
    let target = EditPlanTarget::page(&page).map_err(|e| at(0, FormatError::from_edit(e)))?;
    let Some((indices, mut planned)) = plan_once(host, &target, &stream, reqs, &order, opts)?
    else {
        return Ok(None);
    };
    let Some(new_content) = splice_batch(&stream.buf, &mut planned) else {
        return Ok(None);
    };
    let mut disclosures = Vec::new();
    let (command, decoupled) = text_edit_command(
        host.core_mut(),
        CommandKind::FormatText,
        content_id,
        &page,
        new_content,
        Vec::new(),
        &mut disclosures,
    )
    .map_err(|e| at(0, FormatError::Unsupported(e.to_string())))?;
    apply::commit(host, command);
    host.take_structure_notes(&mut disclosures);
    let mut reports: Vec<Option<FormatReport>> = vec![None; reqs.len()];
    for (i, p) in indices.into_iter().zip(planned) {
        let mut report = p.report;
        if let Some(d) = &decoupled {
            report.content_object = d.content_object;
            report.extra_objects_emptied = d.emptied;
        }
        if let Some(slot) = reports.get_mut(i) {
            *slot = Some(report);
        }
    }
    Ok(Some(FormatBatch::new(
        reports.into_iter().flatten().collect(),
        disclosures,
        true,
    )))
}

/// Plan every request, in `order`, against one walk of `stream`:
/// `(request indices, plans)` in application order, or `Ok(None)` when a
/// plan is not local to its own edits or the batch belongs in a form.
fn plan_once<H: TextHost>(
    host: &H,
    target: &EditPlanTarget,
    stream: &ContentStream,
    reqs: &[FormatRequest],
    order: &[usize],
    opts: &FormatOptions,
) -> Result<Option<OncePlans>, FormatBatchError> {
    let view = host.core().view();
    let recs = walk_target(&view, target, stream).map_err(|e| at(0, e))?;
    let mut indices = Vec::with_capacity(order.len());
    let mut plans = Vec::with_capacity(order.len());
    for &i in order {
        let Some(req) = reqs.get(i) else { continue };
        match plan_format_target(&view, target, stream, &recs, req, opts) {
            Ok(p) if p.local && p.created_font.is_none() && p.created_alphas.is_empty() => {
                indices.push(i);
                plans.push(p);
            }
            Ok(_) => return Ok(None),
            Err(e)
                if matches!(req.target, EditTarget::Auto) && is_locational_format_error(&e) =>
            {
                return Ok(None);
            }
            Err(e) => return Err(at(i, e)),
        }
    }
    Ok(Some((indices, plans)))
}

/// One `format_text` per request, in descending pinned order, folded
/// into one undo entry; rolled back on the first refusal.
fn format_texts_each<H: TextHost>(
    host: &mut H,
    reqs: &[FormatRequest],
    opts: &FormatOptions,
) -> Result<FormatBatch, FormatBatchError> {
    if reqs.len() > MAX_UNDO_DEPTH {
        return Err(FormatBatchError::TooManyForOneUndo {
            requests: reqs.len(),
            limit: MAX_UNDO_DEPTH,
        });
    }
    let before = checkpoint(host.core());
    let mut reports: Vec<Option<FormatReport>> = vec![None; reqs.len()];
    for i in descending(reqs) {
        let Some(req) = reqs.get(i) else { continue };
        match format_text(host, req, opts) {
            Ok(report) => {
                if let Some(slot) = reports.get_mut(i) {
                    *slot = Some(report);
                }
            }
            Err(e) => {
                abandon(host, before);
                return Err(at(i, e));
            }
        }
    }
    let pushed = pushed_since(host.core(), &before);
    let _ = fold::coalesce(host, pushed, CommandKind::FormatText);
    Ok(FormatBatch::new(
        reports.into_iter().flatten().collect(),
        Vec::new(),
        false,
    ))
}

/// Request indices by descending pinned start (unpinned last, in order).
fn descending(reqs: &[FormatRequest]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..reqs.len()).collect();
    order.sort_by_key(|&i| {
        std::cmp::Reverse(reqs.get(i).and_then(|r| r.pinned_span).map(|s| s.start))
    });
    order
}

/// The application order when the batch can be planned in one walk: every
/// request pinned, on one page, in the page's own content, spans disjoint.
fn once_order(reqs: &[FormatRequest]) -> Option<Vec<usize>> {
    let page = reqs.first()?.page_index;
    let eligible = reqs.iter().all(|r| {
        r.page_index == page
            && r.pinned_span.is_some()
            && matches!(r.target, EditTarget::Auto | EditTarget::PageContents)
    });
    if !eligible {
        return None;
    }
    let order = descending(reqs);
    let spans: Vec<_> = order
        .iter()
        .filter_map(|&i| reqs.get(i).and_then(|r| r.pinned_span))
        .collect();
    let disjoint = spans.windows(2).all(|w| match w {
        [later, earlier] => earlier.start + earlier.len <= later.start,
        _ => true,
    });
    disjoint.then_some(order)
}


/// Apply many format requests as one command and one undo entry; see
/// `TextEditsMut::format_texts` in `pdfcer-core` for the contract.
///
/// # Errors
///
/// [`FormatBatchError`]; on any error nothing is applied.
pub fn format_texts<H: TextHost>(
    host: &mut H,
    reqs: &[FormatRequest],
    opts: &FormatOptions,
) -> Result<FormatBatch, FormatBatchError> {
    if let Some(i) = reqs.iter().position(FormatRequest::is_empty) {
        return Err(at(i, FormatError::NoOp));
    }
    if reqs.is_empty() {
        return Ok(FormatBatch::new(Vec::new(), Vec::new(), true));
    }
    if encryption_forbids(&host.core().base, &[PermissionBit::ModifyContents]) {
        return Err(at(0, FormatError::Encrypted));
    }
    match format_texts_once(host, reqs, opts)? {
        Some(batch) => Ok(batch),
        None => format_texts_each(host, reqs, opts),
    }
}
