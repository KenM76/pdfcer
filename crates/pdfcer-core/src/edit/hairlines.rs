//! Widening hairlines: every stroke below a minimum printed width is raised,
//! in its own user space, to exactly the minimum (ISO 32000-2 §8.4.3.2).

use super::{EditError, EditSession};
#[cfg(doc)]
use crate::preflight::HAIRLINES_NOT_COVERED;
#[cfg(doc)]
use crate::vector::VectorEditError;
use pdfcer_preflight::verbs::hairline_fix::HairlineFixHost;
pub use pdfcer_preflight::verbs::hairline_fix::HairlineFixReport;

impl EditSession {
    /// Widen every stroke on `pages` (0-based; duplicates ignored) that prints
    /// thinner than `min_width_pt` points along its thinnest axis, or has line
    /// width 0, so it prints exactly `min_width_pt` wide. Each stroke is set
    /// in its own user space (`q <w> w … Q` around its bytes, the form's own
    /// stream for a form leaf), so nothing else on the page moves.
    ///
    /// A shared form is edited in place, so the widening reaches every place
    /// it is drawn; [`HairlineFixReport::forms`] says how far. Any pdf
    /// dimensions among the strokes now print at the new lineweight, which the
    /// report discloses. Strokes in Type 3 glyphs, tiling patterns,
    /// annotation appearances and stroked text are not changed
    /// ([`HAIRLINES_NOT_COVERED`]).
    ///
    /// The whole run is one undo step.
    ///
    /// # Errors
    ///
    /// [`VectorEditError::InvalidStrokeStyle`] for a minimum that is not
    /// finite and positive; [`EditError::PageOutOfRange`]; the encryption and
    /// certification refusals every content edit has. A page whose content
    /// cannot be read is reported in [`HairlineFixReport::skipped`] instead.
    ///
    /// # Examples
    ///
    /// ```
    /// use pdfcer_model::document::Document;
    /// use pdfcer_core::edit::EditSession;
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let doc = Document::from_bytes(
    ///     include_bytes!("../../../../fixtures/synthetic/hello.pdf").to_vec(),
    /// )?;
    /// let mut session = EditSession::new(doc);
    /// let report = session.fix_hairlines(&[0], 0.25)?;
    /// assert!(!report.disclosures.is_empty());
    /// # Ok(())
    /// # }
    /// ```
    pub fn fix_hairlines(
        &mut self,
        pages: &[usize],
        min_width_pt: f64,
    ) -> Result<HairlineFixReport, EditError> {
        pdfcer_preflight::verbs::hairline_fix::fix_hairlines(self, pages, min_width_pt)
    }
}

impl HairlineFixHost for EditSession {
    type Error = EditError;
}

#[cfg(test)]
#[path = "hairlines_tests.rs"]
mod tests;
