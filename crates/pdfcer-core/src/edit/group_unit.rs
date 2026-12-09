//! Dimension-group unit and number-format verbs (pdfcer-gui requests G146,
//! G278).

use super::{DimensionsMut, EditError};
use crate::dimension::{GroupId, NumberFormat, ScaleState, Unit};

impl DimensionsMut<'_> {
    /// Show `group`'s ce dimensions in `unit`, keeping the calibration: the
    /// scale is re-expressed by [`crate::dimension::ScaleState::in_unit`], so a
    /// member that read 1000 mm reads 3.28 ft after a switch to decimal feet.
    ///
    /// The number format becomes `unit`'s [`Unit::default_format`] with the
    /// group's decimal marker kept (a decimal-place count chosen for mm is
    /// wrong for km). **A fraction survives where a fraction can be shown:**
    /// a fractional group switched to inches or feet-inches keeps its
    /// denominator and reduce setting. Call
    /// [`crate::edit::DimensionsMut::set_group_scale`] to set a different format. Regenerates
    /// every wired member's `/AP` and returns how many; one undo entry.
    ///
    /// # Errors
    ///
    /// [`EditError::DimensionGroupNotFound`] for an unknown group, and
    /// [`crate::edit::DimensionsMut::set_group_scale`]'s encryption / certification refusals.
    pub fn set_group_unit(&mut self, group: GroupId, unit: Unit) -> Result<usize, EditError> {
        Ok(pdfcer_dimension::verbs::set_group_unit(
            self.session,
            group,
            unit,
        )?)
    }

    /// Create a new named dimension group showing `format` (its unit is the
    /// group's unit). The group starts scale-never-set and visible; its OCG
    /// is allocated lazily on the first ce dimension. One undo entry.
    ///
    /// # Errors
    ///
    /// Encryption / enforced-certification refusals, and
    /// [`EditError::SidecarWrittenByNewerBuild`].
    pub fn add_dimension_group_with_format(
        &mut self,
        name: &str,
        format: NumberFormat,
    ) -> Result<GroupId, EditError> {
        Ok(pdfcer_dimension::verbs::add_dimension_group_with_format(
            self.session,
            name,
            format,
        )?)
    }

    /// [`crate::edit::DimensionsMut::add_dimension_group_with_format`] with the group's scale set
    /// in the same command: one undo entry for "a new group at this scale".
    ///
    /// # Errors
    ///
    /// As [`crate::edit::DimensionsMut::add_dimension_group_with_format`].
    pub fn add_dimension_group_with_scale(
        &mut self,
        name: &str,
        scale: ScaleState,
        format: NumberFormat,
    ) -> Result<GroupId, EditError> {
        Ok(pdfcer_dimension::verbs::add_dimension_group_with_scale(
            self.session,
            name,
            scale,
            format,
        )?)
    }

    /// Create a new group named `name` set up like `template`: its scale,
    /// number format, drafting standard and style are copied. Its ce
    /// dimensions are not; the new group is empty and visible. One undo
    /// entry.
    ///
    /// # Errors
    ///
    /// [`EditError::DimensionGroupNotFound`] for an unknown `template`, then
    /// as [`crate::edit::DimensionsMut::add_dimension_group_with_format`].
    pub fn add_dimension_group_like(
        &mut self,
        name: &str,
        template: GroupId,
    ) -> Result<GroupId, EditError> {
        Ok(pdfcer_dimension::verbs::add_dimension_group_like(
            self.session,
            name,
            template,
        )?)
    }
}
