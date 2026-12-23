//! A ce dimension measures physical length: the `/UserUnit` (ISO 32000-1
//! §14.11.2, Table 30) of its page enters every value the session bakes or
//! reports (pdfcer-gui request G277).

use super::*;

impl<'a, H: DimensionHost> Dimensions<'a, H> {
    /// The value ce dimension `id` shows: its group's scale and format (with
    /// the ce dimension's own overrides) applied to its physical length, so
    /// it agrees with the label baked into the page on a `/UserUnit` page,
    /// where [`crate::DimensionModel::display`] reads box units.
    /// `None` for an unknown ce dimension or one whose group is missing.
    #[must_use]
    pub fn dimension_display(self, id: DimensionId) -> Option<MeasurementDisplay> {
        crate::verbs::dimension_display(self.session.core(), id)
    }

    /// [`Dimensions::new_dimension_preview`] for a ce dimension being placed on
    /// page `page_index`: the label and `/Measure` carry that page's
    /// `/UserUnit`, byte-identical to what `add_dimension(page_index, group,
    /// kind)` writes.
    ///
    /// # Errors
    ///
    /// `EditError::PageOutOfRange` for an unknown page;
    /// `EditError::DimensionGroupNotFound` for an unknown `group`.
    pub fn new_dimension_preview_on(
        self,
        page_index: usize,
        group: GroupId,
        kind: &DimensionKind,
    ) -> Result<DimensionPreview, H::Error> {
        Ok(crate::verbs::new_dimension_preview_on(
            self.session.core(),
            page_index,
            group,
            kind,
        )?)
    }
}
