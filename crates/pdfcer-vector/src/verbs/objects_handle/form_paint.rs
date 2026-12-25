//! Colour, line width, dash and opacity for paths inside a form XObject.

use super::*;
use crate::StrokeStyle;
use crate::outcome::FormPaintOutcome;
impl<H: ObjectsHost> ObjectsMut<'_, H> {
    /// **Recolour paths inside a form XObject** — the form-scoped twin of
    /// `Self::set_object_paint`, with its refusals (spot or calibrated
    /// inks by name, patterns, non-paths), reported by leaf index.
    ///
    /// `leaf_indices` index [`crate::PageObjects::leaves`] and must
    /// all lie in one invocation of one form, as for
    /// `Self::move_objects_in_form`. The edit is in place: it changes every
    /// place the form is drawn, and [`FormPaintOutcome::reach`] says how many
    /// (decision 076; [`EditSession::unshare_form`] is the operator's option).
    ///
    /// # Errors
    ///
    /// As `Self::move_objects_in_form`: [`EditError::FormLeafOutOfRange`],
    /// [`EditError::FormLeafSelectionSpansForms`], the page, encryption and
    /// certification guards — all before anything changes.
    pub fn set_object_paint_in_form(
        &mut self,
        page_index: usize,
        leaf_indices: &[usize],
        fill: Option<Color>,
        stroke: Option<Color>,
    ) -> Result<FormPaintOutcome, H::Error> {
        crate::verbs::form_paint::set_object_paint_in_form(
            &mut *self.session,
            page_index,
            leaf_indices,
            fill,
            stroke,
        )
        .map_err(H::Error::from)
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
    ) -> Result<FormPaintOutcome, H::Error> {
        crate::verbs::form_paint::set_object_stroke_style_in_form(
            &mut *self.session,
            page_index,
            leaf_indices,
            style,
        )
        .map_err(H::Error::from)
    }
}
