//! Adding, changing and removing the centre mark of a placed ce dimension
//! (pdfcer-gui request G330).

use super::{CentreMarkHost, CentreMarkOutcome, Dimensions, DimensionsMut, EditError};
use crate::dimension::{CentreMarkSpec, DimensionId};

impl<'a> Dimensions<'a> {
    /// The centre-mark host behind `dimension`, or `None` when the id is
    /// unknown or its kind carries no centre mark. A preflight: it reads
    /// the model and changes nothing, so a properties panel can decide
    /// whether to draw its centre-mark section without calling
    /// [`DimensionsMut::set_centre_mark`] to find out.
    #[must_use]
    pub fn centre_mark_host(self, dimension: DimensionId) -> Option<CentreMarkHost> {
        pdfcer_dimension::verbs::centre_mark_host(&self.session.core, dimension)
    }
}

impl DimensionsMut<'_> {
    /// **Set, replace or clear the centre mark of a placed ce dimension**, as
    /// one undoable command that regenerates its `/AP` (and the `/InkList` of
    /// a standalone mark) and the sidecar.
    ///
    /// | target | `Some(spec)` | `None` |
    /// |---|---|---|
    /// | [`DimensionKind::Circular`] | sets `centre_mark` | clears it |
    /// | [`DimensionKind::CentreMark`] | replaces `mark` | [`EditError::CentreMarkRequired`] |
    /// | any other kind | [`EditError::NotACentreMarkHost`] | same |
    ///
    /// The id, group, fit, style and placement are kept. The mark's size is
    /// a style property ([`crate::dimension::StyleOverrides`]'s
    /// `centre_mark_size`), not part of the spec. Undo restores the previous
    /// spec, and with it the previous label position, which is derived from
    /// the spec rather than stored.
    ///
    /// The ce dimensions anchored to this one are re-solved in the same
    /// command and listed by [`Dimensions::last_anchor_resolutions`]. The spec
    /// changes no anchorable point (a mark's centre is its circle's), so
    /// they stay attached and on the same point; clearing a radius/diameter
    /// mark keeps a `mark-centre` anchor on it valid, because the role
    /// names the circle's centre, not the drawn cross.
    ///
    /// Setting the current value still commits, as
    /// [`crate::edit::DimensionsMut::set_dimension_display`] does, so a control press always makes
    /// one undo entry: compare against [`Dimensions::centre_mark_host`] first to
    /// suppress a no-op.
    ///
    /// # Errors
    ///
    /// All refusals happen before anything is written:
    /// [`EditError::DimensionNotFound`] for an unknown id;
    /// [`EditError::NotACentreMarkHost`] and
    /// [`EditError::CentreMarkRequired`] as tabled;
    /// [`EditError::CentreGeometryDegenerate`] for a spec whose angle is not
    /// finite, or a circle with no positive finite radius; plus the
    /// encryption, enforced-certification and newer-sidecar guards.
    pub fn set_centre_mark(
        &mut self,
        dimension: DimensionId,
        mark: Option<CentreMarkSpec>,
    ) -> Result<CentreMarkOutcome, EditError> {
        let done = pdfcer_dimension::verbs::set_centre_mark(self.session, dimension, mark)?;
        Ok(self.reported(done))
    }
}
