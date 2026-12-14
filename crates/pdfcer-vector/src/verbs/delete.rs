//! Delete page and in-form objects.

use pdfcer_session::kind::CommandKind;

use super::ObjectEditError;
use super::host::ObjectHost;
use super::surgery::{form_surgery_inner, leaf_siblings, vector_surgery};
use crate::outcome::FormSurgeryOutcome;
use crate::{PageObjects, VectorEditError, VectorObject, plan_delete, plan_delete_many};

fn objects_at<'m>(
    model: &'m PageObjects,
    indices: &[usize],
) -> Result<Vec<&'m VectorObject>, VectorEditError> {
    let count = model.objects.len();
    indices
        .iter()
        .map(|&i| {
            model
                .objects
                .get(i)
                .ok_or(VectorEditError::ObjectOutOfRange { index: i, count })
        })
        .collect()
}

/// Delete one object from a page; returns the planner's disclosures.
///
/// # Errors
///
/// A refused guard, a stale index, or the planner's refusal.
pub fn delete_object<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    object_index: usize,
) -> Result<Vec<String>, ObjectEditError> {
    vector_surgery(
        host,
        CommandKind::DeleteObject,
        page_index,
        |stream, model| {
            let count = model.objects.len();
            let obj = model
                .objects
                .get(object_index)
                .ok_or(VectorEditError::ObjectOutOfRange {
                    index: object_index,
                    count,
                })?;
            Ok(plan_delete(stream, obj)?)
        },
    )
}

/// Delete several objects from a page in one command.
///
/// # Errors
///
/// As [`delete_object`]; one stale index refuses the whole call.
pub fn delete_objects<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    object_indices: &[usize],
) -> Result<Vec<String>, ObjectEditError> {
    vector_surgery(
        host,
        CommandKind::DeleteObject,
        page_index,
        |stream, model| {
            let objs = objects_at(model, object_indices)?;
            Ok(plan_delete_many(stream, &objs)?)
        },
    )
}

/// Delete objects inside one form XObject, named by leaf index.
///
/// # Errors
///
/// As [`delete_object`], and a selection spanning forms.
pub fn delete_objects_in_form<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    leaf_indices: &[usize],
) -> Result<FormSurgeryOutcome, ObjectEditError> {
    let siblings = leaf_siblings::<H, ObjectEditError>(host, page_index, leaf_indices)?;
    let Some(&first) = leaf_indices.first() else {
        return Err(ObjectEditError::FormLeafOutOfRange { index: 0, count: 0 });
    };
    form_surgery_inner(
        host,
        CommandKind::DeleteObject,
        page_index,
        first,
        |stream, model, _| {
            let objs = objects_at(model, &siblings)?;
            Ok(plan_delete_many(stream, &objs)?)
        },
    )
}
