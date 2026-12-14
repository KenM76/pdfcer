//! Move page and in-form objects.

use pdfcer_session::kind::CommandKind;

use super::ObjectEditError;
use super::host::ObjectHost;
use super::surgery::{form_surgery_inner, leaf_siblings, resolve_moves, vector_surgery};
use crate::outcome::FormSurgeryOutcome;
use crate::{
    PageObjects, VectorEditError, VectorObject, object_move_refusal, plan_move_objects,
    plan_move_objects_each,
};

/// The movable objects at `indices`, refusing a stale index or an object that
/// cannot move (under the caller's own numbering).
fn movable(
    model: &PageObjects,
    indices: impl Iterator<Item = usize>,
) -> Result<Vec<&VectorObject>, VectorEditError> {
    let count = model.objects.len();
    indices
        .map(|i| {
            let obj = model
                .objects
                .get(i)
                .ok_or(VectorEditError::ObjectOutOfRange { index: i, count })?;
            match object_move_refusal(obj, i) {
                Some(refusal) => Err(refusal),
                None => Ok(obj),
            }
        })
        .collect()
}

fn each<'m>(
    model: &'m PageObjects,
    indices: impl Iterator<Item = usize>,
    moves: &[(usize, f64, f64)],
) -> Result<Vec<(&'m VectorObject, f64, f64)>, VectorEditError> {
    Ok(resolve_moves(model, indices)?
        .into_iter()
        .zip(moves)
        .map(|(obj, &(_, dx, dy))| (obj, dx, dy))
        .collect())
}

/// Move one object on a page by `(dx, dy)` in page space.
///
/// # Errors
///
/// A refused guard, a stale index, an object that cannot move, or the
/// planner's refusal.
pub fn move_object<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    object_index: usize,
    dx: f64,
    dy: f64,
) -> Result<Vec<String>, ObjectEditError> {
    move_objects(host, page_index, &[object_index], dx, dy)
}

/// Move several objects by one delta in one command.
///
/// # Errors
///
/// As [`move_object`]; one stale index refuses the whole call.
pub fn move_objects<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    object_indices: &[usize],
    dx: f64,
    dy: f64,
) -> Result<Vec<String>, ObjectEditError> {
    vector_surgery(
        host,
        CommandKind::MoveObject,
        page_index,
        |stream, model| {
            let objs = movable(model, object_indices.iter().copied())?;
            Ok(plan_move_objects(stream, &objs, dx, dy)?)
        },
    )
}

/// Move several objects, each by its own delta, in one command.
///
/// # Errors
///
/// As [`move_object`], and a repeated index.
pub fn move_objects_each<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    moves: &[(usize, f64, f64)],
) -> Result<Vec<String>, ObjectEditError> {
    vector_surgery(
        host,
        CommandKind::MoveObject,
        page_index,
        |stream, model| {
            let plan = each(model, moves.iter().map(|m| m.0), moves)?;
            Ok(plan_move_objects_each(stream, &plan)?)
        },
    )
}

/// Move objects inside one form XObject by one delta, named by leaf index.
///
/// # Errors
///
/// As [`move_object`], and a selection spanning forms.
pub fn move_objects_in_form<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    leaf_indices: &[usize],
    dx: f64,
    dy: f64,
) -> Result<FormSurgeryOutcome, ObjectEditError> {
    let siblings = leaf_siblings::<H, ObjectEditError>(host, page_index, leaf_indices)?;
    let Some(&first) = leaf_indices.first() else {
        return Err(ObjectEditError::FormLeafOutOfRange { index: 0, count: 0 });
    };
    form_surgery_inner(
        host,
        CommandKind::MoveObject,
        page_index,
        first,
        |stream, model, _| {
            let objs = movable(model, siblings.iter().copied())?;
            Ok(plan_move_objects(stream, &objs, dx, dy)?)
        },
    )
}

/// Move objects inside one form XObject, each by its own delta.
///
/// # Errors
///
/// As [`move_objects_in_form`], and a repeated leaf.
pub fn move_objects_each_in_form<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    moves: &[(usize, f64, f64)],
) -> Result<FormSurgeryOutcome, ObjectEditError> {
    let leaves: Vec<usize> = moves.iter().map(|m| m.0).collect();
    let siblings = leaf_siblings::<H, ObjectEditError>(host, page_index, &leaves)?;
    let Some(&first) = leaves.first() else {
        return Err(ObjectEditError::FormLeafOutOfRange { index: 0, count: 0 });
    };
    form_surgery_inner(
        host,
        CommandKind::MoveObject,
        page_index,
        first,
        |stream, model, _| {
            let plan = each(model, siblings.iter().copied(), moves)?;
            Ok(plan_move_objects_each(stream, &plan)?)
        },
    )
}
