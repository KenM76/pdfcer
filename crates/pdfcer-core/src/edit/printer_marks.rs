//! [`EditSession::add_printer_marks`]: grow each page past its trim box and
//! draw printer's marks in the new band.

#[cfg(doc)]
use super::CommandKind;
use super::{EditError, EditSession};
use pdfcer_pagemarks::printer_marks::{PrinterMarks, PrinterMarksOutcome};

impl EditSession {
    /// Deprecated: use `session.page_ops_mut().add_printer_marks(..)`.
    #[deprecated(
        since = "0.202.0",
        note = "use session.page_ops_mut().add_printer_marks(..); forwarder: gui"
    )]
    pub fn add_printer_marks(
        &mut self,
        marks: &PrinterMarks,
    ) -> Result<PrinterMarksOutcome, EditError> {
        self.page_ops_mut().add_printer_marks(marks)
    }
}
