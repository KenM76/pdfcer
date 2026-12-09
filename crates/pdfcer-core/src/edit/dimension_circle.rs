//! Showing and hiding a radius/diameter ce dimension's circle (pdfcer-gui
//! request G329).

use super::{DimensionsMut, EditError};
use crate::dimension::DimensionId;

impl DimensionsMut<'_> {
    /// **Show or hide the circle of a radius/diameter ce dimension**, as one
    /// undoable command that regenerates its `/AP` and the sidecar.
    ///
    /// The leader, label and any centre mark stay; the fit, the value and
    /// the placement are untouched. A hidden circle saves and reopens hidden
    /// (sidecar `/ShowCircle false`); snap targets on it carry
    /// `drawn: false` ([`crate::vector::CeDimensionTarget`]). The circle's
    /// own stroke is a style property: [`crate::dimension::PartStroke`] in
    /// `circle` on [`crate::dimension::StyleOverrides`] /
    /// [`crate::dimension::GroupStyle`].
    ///
    /// Setting it to its current value still commits, as
    /// [`crate::edit::DimensionsMut::set_dimension_display`] does: compare before calling to
    /// suppress a no-op press.
    ///
    /// # Errors
    ///
    /// [`EditError::DimensionNotFound`] for an unknown id;
    /// [`EditError::NotACircularDimension`] for any kind but
    /// [`DimensionKind::Circular`]; plus the encryption,
    /// enforced-certification and newer-sidecar guards.
    pub fn set_circular_circle_shown(
        &mut self,
        dimension: DimensionId,
        shown: bool,
    ) -> Result<(), EditError> {
        Ok(pdfcer_dimension::verbs::set_circular_circle_shown(
            self.session,
            dimension,
            shown,
        )?)
    }
}
