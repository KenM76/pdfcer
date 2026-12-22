//! Cutting a mixed selection: content objects plus annotations, as one
//! undoable gesture.

use pdfcer_annot::annot::page_annotations;
use pdfcer_model::object::ObjId;
use pdfcer_model::page_tree;
use pdfcer_session::apply::MAX_UNDO_DEPTH;
use pdfcer_session::fold;
use pdfcer_session::kind::CommandKind;

use super::ObjectEditError;
use super::copy::copy_selection;
use super::delete::delete_objects;
use super::host::ObjectHost;
use crate::{ClipAnnotation, ObjectClip, VectorEditError};

/// The two annotation steps of a cut, which the host owns because the
/// annotation delete cascades through structures this crate does not model.
pub trait CutHost: ObjectHost {
    /// What an annotation step refuses with.
    type Refusal;

    /// Whether deleting `annot` would be refused, without deleting it.
    ///
    /// # Errors
    ///
    /// The refusal the delete itself would raise.
    fn annotation_deletion_preview(&mut self, annot: ObjId) -> Result<(), Self::Refusal>;

    /// Delete `annot`, committing one undo entry.
    ///
    /// # Errors
    ///
    /// The annotation cannot be deleted.
    fn delete_annotation(&mut self, annot: ObjId) -> Result<(), Self::Refusal>;
}

/// A refusal from [`cut_selection`], one variant per `EditError` twin.
#[derive(Debug)]
#[allow(missing_docs)] // each variant is documented on its EditError twin
pub enum CutSelectionError<R> {
    Object(ObjectEditError),
    Annotation(R),
    CutWouldNotSurvive { subtype: String },
    AnnotationHasNoId,
    SelectionTooLargeForOneUndo { targets: usize, limit: usize },
}

impl<R> From<ObjectEditError> for CutSelectionError<R> {
    fn from(e: ObjectEditError) -> Self {
        Self::Object(e)
    }
}

impl<R> From<VectorEditError> for CutSelectionError<R> {
    fn from(e: VectorEditError) -> Self {
        Self::Object(e.into())
    }
}

impl<R> From<pdfcer_model::page_tree::PageTreeError> for CutSelectionError<R> {
    fn from(e: pdfcer_model::page_tree::PageTreeError) -> Self {
        Self::Object(e.into())
    }
}

/// `ObjectsMut::cut_selection`: copy the selection, refuse what a paste could
/// not put back, delete it, and fold the deletions into one undo step.
///
/// Every refusal comes before the first deletion, so a refused cut leaves the
/// document untouched. The fold count is the stack's measured depth change,
/// not the intended command count: an early-returning verb commits none.
///
/// # Errors
///
/// [`CutSelectionError::CutWouldNotSurvive`] for an annotation kind the clip
/// cannot carry, [`CutSelectionError::SelectionTooLargeForOneUndo`] past
/// [`MAX_UNDO_DEPTH`] commands, plus the copy, the page lookup and the host's
/// annotation refusals.
pub fn cut_selection<H: CutHost>(
    host: &mut H,
    page_index: usize,
    object_indices: &[usize],
    annotation_indices: &[usize],
) -> Result<ObjectClip, CutSelectionError<H::Refusal>> {
    let clip = copy_selection(host.core(), page_index, object_indices, annotation_indices)?;
    if let Some(subtype) = unsupported_subtype(&clip) {
        return Err(CutSelectionError::CutWouldNotSurvive { subtype });
    }
    let targets = resolve_annotation_targets(host, page_index, annotation_indices)?;
    let planned = usize::from(!object_indices.is_empty()).saturating_add(targets.len());
    if planned > MAX_UNDO_DEPTH {
        return Err(CutSelectionError::SelectionTooLargeForOneUndo {
            targets: planned,
            limit: MAX_UNDO_DEPTH,
        });
    }
    for &id in &targets {
        host.annotation_deletion_preview(id)
            .map_err(CutSelectionError::Annotation)?;
    }
    let depth_before = host.core().undo.len();
    if !object_indices.is_empty() {
        delete_objects(host, page_index, object_indices)?;
    }
    for &id in &targets {
        // A cascade may already have taken this one; skipped, not refused.
        if host.core().value(id).is_none() {
            continue;
        }
        host.delete_annotation(id)
            .map_err(CutSelectionError::Annotation)?;
    }
    let committed = host.core().undo.len().saturating_sub(depth_before);
    let _ = fold::coalesce(host, committed, CommandKind::CutSelection);
    Ok(clip)
}

/// The first annotation subtype in `clip` that a paste could not restore.
fn unsupported_subtype(clip: &ObjectClip) -> Option<String> {
    clip.annotations.iter().find_map(|a| match a {
        ClipAnnotation::Unsupported { subtype } => Some(subtype.clone()),
        _ => None,
    })
}

/// The annotation object ids at `annotation_indices`, resolved before any
/// deletion because deleting re-indexes `/Annots`.
fn resolve_annotation_targets<H: CutHost>(
    host: &H,
    page_index: usize,
    annotation_indices: &[usize],
) -> Result<Vec<ObjId>, CutSelectionError<H::Refusal>> {
    let mut targets: Vec<ObjId> = Vec::with_capacity(annotation_indices.len());
    if annotation_indices.is_empty() {
        return Ok(targets);
    }
    let core = host.core();
    let slots = page_tree::page_slots(core)?;
    let page_id = slots
        .get(page_index)
        .ok_or(ObjectEditError::PageOutOfRange {
            index: page_index,
            count: slots.len(),
        })?
        .id;
    let all = page_annotations(core, page_id);
    let count = all.len();
    for &i in annotation_indices {
        let annot = all
            .get(i)
            .ok_or(VectorEditError::ObjectOutOfRange { index: i, count })?;
        targets.push(annot.id.ok_or(CutSelectionError::AnnotationHasNoId)?);
    }
    targets.dedup();
    Ok(targets)
}
