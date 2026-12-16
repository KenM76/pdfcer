//! Changing objects' place in paint order (pdfcer-gui request G157).

#[cfg(doc)]
use super::CommandKind;
use super::ObjectsMut;
use super::{EditError, EditSession};
use crate::object::Dict;
use crate::vector::{RestackOutcome, StackMove};

pub(super) use pdfcer_vector::verbs::resources::ext_gstate;

impl EditSession {
    /// `n` unused `/ExtGState` names for graphics-state resets.
    pub(super) fn free_names(&self, resources: &Dict, n: usize) -> Vec<Vec<u8>> {
        pdfcer_vector::verbs::restack::free_names(&self.graph(), resources, n)
    }
}

impl ObjectsMut<'_> {
    /// Move page objects **to the front, to the back, or one step forward or
    /// backward** in paint order — one command, one undo entry
    /// ([`CommandKind::RestackObjects`]). Indices are into
    /// [`Self::page_objects`]`(page_index).objects`.
    ///
    /// Each moved object's bytes are spliced to the new position wrapped in
    /// `q … Q` that rebuilds the graphics state it was painted under (CTM,
    /// colours, line and text parameters, `/ExtGState`s), and replaced at
    /// the old position by the state changes they made, so neither it nor
    /// anything else renders differently except for what now covers what.
    /// Several objects keep their order relative to each other.
    ///
    /// [`StackMove::Forward`] and [`StackMove::Backward`] step past the
    /// nearest unselected object whose bounding box overlaps the moved one —
    /// the next one that changes what is visible; with none, the object
    /// stays.
    ///
    /// An object cannot be moved out from under its own clip or marked-content
    /// section (an `/OC` layer, a tagged-structure element), nor out of state
    /// a wrapper cannot rebuild. A destination under `gs` operations the
    /// object was not painted under gets a new `/ExtGState` restoring the
    /// object's values (bound under a free `pdfcerRS<n>` name). It then goes to the nearest position that
    /// can hold it, or stays, and [`RestackOutcome::limited`] names it by
    /// index with the reason. [`RestackOutcome::indices`] gives each
    /// requested object's new index, valid for the page's next
    /// `page_objects`.
    ///
    /// Nothing moving (everything already in place, or every object limited
    /// to staying) commits nothing and adds no undo entry.
    ///
    /// # Errors
    ///
    /// - [`crate::vector::VectorEditError::ObjectOutOfRange`] for a bad index.
    /// - [`crate::vector::VectorEditError::OverlappingObjectSpans`] for a page
    ///   whose objects' bytes overlap.
    /// - [`EditError::PageOutOfRange`], [`EditError::VectorEditNoContents`],
    ///   and the encryption and certification guards.
    pub fn restack_objects(
        &mut self,
        page_index: usize,
        object_indices: &[usize],
        how: StackMove,
    ) -> Result<RestackOutcome, EditError> {
        pdfcer_vector::verbs::restack::restack_objects(
            &mut *self.session,
            page_index,
            object_indices,
            how,
        )
        .map_err(EditError::from)
    }
}
