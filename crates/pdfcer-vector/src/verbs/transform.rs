//! Transform objects, and preview the same transform.

use pdfcer_session::apply::SessionHost;
use pdfcer_session::kind::CommandKind;

use super::ObjectEditError;
use super::host::ObjectHost;
use super::surgery::{resolve_moves, resolve_objects, vector_plan_only, vector_surgery_inner};
use crate::edit::{plan_transform_each_reporting, plan_transform_many_reporting};
use crate::outcome::TransformOutcome;
use crate::{Matrix, TransformOptions, VectorObject};

/// What the transform would do, committing nothing: the verb's own planner
/// run without the commit, so preview and verb cannot disagree.
///
/// # Errors
///
/// A refused guard, a stale index, or the planner's refusal.
pub fn transform_preview<H: SessionHost + ?Sized>(
    host: &H,
    page_index: usize,
    object_indices: &[usize],
    matrix: Matrix,
    options: TransformOptions,
) -> Result<TransformOutcome, ObjectEditError> {
    let mut changed = Vec::new();
    let planned = vector_plan_only(host, page_index, |stream, model| {
        let objs = resolve_objects(model, object_indices)?;
        let refs: Vec<&VectorObject> = objs.to_vec();
        let (plan, not_kept) = plan_transform_many_reporting(stream, &refs, matrix, options)?;
        changed = not_kept;
        Ok::<_, ObjectEditError>(plan)
    })?;
    Ok(TransformOutcome::from_plan(
        planned,
        &changed,
        object_indices,
    ))
}

/// Wrap the selected objects in one transform.
///
/// # Errors
///
/// As [`transform_preview`].
pub fn transform_objects<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    object_indices: &[usize],
    matrix: Matrix,
    options: TransformOptions,
) -> Result<TransformOutcome, ObjectEditError> {
    let mut changed = Vec::new();
    let planned = vector_surgery_inner(
        host,
        Some(CommandKind::TransformObjects),
        page_index,
        |stream, model| {
            let objs = resolve_objects(model, object_indices)?;
            let refs: Vec<&VectorObject> = objs.to_vec();
            let (plan, not_kept) = plan_transform_many_reporting(stream, &refs, matrix, options)?;
            changed = not_kept;
            Ok::<_, ObjectEditError>(plan)
        },
    )?;
    Ok(TransformOutcome::from_plan(
        planned,
        &changed,
        object_indices,
    ))
}

/// Transform each selected object by its own matrix.
///
/// # Errors
///
/// As [`transform_preview`], and a repeated index.
pub fn transform_objects_each<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    transforms: &[(usize, Matrix)],
    options: TransformOptions,
) -> Result<TransformOutcome, ObjectEditError> {
    let mut changed = Vec::new();
    let planned = vector_surgery_inner(
        host,
        Some(CommandKind::TransformObjects),
        page_index,
        |stream, model| {
            let resolved = resolve_moves(model, transforms.iter().map(|t| t.0))?;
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
    let indices: Vec<usize> = transforms.iter().map(|t| t.0).collect();
    Ok(TransformOutcome::from_plan(planned, &changed, &indices))
}
