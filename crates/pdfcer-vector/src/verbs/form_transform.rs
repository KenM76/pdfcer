//! Transform objects inside a form XObject.

use pdfcer_session::kind::CommandKind;

use super::ObjectEditError;
use super::host::ObjectHost;
use super::surgery::{form_surgery_inner, leaf_siblings, resolve_moves};
use crate::edit::{plan_transform_each_reporting, plan_transform_many_reporting};
use crate::outcome::{FormSurgeryOutcome, positions_to_indices};
use crate::{Matrix, TransformOptions, VectorEditError};

/// Transform the form's objects named by `leaf_indices` by one matrix, in
/// the form's own space.
///
/// # Errors
///
/// A refused guard, a stale or cross-form leaf index, an empty selection, or
/// the planner's refusal.
pub fn transform_objects_in_form<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    leaf_indices: &[usize],
    matrix: Matrix,
    options: TransformOptions,
) -> Result<FormSurgeryOutcome, ObjectEditError> {
    let siblings = leaf_siblings::<H, ObjectEditError>(host, page_index, leaf_indices)?;
    let Some(&first) = leaf_indices.first() else {
        return Err(ObjectEditError::FormLeafOutOfRange { index: 0, count: 0 });
    };
    let mut changed = Vec::new();
    let mut outcome = form_surgery_inner(
        host,
        CommandKind::TransformObjects,
        page_index,
        first,
        |stream, model, _| {
            let count = model.objects.len();
            let objs = siblings
                .iter()
                .map(|&i| {
                    model
                        .objects
                        .get(i)
                        .ok_or(VectorEditError::ObjectOutOfRange { index: i, count })
                })
                .collect::<Result<Vec<_>, _>>()?;
            let (plan, not_kept) = plan_transform_many_reporting(stream, &objs, matrix, options)?;
            changed = not_kept;
            Ok::<_, ObjectEditError>(plan)
        },
    )?;
    outcome.stroke_width_changed = positions_to_indices(&changed, leaf_indices);
    Ok(outcome)
}

/// Transform each named in-form object by its own matrix.
///
/// # Errors
///
/// As [`transform_objects_in_form`]; a repeated leaf refuses the call.
pub fn transform_objects_each_in_form<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    transforms: &[(usize, Matrix)],
    options: TransformOptions,
) -> Result<FormSurgeryOutcome, ObjectEditError> {
    let leaves: Vec<usize> = transforms.iter().map(|t| t.0).collect();
    let siblings = leaf_siblings::<H, ObjectEditError>(host, page_index, &leaves)?;
    let Some(&first) = leaves.first() else {
        return Err(ObjectEditError::FormLeafOutOfRange { index: 0, count: 0 });
    };
    let mut changed = Vec::new();
    let mut outcome = form_surgery_inner(
        host,
        CommandKind::TransformObjects,
        page_index,
        first,
        |stream, model, _| {
            let resolved = resolve_moves(model, siblings.iter().copied())?;
            let plan: Vec<_> = resolved
                .into_iter()
                .zip(transforms)
                .map(|(obj, &(_, m))| (obj, m))
                .collect();
            let (plan, not_kept) = plan_transform_each_reporting(stream, &plan, options)?;
            changed = not_kept;
            Ok::<_, ObjectEditError>(plan)
        },
    )?;
    outcome.stroke_width_changed = positions_to_indices(&changed, &leaves);
    Ok(outcome)
}
