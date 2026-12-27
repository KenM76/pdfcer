//! [`EditSession::flatten_transparency`]: the delegator onto
//! `pdfcer_print_ready::flatten_transparency`, and the whole-document form
//! conversions use.

use super::{EditError, EditSession};
use pdfcer_preflight::transparency::{
    FlattenOptions, FlattenTransparencyReport, TransparencyFlattener,
};
use pdfcer_print_ready::FlattenHost;

impl FlattenHost for EditSession {
    type Error = EditError;

    fn flatten_guards(&self) -> Result<(), EditError> {
        Self::flatten_guards(self)
    }
}

impl EditSession {
    /// Deprecated: use `session.output_mut().flatten_transparency(..)`.
    #[deprecated(
        since = "0.203.0",
        note = "use session.output_mut().flatten_transparency(..); forwarder: gui"
    )]
    pub fn flatten_transparency(
        &mut self,
        pages: &[usize],
        options: &FlattenOptions,
        flattener: &dyn TransparencyFlattener,
    ) -> Result<FlattenTransparencyReport, EditError> {
        self.output_mut()
            .flatten_transparency(pages, options, flattener)
    }

    /// Flatten every page for a conversion: one step line, and a disclosure
    /// per annotation left unflattened plus the flatten's own.
    pub(super) fn flatten_every_page(
        &mut self,
        options: &FlattenOptions,
        flattener: &dyn TransparencyFlattener,
        steps: &mut Vec<String>,
        disclosures: &mut Vec<String>,
    ) -> Result<FlattenTransparencyReport, EditError> {
        let pages: Vec<usize> = (0..self.pages()?.len()).collect();
        let flat = self
            .output_mut()
            .flatten_transparency(&pages, options, flattener)?;
        let flattened = flat.pages.iter().filter(|p| p.mode.is_some()).count();
        steps.push(format!(
            "Flattened transparency on {flattened} of {} page(s).",
            pages.len()
        ));
        for p in &flat.pages {
            for annot in &p.annotations_left {
                disclosures.push(format!(
                    "Page {}: annotation {annot} R uses transparency and was not flattened.",
                    p.page + 1
                ));
            }
        }
        disclosures.extend(flat.disclosures.iter().cloned());
        Ok(flat)
    }
}

impl super::OutputMut<'_> {
    /// Flatten transparency on `pages` (0-based) as one undo entry,
    /// `CommandKind::FlattenTransparency`.
    ///
    /// A page whose content uses no transparency
    /// ([`pdfcer_preflight::transparency::has_transparency`]) is left untouched and
    /// reported with `mode: None`. Annotations that use transparency are
    /// left as they are and listed in
    /// [`pdfcer_preflight::transparency::PageFlattenReport::annotations_left`]; flatten them first with
    /// [`annotations_mut().flatten_annotations`](crate::edit::EditSession::annotations_mut) to include them. Everything the
    /// flattener inferred (rasterised areas, outlined text, spot inks
    /// redrawn in process colour) is in the report and its
    /// [`FlattenTransparencyReport::disclosures`] (rule 4).
    ///
    /// Every page is read and flattened before the first write, so a
    /// failure writes nothing.
    ///
    /// # Errors
    ///
    /// - [`EditError::DocumentEncrypted`], a certification refusal or
    ///   [`EditError::ObjectCreationWouldExposeHiddenObjects`]: the same
    ///   guards as [`annotations_mut().flatten_annotations`](crate::edit::EditSession::annotations_mut).
    /// - [`EditError::FlattenPpiOutOfRange`]: `raster_ppi` is outside
    ///   [`FlattenOptions::MIN_PPI`]`..=`[`FlattenOptions::MAX_PPI`].
    /// - [`EditError::PageOutOfRange`]: an index past the last page.
    /// - [`EditError::TransparencyFlattenFailed`]: the flattener failed,
    ///   or named a raster patch the page already uses.
    pub fn flatten_transparency(
        &mut self,
        pages: &[usize],
        options: &FlattenOptions,
        flattener: &dyn TransparencyFlattener,
    ) -> Result<FlattenTransparencyReport, EditError> {
        pdfcer_print_ready::flatten_transparency::flatten_transparency(
            self.session,
            pages,
            options,
            flattener,
        )
    }
}

#[cfg(test)]
#[path = "flatten_transparency_tests.rs"]
mod tests;
