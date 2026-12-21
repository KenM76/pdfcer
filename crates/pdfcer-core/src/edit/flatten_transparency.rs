//! [`EditSession::flatten_transparency`]: the delegator onto
//! `pdfcer_print_ready::flatten_transparency`, and the whole-document form
//! conversions use.

use super::{EditError, EditSession};
use crate::transparency::{FlattenOptions, FlattenTransparencyReport, TransparencyFlattener};
use pdfcer_print_ready::{FlattenFault, FlattenHost};

impl From<FlattenFault> for EditError {
    fn from(f: FlattenFault) -> Self {
        match f {
            FlattenFault::PpiOutOfRange { ppi, min, max } => {
                Self::FlattenPpiOutOfRange { ppi, min, max }
            }
            FlattenFault::PageOutOfRange { index, count } => Self::PageOutOfRange { index, count },
            FlattenFault::Failed { page, reason } => {
                Self::TransparencyFlattenFailed { page, reason }
            }
            FlattenFault::NotADictionary { id, key } => Self::NotADictionary { id, key },
            FlattenFault::ObjectNumbersExhausted => Self::ObjectNumbersExhausted,
            FlattenFault::PageTree(e) => Self::PageTree(e),
        }
    }
}

impl FlattenHost for EditSession {
    type Error = EditError;

    fn flatten_guards(&self) -> Result<(), EditError> {
        Self::flatten_guards(self)
    }
}

impl EditSession {
    /// Flatten transparency on `pages` (0-based) as one undo entry,
    /// `CommandKind::FlattenTransparency`.
    ///
    /// A page whose content uses no transparency
    /// ([`crate::transparency::has_transparency`]) is left untouched and
    /// reported with `mode: None`. Annotations that use transparency are
    /// left as they are and listed in
    /// [`crate::transparency::PageFlattenReport::annotations_left`]; flatten them first with
    /// [`Self::flatten_annotations`] to include them. Everything the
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
    ///   guards as [`Self::flatten_annotations`].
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
            self, pages, options, flattener,
        )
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
        let flat = self.flatten_transparency(&pages, options, flattener)?;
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

#[cfg(test)]
#[path = "flatten_transparency_tests.rs"]
mod tests;
