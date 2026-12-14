//! Recolour objects.

use pdfcer_forms::annot_author::Color;
use pdfcer_session::kind::CommandKind;

use super::ObjectEditError;
use super::host::ObjectHost;
use super::surgery::{page_objects, vector_surgery};
use crate::outcome::{PaintOutcome, PaintRefusal, PaintRefusalReason};
use crate::{PathPaint, VectorEditError, VectorObject, plan_recolour};

/// Why `obj` cannot take the requested fill or stroke, or `None` when it can.
/// Text and images carry colour elsewhere; a colour space pdfcer does not
/// decode, or a pattern, is refused rather than overwritten.
#[doc(hidden)]
#[must_use]
pub fn paint_refusal(
    obj: &VectorObject,
    index: usize,
    fill: bool,
    stroke: bool,
) -> Option<PaintRefusal> {
    let VectorObject::Path(p) = obj else {
        return Some(not_a_path(index));
    };
    [(fill, &p.fill_paint), (stroke, &p.stroke_paint)]
        .into_iter()
        .filter(|(want, _)| *want)
        .find_map(|(_, paint)| match paint {
            PathPaint::Other { space, pattern, .. } => Some(PaintRefusal::from_parts(
                index,
                if *pattern {
                    PaintRefusalReason::Pattern
                } else {
                    PaintRefusalReason::UndecodedColourSpace
                },
                space.clone(),
            )),
            _ => None,
        })
}

/// The refusal for an object that is not a path.
#[doc(hidden)]
#[must_use]
pub const fn not_a_path(index: usize) -> PaintRefusal {
    PaintRefusal::from_parts(index, PaintRefusalReason::NotAPath, None)
}

/// Set the fill and/or stroke of the selected paths; the rest are named in
/// the outcome, never silently skipped.
///
/// # Errors
///
/// A refused guard, a stale index, or the planner's refusal.
pub fn set_object_paint<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    object_indices: &[usize],
    fill: Option<Color>,
    stroke: Option<Color>,
) -> Result<PaintOutcome, ObjectEditError> {
    let model = page_objects::<H, ObjectEditError>(host, page_index)?;
    let count = model.objects.len();
    let mut accepted: Vec<usize> = Vec::new();
    let mut refused: Vec<PaintRefusal> = Vec::new();
    for &i in object_indices {
        let obj = model
            .objects
            .get(i)
            .ok_or(VectorEditError::ObjectOutOfRange { index: i, count })?;
        match paint_refusal(obj, i, fill.is_some(), stroke.is_some()) {
            Some(r) => refused.push(r),
            None => accepted.push(i),
        }
    }
    if accepted.is_empty() {
        return Ok(PaintOutcome::from_parts(Vec::new(), refused, Vec::new()));
    }
    vector_surgery(
        host,
        CommandKind::SetObjectPaint,
        page_index,
        |stream, model| {
            let count = model.objects.len();
            let objs = accepted
                .iter()
                .map(|&i| {
                    model
                        .objects
                        .get(i)
                        .ok_or(VectorEditError::ObjectOutOfRange { index: i, count })
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok::<_, ObjectEditError>(plan_recolour(stream, &objs, fill, stroke)?)
        },
    )?;
    Ok(PaintOutcome::from_parts(accepted, refused, Vec::new()))
}
