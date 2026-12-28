//! What a printed copy carries beyond the document itself: header and footer
//! lines and printer's marks, and what applying them reported.

use crate::printer_marks::{PrinterMarks, PrinterMarksOutcome};
use crate::running_text::{RunningText, RunningTextOutcome};

/// What a printed copy carries beyond the document itself.
#[derive(Debug, Clone, Default, PartialEq)]
#[non_exhaustive]
pub struct PrintDecoration {
    /// Header and footer lines, stamped in order.
    pub running_text: Vec<RunningText>,
    /// Printer's marks, added after the running text.
    pub marks: Option<PrinterMarks>,
}

impl PrintDecoration {
    /// `true` when there is nothing to add.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.running_text.is_empty() && self.marks.is_none()
    }
}

/// What `OutputMut::decorate_for_print` added.
#[derive(Debug, Clone, Default, PartialEq)]
#[non_exhaustive]
pub struct PrintDecorationReport {
    /// One outcome per [`PrintDecoration::running_text`] entry, same order.
    pub running_text: Vec<RunningTextOutcome>,
    /// The printer's marks outcome, when marks were asked for.
    pub marks: Option<PrinterMarksOutcome>,
}
