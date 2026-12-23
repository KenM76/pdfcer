//! Showing and hiding a radius/diameter ce dimension's circle (pdfcer-gui
//! request G329).

use super::*;

impl<H: DimensionHost> DimensionsMut<'_, H> {
    /// **Show or hide the circle of a radius/diameter ce dimension**, as one
    /// undoable command that regenerates its `/AP` and the sidecar.
    ///
    /// The leader, label and any centre mark stay; the fit, the value and
    /// the placement are untouched. A hidden circle saves and reopens hidden
    /// (sidecar `/ShowCircle false`); snap targets on it carry
    /// `drawn: false` ([`crate::vector::CeDimensionTarget`]). The circle's
    /// own stroke is a style property: [`crate::PartStroke`] in
    /// `circle` on [`crate::StyleOverrides`] /
    /// [`crate::GroupStyle`].
    ///
    /// Setting it to its current value still commits, as
    /// [`DimensionsMut::set_dimension_display`] does: compare before calling to
    /// suppress a no-op press.
    ///
    /// # Errors
    ///
    /// `EditError::DimensionNotFound` for an unknown id;
    /// `EditError::NotACircularDimension` for any kind but
    /// `DimensionKind::Circular`; plus the encryption,
    /// enforced-certification and newer-sidecar guards.
    pub fn set_circular_circle_shown(
        &mut self,
        dimension: DimensionId,
        shown: bool,
    ) -> Result<(), H::Error> {
        Ok(crate::verbs::set_circular_circle_shown(
            self.session,
            dimension,
            shown,
        )?)
    }
}
