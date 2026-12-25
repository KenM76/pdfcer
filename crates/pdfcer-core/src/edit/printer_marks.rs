//! [`EditSession::add_printer_marks`]: grow each page past its trim box and
//! draw printer's marks in the new band.

#[cfg(doc)]
use super::CommandKind;
use super::{EditError, EditSession};
use pdfcer_pagemarks::printer_marks::{PrinterMarks, PrinterMarksOutcome};

impl EditSession {
    /// **Add printer's marks** to the selected pages: each page's media and
    /// crop box grow past its trim box by the marks band, its content is
    /// clipped to its bleed box, and the marks are drawn in the band
    /// (ISO 32000-1 §14.11.2).
    ///
    /// The `/TrimBox`, `/BleedBox` and `/ArtBox` are written as they
    /// resolved, so the finished page still trims where it did. A page with
    /// no `/TrimBox` takes its crop box as the trim, reported in
    /// [`PrinterMarksOutcome::trim_assumed`]. The page's own content streams
    /// are byte-identical; a clip stream goes before them and the marks
    /// stream after. One [`CommandKind::AddPrinterMarks`] undo entry.
    ///
    /// # Errors
    ///
    /// Checked before anything is written: the [`Self::stamp_bates`] session
    /// refusals; [`EditError::PrinterMarks`] for no marks, a bad size, an
    /// unencodable label or an empty selection; [`EditError::PageOutOfRange`].
    pub fn add_printer_marks(
        &mut self,
        marks: &PrinterMarks,
    ) -> Result<PrinterMarksOutcome, EditError> {
        Ok(pdfcer_pageops::verbs::add_printer_marks(self, marks)?)
    }
}
