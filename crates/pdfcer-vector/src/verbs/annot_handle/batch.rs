//! Batch annotation verbs on [`AnnotationsMut`]: several annotations moved
//! or deleted as ONE undo entry, all-or-nothing.
//!
//! Each verb runs the single-target verb once per target after a
//! checkpoint. A refusal part-way abandons the targets already done (nothing
//! reaches the redo stack) and returns that refusal; success folds every
//! command pushed into one. A batch larger than
//! [`MAX_UNDO_DEPTH`](pdfcer_session::apply::MAX_UNDO_DEPTH) could not fold,
//! so it is refused before anything runs.

use super::*;
use crate::Point;
use pdfcer_dimension::verbs::{dimension_for_annotation, place_dimension, read_model};
use pdfcer_forms::verbs::PasteRefusal;
use pdfcer_session::apply::MAX_UNDO_DEPTH;
use pdfcer_session::batch::{BatchRefusal, all_or_nothing};

/// What `annotations_mut().move_annotations_each` did to one target.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum AnnotationBatchMove {
    /// A markup, link or other annotation, moved by
    /// [`AnnotationsMut::move_annotation`]'s rules.
    Annotation(AnnotationMove),
    /// A ce dimension, re-placed by the drag rule: its label anchor moved by
    /// the delta and `place_dimension` given the placement that point
    /// implies. What it measures does not move.
    Dimension {
        /// The ce dimension the annotation draws.
        dimension: pdfcer_dimension::DimensionId,
        /// The `(offset, text_along)` passed to `place_dimension`.
        placement: (f64, f64),
    },
}

/// The host's refusal for a batch outcome: a selection too large for one undo
/// entry is the same refusal the field batches raise.
pub(super) fn host_refusal<E: From<FormEditError>>(e: BatchRefusal<E>) -> E {
    match e {
        BatchRefusal::TooLarge { targets, limit } => {
            FormEditError::from(PasteRefusal::SelectionTooLargeForOneUndo { targets, limit })
                .into()
        }
        BatchRefusal::Step(e) => e,
    }
}

impl<H: AnnotHost> AnnotationsMut<'_, H> {
    /// **Move several annotations**, each by its own page-space `(dx, dy)`,
    /// as ONE undo entry.
    ///
    /// A ce dimension is re-placed by the drag rule (see
    /// [`AnnotationBatchMove::Dimension`]), so it stays on what it measures;
    /// every other annotation goes through [`Self::move_annotation`].
    /// Results are in input order.
    ///
    /// # Errors
    ///
    /// The first target's refusal, with nothing moved: the annotation-locked
    /// refusal for a locked annotation of either kind (Table 165 bit 8), any
    /// [`Self::move_annotation`] or `place_dimension` refusal, and the
    /// ce-dimension-not-found refusal for a degenerate ce dimension with no
    /// label anchor. A selection of more than
    /// [`MAX_UNDO_DEPTH`] entries is refused.
    pub fn move_annotations_each(
        &mut self,
        moves: &[(ObjId, f64, f64)],
    ) -> Result<Vec<AnnotationBatchMove>, H::Error> {
        all_or_nothing(
            self.session,
            moves,
            CommandKind::MoveAnnotation,
            |s, &(id, dx, dy)| {
                let Some(dimension) = dimension_for_annotation(s.core(), id) else {
                    return AnnotationsMut::new(s)
                        .move_annotation(id, dx, dy)
                        .map(|m| Some(AnnotationBatchMove::Annotation(m)));
                };
                let placement = read_model(s.core())
                    .dimension(dimension)
                    .and_then(|r| {
                        let at = r.kind.label_anchor()?;
                        r.kind
                            .placement_from_point(Point::new(at.x + dx, at.y + dy))
                    })
                    .ok_or_else(|| {
                        H::Error::from(DimensionEditError::DimensionNotFound { id: dimension.0 })
                    })?;
                place_dimension(s, dimension, placement.0, placement.1)
                    .map_err(H::Error::from)?;
                Ok(Some(AnnotationBatchMove::Dimension {
                    dimension,
                    placement,
                }))
            },
        )
        .map_err(host_refusal)
    }

    /// **Delete several annotations** as ONE undo entry, all-or-nothing.
    ///
    /// Every id is pre-flighted with
    /// [`Annotations::annotation_deletion_preview`] before anything is
    /// deleted. An id a cascade already took (a pop-up whose parent went
    /// first, or an id named twice) is skipped, so the result holds one
    /// [`AnnotationDeletion`] per annotation this call deleted **by name**,
    /// in input order; a cascaded one is reported by the entry that took it
    /// (for example [`AnnotationDeletion::popup_removed`]).
    ///
    /// # Errors
    ///
    /// Any [`Self::delete_annotation`] refusal, for the first id that
    /// refuses; nothing is deleted. A selection of more than
    /// [`MAX_UNDO_DEPTH`] ids is refused.
    pub fn delete_annotations(
        &mut self,
        ids: &[ObjId],
    ) -> Result<Vec<AnnotationDeletion>, H::Error> {
        if ids.len() > MAX_UNDO_DEPTH {
            return Err(host_refusal(BatchRefusal::TooLarge {
                targets: ids.len(),
                limit: MAX_UNDO_DEPTH,
            }));
        }
        for &id in ids {
            Annotations::new(&*self.session).annotation_deletion_preview(id)?;
        }
        all_or_nothing(
            self.session,
            ids,
            CommandKind::DeleteAnnotation,
            |s, &id| {
                if s.core().value(id).is_none() {
                    return Ok(None);
                }
                AnnotationsMut::new(s).delete_annotation(id).map(Some)
            },
        )
        .map_err(host_refusal)
    }
}
