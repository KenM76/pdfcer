//! Copy objects inside a form XObject to a clipboard payload (pdfcer-gui
//! request G145).

use super::EditError;
use super::ObjectsMut;
use crate::vector::ObjectClip;

impl ObjectsMut<'_> {
    /// **Copy objects inside a form XObject to a clipboard payload** — the
    /// form-scoped twin of [`crate::edit::Objects::copy_objects`], addressed by
    /// [`crate::vector::PageObjects::leaves`] index.
    ///
    /// Returns the same [`ObjectClip`] `copy_objects` does, so
    /// [`Self::paste_objects`] needs nothing new. Each item's CTM is the
    /// leaf's page-space CTM — the form's placement baked in — so the paste
    /// lands where the leaf was drawn, at the size it was drawn. Resource
    /// names resolve through the form's own `/Resources`, or the page's when
    /// the form has none (ISO 32000-1 §7.8.3), and travel with the clip.
    ///
    /// Reads only: nothing is committed and the undo stack is untouched.
    /// `&mut self` only because the leaf list is the session's cached page
    /// model.
    ///
    /// # Errors
    ///
    /// [`EditError::FormLeafOutOfRange`] (also for an empty selection),
    /// [`EditError::FormLeafSelectionSpansForms`] when the leaves are not in
    /// one invocation of one form, and [`EditError::Clip`] for a resource
    /// name the form does not define.
    pub fn copy_objects_in_form(
        &mut self,
        page_index: usize,
        leaf_indices: &[usize],
    ) -> Result<ObjectClip, EditError> {
        pdfcer_vector::verbs::copy::copy_objects_in_form(
            &mut *self.session,
            page_index,
            leaf_indices,
        )
        .map_err(EditError::from)
    }
}
