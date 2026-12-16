//! Fitting a run to a width and merging runs, on a page and inside a form
//! XObject.

use pdfcer_model::content::ContentStream;
use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::object::{Dict, ObjId, Object};
use pdfcer_model::span::ByteSpan;
use pdfcer_session::apply;
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::{SessionCore, encryption_forbids};
use pdfcer_session::signature_status::census;
use pdfcer_vector::PageObjects;
use pdfcer_vector::edit::text_run_width_scale;
use pdfcer_vector::verbs::ObjectEditError;
use pdfcer_vector::verbs::host::ObjectHost;
use pdfcer_vector::verbs::surgery::{
    form_invocation_reach, form_leaf_at, form_model, page_objects,
};
use pdfcer_vector::verbs::text_runs::{object_as_text, run_span};

use super::format::format_text;
use super::host::TextHost;
use super::splice::{form_edit_command, text_edit_command};
use crate::edit::{EditPlanTarget, EditTarget, FollowerDisposition};
use crate::format::{FormatError, FormatOptions, FormatReport, FormatRequest};
use crate::forms;
use crate::merge::{MergeOptions, MergeReport, plan_merge};

/// A text verb's report, plus the reach of the shared form it changed.
///
/// A form's content stream is shared by every place it is drawn, so the
/// change shows at `invocations` places on `pages` pages; a shell should
/// say so when either is above 1.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct FormTextOutcome<R> {
    /// What the page verb would report for the same change.
    pub report: R,
    /// The form XObject whose stream was rewritten.
    pub form: ObjId,
    /// How many `Do` invocations draw the form, across the document.
    pub invocations: usize,
    /// How many pages draw it at least once.
    pub pages: usize,
}

/// How a verb here turns a session-level refusal into a [`FormatError`]; the
/// wrapping session supplies its own mapping so each message stays as that
/// session words it.
pub type MapRefusal = fn(ObjectEditError) -> FormatError;

struct FormTextLeaf {
    form: ObjId,
    form_dict: Dict,
    stream: ContentStream,
    model: PageObjects,
    object_index: usize,
}

fn guard_modify(core: &SessionCore) -> Result<(), FormatError> {
    if encryption_forbids(&core.base, &[PermissionBit::ModifyContents]) {
        return Err(FormatError::Encrypted);
    }
    Ok(())
}

fn form_text_leaf<H: ObjectHost>(
    host: &mut H,
    page_index: usize,
    leaf_index: usize,
    map: MapRefusal,
) -> Result<FormTextLeaf, FormatError> {
    guard_modify(host.core())?;
    if let Some(permission) = census(host.core()).structural_refusal() {
        return Err(map(ObjectEditError::CertificationForbidsChange {
            permission,
        }));
    }
    let (leaf, form) =
        form_leaf_at::<H, ObjectEditError>(host, page_index, leaf_index).map_err(map)?;
    let stream =
        ContentStream::from_form(&host.core().view(), form).map_err(FormatError::Content)?;
    let Some(Object::Stream(form_stream)) = host.core().value(form) else {
        return Err(FormatError::Unsupported(format!(
            "object {} is not a form XObject stream",
            form.num
        )));
    };
    let form_dict = form_stream.dict.clone();
    let model = form_model(host.core(), page_index, &stream, &form_dict, &leaf);
    Ok(FormTextLeaf {
        form,
        form_dict,
        stream,
        model,
        object_index: leaf.form_object_index,
    })
}

fn form_plan_target(core: &SessionCore, page_index: usize, form: ObjId) -> Option<EditPlanTarget> {
    let pages = pdfcer_model::page_tree::pages_in(core).ok()?;
    let page = pages.get(page_index)?;
    let view = core.view();
    let form_ref = forms::scan_page_forms(&view, page)
        .forms
        .into_iter()
        .find(|f| f.id == form)?;
    let invocations = forms::invocation_map(&view)
        .remove(&form.num)
        .unwrap_or_default();
    Some(EditPlanTarget::form(form_ref, invocations))
}

fn form_text_outcome<R>(core: &SessionCore, report: R, form: ObjId) -> FormTextOutcome<R> {
    let (invocations, pages) = form_invocation_reach(core, form);
    FormTextOutcome {
        report,
        form,
        invocations,
        pages,
    }
}

/// Set the run at `span` in `target` to `width_pts` page points, where
/// `scale` is page points per text-space unit along its baseline.
fn fit_run_to_width<H: TextHost>(
    host: &mut H,
    page_index: usize,
    target: EditTarget,
    span: ByteSpan,
    scale: f64,
    width_pts: f64,
) -> Result<FormatReport, FormatError> {
    let mut req = FormatRequest::whole_operator(page_index, span).target(target);
    req.fit_width = Some(width_pts / scale);
    let opts = FormatOptions {
        disposition: FollowerDisposition::Pin,
        ..FormatOptions::default()
    };
    let mut report = format_text(host, &req, &opts)?;
    if let Some((_, pct)) = report.h_scale_change {
        report.disclosures.push(format!(
            "The text was fitted to {width_pts:.2} pt wide by setting its horizontal \
             scaling to {pct:.2}%; nothing after it moved."
        ));
    }
    Ok(report)
}

/// Fit run `run_index` of text object `object_index` to `width_pts` page
/// points by horizontal scaling. One undo entry, `CommandKind::FormatText`.
///
/// # Errors
///
/// An encrypted document, a non-positive or non-finite width, a stale index,
/// or the restyle's own refusals.
pub fn set_text_run_width<H: TextHost + ObjectHost>(
    host: &mut H,
    page_index: usize,
    object_index: usize,
    run_index: usize,
    width_pts: f64,
    map: MapRefusal,
) -> Result<FormatReport, FormatError> {
    guard_modify(host.core())?;
    if !(width_pts.is_finite() && width_pts > 0.0) {
        return Err(FormatError::BadTargetWidth(width_pts));
    }
    let model = page_objects::<H, ObjectEditError>(host, page_index).map_err(map)?;
    let text = object_as_text(&model, object_index)?;
    let scale = text_run_width_scale(text, run_index)?;
    let span = run_span(text, run_index)?;
    fit_run_to_width(
        host,
        page_index,
        EditTarget::PageContents,
        span,
        scale,
        width_pts,
    )
}

/// Merge `runs` of text object `object_index` into one. One undo entry,
/// `CommandKind::MergeTextRuns`.
///
/// # Errors
///
/// An encrypted document, a stale index, a merge the planner refuses, or a
/// commit that cannot be built.
pub fn merge_text_runs<H: TextHost + ObjectHost>(
    host: &mut H,
    page_index: usize,
    object_index: usize,
    runs: &[usize],
    opts: &MergeOptions,
    map: MapRefusal,
) -> Result<MergeReport, FormatError> {
    guard_modify(host.core())?;
    let model = page_objects::<H, ObjectEditError>(host, page_index).map_err(map)?;
    let text = object_as_text(&model, object_index)?;
    if let Some(refusal) = pdfcer_vector::text_merge_refusal(text, runs) {
        return Err(refusal.into());
    }
    let spans: Vec<ByteSpan> = runs
        .iter()
        .filter_map(|&i| text.runs.get(i).map(|r| r.bytes))
        .collect();
    let pages = pdfcer_model::page_tree::pages_in(host.core())?;
    let page = pages
        .get(page_index)
        .ok_or(FormatError::PageIndex(page_index))?
        .clone();
    let target = EditPlanTarget::page(&page).map_err(FormatError::from_edit)?;
    let view = host.core().view();
    let stream = ContentStream::from_page(&view, &page).map_err(FormatError::Content)?;
    let mut plan = plan_merge(&view, &target, &stream, &spans, opts)?;
    let (command, _) = text_edit_command(
        host.core_mut(),
        CommandKind::MergeTextRuns,
        target.content_id,
        &page,
        plan.new_content,
        Vec::new(),
        &mut plan.report.disclosures,
    )
    .map_err(|e| FormatError::Unsupported(e.to_string()))?;
    apply::commit(host, command);
    Ok(plan.report)
}

/// [`set_text_run_width`] for a text object inside a form XObject. `width_pts`
/// is page points at this placement; every other place the form is drawn
/// changes by the same horizontal scaling.
///
/// # Errors
///
/// As [`set_text_run_width`], plus a leaf out of range and the certification
/// refusal.
pub fn set_text_run_width_in_form<H: TextHost + ObjectHost>(
    host: &mut H,
    page_index: usize,
    leaf_index: usize,
    run_index: usize,
    width_pts: f64,
    map: MapRefusal,
) -> Result<FormTextOutcome<FormatReport>, FormatError> {
    if !(width_pts.is_finite() && width_pts > 0.0) {
        return Err(FormatError::BadTargetWidth(width_pts));
    }
    let leaf = form_text_leaf(host, page_index, leaf_index, map)?;
    let text = object_as_text(&leaf.model, leaf.object_index)?;
    let scale = text_run_width_scale(text, run_index)?;
    let span = run_span(text, run_index)?;
    let target = EditTarget::Form {
        object: leaf.form.num,
    };
    let report = fit_run_to_width(host, page_index, target, span, scale, width_pts)?;
    Ok(form_text_outcome(host.core(), report, leaf.form))
}

/// [`merge_text_runs`] for a text object inside a form XObject; the merge
/// shows wherever the form is drawn.
///
/// # Errors
///
/// As [`merge_text_runs`], plus a leaf out of range and the certification
/// refusal.
pub fn merge_text_runs_in_form<H: TextHost + ObjectHost>(
    host: &mut H,
    page_index: usize,
    leaf_index: usize,
    runs: &[usize],
    opts: &MergeOptions,
    map: MapRefusal,
) -> Result<FormTextOutcome<MergeReport>, FormatError> {
    let leaf = form_text_leaf(host, page_index, leaf_index, map)?;
    let text = object_as_text(&leaf.model, leaf.object_index)?;
    if let Some(refusal) = pdfcer_vector::text_merge_refusal(text, runs) {
        return Err(refusal.into());
    }
    let spans: Vec<ByteSpan> = runs
        .iter()
        .filter_map(|&i| text.runs.get(i).map(|r| r.bytes))
        .collect();
    let target = form_plan_target(host.core(), page_index, leaf.form)
        .ok_or_else(|| FormatError::Unsupported("the form is not drawn on this page".into()))?;
    let plan = plan_merge(&host.core().view(), &target, &leaf.stream, &spans, opts)?;
    let command = form_edit_command(
        host.core_mut(),
        CommandKind::MergeTextRuns,
        leaf.form,
        &leaf.form_dict,
        plan.new_content,
    );
    apply::commit(host, command);
    Ok(form_text_outcome(host.core(), plan.report, leaf.form))
}
