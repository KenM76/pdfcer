//! Colour, line width, dash and opacity for paths inside a form XObject
//! (pdfcer-gui request G142): the form-scoped twins of `set_object_paint`
//! and `set_object_stroke_style`.

use super::ObjectsMut;
use super::{
    CommandKind, EditError, EditSession, FormExtras, FormPaintOutcome, FormSurgeryOutcome,
};
use crate::vector::{StrokeStyle, VectorEditError, VectorObject};

impl EditSession {
    /// Wrap `leaves` (page leaf indices, one invocation) in their form's
    /// stream with `plan`, as one command.
    pub(super) fn wrap_leaves(
        &mut self,
        kind: CommandKind,
        page_index: usize,
        leaves: &[usize],
        extras: FormExtras,
        plan: impl FnOnce(
            &crate::content::ContentStream,
            &[&VectorObject],
        ) -> Result<crate::vector::PlannedEdit, VectorEditError>,
    ) -> Result<FormSurgeryOutcome, EditError> {
        pdfcer_vector::verbs::form_paint::wrap_leaves::<_, EditError>(
            self, kind, page_index, leaves, extras, plan,
        )
    }
}

impl ObjectsMut<'_> {
    /// **Recolour paths inside a form XObject** — the form-scoped twin of
    /// [`Self::set_object_paint`], with its refusals (spot or calibrated
    /// inks by name, patterns, non-paths), reported by leaf index.
    ///
    /// `leaf_indices` index [`crate::vector::PageObjects::leaves`] and must
    /// all lie in one invocation of one form, as for
    /// [`Self::move_objects_in_form`]. The edit is in place: it changes every
    /// place the form is drawn, and [`FormPaintOutcome::reach`] says how many
    /// (decision 076; [`EditSession::unshare_form`] is the operator's option).
    ///
    /// # Errors
    ///
    /// As [`Self::move_objects_in_form`]: [`EditError::FormLeafOutOfRange`],
    /// [`EditError::FormLeafSelectionSpansForms`], the page, encryption and
    /// certification guards — all before anything changes.
    pub fn set_object_paint_in_form(
        &mut self,
        page_index: usize,
        leaf_indices: &[usize],
        fill: Option<crate::annot_author::Color>,
        stroke: Option<crate::annot_author::Color>,
    ) -> Result<FormPaintOutcome, EditError> {
        pdfcer_vector::verbs::form_paint::set_object_paint_in_form(
            &mut *self.session,
            page_index,
            leaf_indices,
            fill,
            stroke,
        )
        .map_err(EditError::from)
    }

    /// **Set line width, dash and/or opacity of paths inside a form
    /// XObject** — the form-scoped twin of [`Self::set_object_stroke_style`].
    ///
    /// Addressing and reach as [`Self::set_object_paint_in_form`]. The
    /// opacity's `/ExtGState` is bound in the **form's** `/Resources`, so
    /// every invocation finds it. Images and nested forms inside the form
    /// take the opacity only, as on the page.
    ///
    /// # Errors
    ///
    /// As [`Self::set_object_paint_in_form`], plus
    /// [`VectorEditError::InvalidStrokeStyle`] for a bad value and
    /// [`EditError::FormInheritsResources`] when opacity is asked of a form
    /// with no `/Resources` of its own.
    pub fn set_object_stroke_style_in_form(
        &mut self,
        page_index: usize,
        leaf_indices: &[usize],
        style: &StrokeStyle,
    ) -> Result<FormPaintOutcome, EditError> {
        pdfcer_vector::verbs::form_paint::set_object_stroke_style_in_form(
            &mut *self.session,
            page_index,
            leaf_indices,
            style,
        )
        .map_err(EditError::from)
    }
}
