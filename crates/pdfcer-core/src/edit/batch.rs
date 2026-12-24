//! Batch verbs: several widgets or annotations moved or deleted as ONE undo
//! entry, all-or-nothing.
//!
//! Each verb runs the single-target verb once per target after a
//! [`EditSession::checkpoint`]. A refusal part-way abandons the targets
//! already done (nothing reaches the redo stack) and returns that refusal;
//! success folds every command pushed into one. A batch larger than
//! [`MAX_UNDO_DEPTH`] could not fold, so it is refused before anything runs.

use super::AnnotationsMut;

use super::{
    AnnotationDeletion, AnnotationMove, CommandKind, EditError, EditSession, MAX_UNDO_DEPTH,
};
use crate::dimension::DimensionId;
use crate::object::ObjId;
use crate::vector::Point;

/// What `annotations_mut().move_annotations_each` did to one target.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum AnnotationBatchMove {
    /// A markup, link or other annotation, moved by
    /// [`annotations_mut().move_annotation`](crate::edit::EditSession::annotations_mut)'s rules.
    Annotation(AnnotationMove),
    /// A ce dimension, re-placed by the drag rule: its label anchor moved by
    /// the delta and [`crate::edit::DimensionsMut::place_dimension`] given the placement that
    /// point implies. What it measures does not move.
    Dimension {
        /// The ce dimension the annotation draws.
        dimension: DimensionId,
        /// The `(offset, text_along)` passed to `place_dimension`.
        placement: (f64, f64),
    },
}

impl EditSession {
    /// Run `step` once per target as one undo entry labelled `kind`, or not
    /// at all: on the first refusal everything `step` did is undone and
    /// that refusal returned.
    pub(super) fn all_or_nothing<T, R>(
        &mut self,
        targets: &[T],
        kind: CommandKind,
        step: impl FnMut(&mut Self, &T) -> Result<Option<R>, EditError>,
    ) -> Result<Vec<R>, EditError> {
        use pdfcer_session::batch::{BatchRefusal, all_or_nothing};
        all_or_nothing(self, targets, kind, step).map_err(|e| match e {
            BatchRefusal::TooLarge { targets, limit } => {
                EditError::SelectionTooLargeForOneUndo { targets, limit }
            }
            BatchRefusal::Step(e) => e,
        })
    }
}

impl AnnotationsMut<'_> {
    /// **Move several annotations**, each by its own page-space `(dx, dy)`,
    /// as ONE undo entry.
    ///
    /// A ce dimension is re-placed by the drag rule (see
    /// [`AnnotationBatchMove::Dimension`]), so it stays on what it measures;
    /// every other annotation goes through [`move_annotation`](pdfcer_vector::verbs::annot_handle::AnnotationsMut::move_annotation).
    /// Results are in input order.
    ///
    /// # Errors
    ///
    /// The first target's refusal, with nothing moved:
    /// [`EditError::AnnotationLocked`] for a locked annotation of either
    /// kind (Table 165 bit 8), any [`move_annotation`](pdfcer_vector::verbs::annot_handle::AnnotationsMut::move_annotation) or
    /// [`crate::edit::DimensionsMut::place_dimension`] refusal, and
    /// [`EditError::DimensionNotFound`] for a degenerate ce dimension with
    /// no label anchor. [`EditError::SelectionTooLargeForOneUndo`] for more
    /// than [`MAX_UNDO_DEPTH`] entries.
    pub fn move_annotations_each(
        &mut self,
        moves: &[(ObjId, f64, f64)],
    ) -> Result<Vec<AnnotationBatchMove>, EditError> {
        self.inner
            .session
            .all_or_nothing(moves, CommandKind::MoveAnnotation, |s, &(id, dx, dy)| {
                let Some(dimension) = s.dimensions().dimension_for_annotation(id) else {
                    return s
                        .annotations_mut()
                        .move_annotation(id, dx, dy)
                        .map(|m| Some(AnnotationBatchMove::Annotation(m)));
                };
                let model = pdfcer_dimension::verbs::read_model(&s.core);
                let placement = model
                    .dimension(dimension)
                    .and_then(|r| {
                        let at = r.kind.label_anchor()?;
                        r.kind
                            .placement_from_point(Point::new(at.x + dx, at.y + dy))
                    })
                    .ok_or(EditError::DimensionNotFound { id: dimension.0 })?;
                s.dimensions_mut()
                    .place_dimension(dimension, placement.0, placement.1)?;
                Ok(Some(AnnotationBatchMove::Dimension {
                    dimension,
                    placement,
                }))
            })
    }

    /// **Delete several annotations** as ONE undo entry, all-or-nothing.
    ///
    /// Every id is pre-flighted with [`annotation_deletion_preview`](pdfcer_vector::verbs::annot_handle::Annotations::annotation_deletion_preview)
    /// before anything is deleted. An id a cascade already took (a pop-up
    /// whose parent went first, or an id named twice) is skipped, so the
    /// result holds one [`AnnotationDeletion`] per annotation this call
    /// deleted **by name**, in input order; a cascaded one is reported by
    /// the entry that took it (for example
    /// [`AnnotationDeletion::popup_removed`]).
    ///
    /// # Errors
    ///
    /// Any [`delete_annotation`](pdfcer_vector::verbs::annot_handle::AnnotationsMut::delete_annotation) refusal, for the first id that
    /// refuses; nothing is deleted. [`EditError::SelectionTooLargeForOneUndo`]
    /// for more than [`MAX_UNDO_DEPTH`] ids.
    pub fn delete_annotations(
        &mut self,
        ids: &[ObjId],
    ) -> Result<Vec<AnnotationDeletion>, EditError> {
        if ids.len() > MAX_UNDO_DEPTH {
            return Err(EditError::SelectionTooLargeForOneUndo {
                targets: ids.len(),
                limit: MAX_UNDO_DEPTH,
            });
        }
        for &id in ids {
            self.inner
                .session
                .annotations()
                .annotation_deletion_preview(id)?;
        }
        self.inner
            .session
            .all_or_nothing(ids, CommandKind::DeleteAnnotation, |s, &id| {
                if s.value(id).is_none() {
                    return Ok(None);
                }
                s.annotations_mut().delete_annotation(id).map(Some)
            })
    }
}
