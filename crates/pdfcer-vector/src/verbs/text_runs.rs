//! Surgery on the runs of a text object: delete, move and split, on a page
//! and inside a form XObject.

use pdfcer_session::kind::CommandKind;

use super::ObjectEditError;
use super::host::ObjectHost;
use super::surgery::{
    form_leaf_at, form_surgery_inner, page_objects, vector_surgery, vector_surgery_inner,
};
use crate::outcome::FormSurgeryOutcome;
use crate::{
    PageObjects, PlannedEdit, SplitGranularity, TextObject, VectorEditError, VectorObject,
    plan_delete_text_run, plan_move_text_run, plan_move_text_runs, plan_split_text_object,
    text_object_split_points,
};
use pdfcer_model::content::ContentStream;

/// Narrow a decomposed object to a text object, or refuse with the index and
/// the kind that was found.
pub fn vector_object_as_text(
    obj: &VectorObject,
    index: usize,
) -> Result<&TextObject, VectorEditError> {
    match obj {
        VectorObject::Text(t) => Ok(t),
        VectorObject::Path(_) => Err(VectorEditError::NotAPath {
            index,
            kind: "path",
        }),
        VectorObject::Image(_) => Err(VectorEditError::NotAPath {
            index,
            kind: "image",
        }),
    }
}

/// Object `object_index` of `model` as a text object.
pub fn object_as_text(
    model: &PageObjects,
    object_index: usize,
) -> Result<&TextObject, VectorEditError> {
    let count = model.objects.len();
    let obj = model
        .objects
        .get(object_index)
        .ok_or(VectorEditError::ObjectOutOfRange {
            index: object_index,
            count,
        })?;
    vector_object_as_text(obj, object_index)
}

/// Run `run_index`'s show-operator span, or the out-of-range refusal.
pub fn run_span(
    text: &TextObject,
    run_index: usize,
) -> Result<pdfcer_model::span::ByteSpan, VectorEditError> {
    text.runs
        .get(run_index)
        .map(|r| r.bytes)
        .ok_or(VectorEditError::TextRunOutOfRange {
            index: run_index,
            count: text.runs.len(),
        })
}

/// The split planner the split verb and its preflight share, so the two
/// cannot disagree.
pub fn plan_text_split(
    stream: &ContentStream,
    model: &PageObjects,
    object_index: usize,
    before_runs: &[usize],
) -> Result<PlannedEdit, VectorEditError> {
    let text = object_as_text(model, object_index)?;
    plan_split_text_object(stream, text, before_runs)
}

/// The cuts and disclosures a split plan returns for `text`.
pub fn split_plan_of(
    text: &TextObject,
    granularity: SplitGranularity,
) -> (Vec<usize>, Vec<String>) {
    let points = text_object_split_points(text, granularity);
    let mut disclosures = Vec::new();
    if matches!(granularity, SplitGranularity::Line) {
        disclosures.push(format!(
            "split: pdfcer inferred {} line break(s) among this text object's {} show \
             operator(s) from baselines and spacing — the file does not record where its \
             lines are (ISO 32000-1 14.8). Consecutive operators on one baseline were kept \
             in one piece unless more than one line height of clear space, or a jump back \
             of more than half a line height, separated them; every baseline change starts \
             a new one.",
            points.len(),
            text.runs.len()
        ));
    }
    (points, disclosures)
}

/// Delete run `run_index` of text object `object_index`.
///
/// # Errors
///
/// The shared surgery refusals, or the planner's own.
pub fn delete_text_run<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    object_index: usize,
    run_index: usize,
) -> Result<Vec<String>, ObjectEditError> {
    vector_surgery(
        host,
        CommandKind::DeleteTextRun,
        page_index,
        |stream, model| {
            let text = object_as_text(model, object_index)?;
            Ok(plan_delete_text_run(stream, text, run_index)?)
        },
    )
}

/// Split text object `object_index` before each of `before_runs`.
///
/// # Errors
///
/// The shared surgery refusals, or the planner's own.
pub fn split_text_object<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    object_index: usize,
    before_runs: &[usize],
) -> Result<Vec<String>, ObjectEditError> {
    vector_surgery(
        host,
        CommandKind::SplitTextObject,
        page_index,
        |stream, model| Ok(plan_text_split(stream, model, object_index, before_runs)?),
    )
}

/// Why [`split_text_object`] would refuse, without splitting: `None` when it
/// would proceed. A stale index or a non-text object is an error, not a
/// refusal.
///
/// # Errors
///
/// The shared surgery refusals, a stale object index, or a non-text object.
pub fn text_object_split_refusal<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    object_index: usize,
    before_runs: &[usize],
) -> Result<Option<VectorEditError>, ObjectEditError> {
    use VectorEditError as V;
    match vector_surgery_inner(host, None, page_index, |stream, model| {
        Ok::<_, ObjectEditError>(plan_text_split(stream, model, object_index, before_runs)?)
    }) {
        Ok(_) => Ok(None),
        Err(ObjectEditError::VectorEdit(e @ (V::ObjectOutOfRange { .. } | V::NotAPath { .. }))) => {
            Err(e.into())
        }
        Err(ObjectEditError::VectorEdit(refusal)) => Ok(Some(refusal)),
        Err(other) => Err(other),
    }
}

/// The cuts and disclosures for splitting text object `object_index` at
/// `granularity`. Nothing is mutated.
///
/// # Errors
///
/// A missing page or content, a stale index, or a non-text object.
pub fn text_object_split_plan<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    object_index: usize,
    granularity: SplitGranularity,
) -> Result<(Vec<usize>, Vec<String>), ObjectEditError> {
    let model = page_objects::<H, ObjectEditError>(host, page_index)?;
    let text = object_as_text(&model, object_index)?;
    Ok(split_plan_of(text, granularity))
}

/// Move run `run_index` of text object `object_index` by (`dx`, `dy`).
///
/// # Errors
///
/// The shared surgery refusals, or the planner's own.
pub fn move_text_run<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    object_index: usize,
    run_index: usize,
    dx: f64,
    dy: f64,
) -> Result<Vec<String>, ObjectEditError> {
    vector_surgery(
        host,
        CommandKind::MoveTextRun,
        page_index,
        |stream, model| {
            let text = object_as_text(model, object_index)?;
            Ok(plan_move_text_run(stream, text, run_index, dx, dy)?)
        },
    )
}

/// Move the `runs` of text object `object_index` by (`dx`, `dy`).
///
/// # Errors
///
/// The shared surgery refusals, or the planner's own.
pub fn move_text_runs<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    object_index: usize,
    runs: &[usize],
    dx: f64,
    dy: f64,
) -> Result<Vec<String>, ObjectEditError> {
    vector_surgery(
        host,
        CommandKind::MoveTextRun,
        page_index,
        |stream, model| {
            let text = object_as_text(model, object_index)?;
            Ok(plan_move_text_runs(stream, text, runs, dx, dy)?)
        },
    )
}

/// [`move_text_run`] for a text object inside a form XObject.
///
/// # Errors
///
/// The shared form-surgery refusals, or the planner's own.
pub fn move_text_run_in_form<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    leaf_index: usize,
    run_index: usize,
    dx: f64,
    dy: f64,
) -> Result<FormSurgeryOutcome, ObjectEditError> {
    form_surgery_inner(
        host,
        CommandKind::MoveTextRun,
        page_index,
        leaf_index,
        |stream, model, object_index| {
            let text = object_as_text(model, object_index)?;
            Ok(plan_move_text_run(stream, text, run_index, dx, dy)?)
        },
    )
}

/// [`move_text_runs`] for a text object inside a form XObject.
///
/// # Errors
///
/// The shared form-surgery refusals, or the planner's own.
pub fn move_text_runs_in_form<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    leaf_index: usize,
    runs: &[usize],
    dx: f64,
    dy: f64,
) -> Result<FormSurgeryOutcome, ObjectEditError> {
    form_surgery_inner(
        host,
        CommandKind::MoveTextRun,
        page_index,
        leaf_index,
        |stream, model, object_index| {
            let text = object_as_text(model, object_index)?;
            Ok(plan_move_text_runs(stream, text, runs, dx, dy)?)
        },
    )
}

/// [`delete_text_run`] for a text object inside a form XObject.
///
/// # Errors
///
/// The shared form-surgery refusals, or the planner's own.
pub fn delete_text_run_in_form<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    leaf_index: usize,
    run_index: usize,
) -> Result<FormSurgeryOutcome, ObjectEditError> {
    form_surgery_inner(
        host,
        CommandKind::DeleteTextRun,
        page_index,
        leaf_index,
        |stream, model, object_index| {
            let text = object_as_text(model, object_index)?;
            Ok(plan_delete_text_run(stream, text, run_index)?)
        },
    )
}

/// [`split_text_object`] for a text object inside a form XObject.
///
/// # Errors
///
/// The shared form-surgery refusals, or the planner's own.
pub fn split_text_object_in_form<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    leaf_index: usize,
    before_runs: &[usize],
) -> Result<FormSurgeryOutcome, ObjectEditError> {
    form_surgery_inner(
        host,
        CommandKind::SplitTextObject,
        page_index,
        leaf_index,
        |stream, model, object_index| {
            Ok(plan_text_split(stream, model, object_index, before_runs)?)
        },
    )
}

/// [`text_object_split_plan`] for a text object inside a form XObject.
///
/// # Errors
///
/// A page or leaf out of range, or a leaf that is not text.
pub fn text_object_split_plan_in_form<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    leaf_index: usize,
    granularity: SplitGranularity,
) -> Result<(Vec<usize>, Vec<String>), ObjectEditError> {
    let (leaf, _form) = form_leaf_at::<H, ObjectEditError>(host, page_index, leaf_index)?;
    let text = vector_object_as_text(&leaf.object, leaf_index)?;
    Ok(split_plan_of(text, granularity))
}
