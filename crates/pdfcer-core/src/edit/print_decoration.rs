//! [`EditSession::decorate_for_print`]: the headers, footers and printer's
//! marks that go on a printed copy only.

use super::{EditError, EditSession};
use pdfcer_pagemarks::printer_marks::{PrinterMarks, PrinterMarksOutcome};
use pdfcer_pagemarks::running_text::{RunningText, RunningTextOutcome};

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

/// What [`EditSession::decorate_for_print`] added.
#[derive(Debug, Clone, Default, PartialEq)]
#[non_exhaustive]
pub struct PrintDecorationReport {
    /// One outcome per [`PrintDecoration::running_text`] entry, same order.
    pub running_text: Vec<RunningTextOutcome>,
    /// The printer's marks outcome, when marks were asked for.
    pub marks: Option<PrinterMarksOutcome>,
}

impl EditSession {
    /// Deprecated: use `session.output_mut().decorate_for_print(..)`.
    #[deprecated(
        since = "0.203.0",
        note = "use session.output_mut().decorate_for_print(..); forwarder: gui"
    )]
    pub fn decorate_for_print(
        &mut self,
        decoration: &PrintDecoration,
    ) -> Result<PrintDecorationReport, EditError> {
        self.output_mut().decorate_for_print(decoration)
    }
}

impl EditSession {
    /// Deprecated: use `session.output().fork_for_print()`.
    #[must_use]
    #[deprecated(
        since = "0.203.0",
        note = "use session.output().fork_for_print(); forwarder: gui"
    )]
    pub fn fork_for_print(&self) -> EditSession {
        self.output().fork_for_print()
    }

    /// Deprecated: use `session.output().decorated_for_print(..)`.
    #[deprecated(
        since = "0.203.0",
        note = "use session.output().decorated_for_print(..); forwarder: gui"
    )]
    pub fn decorated_for_print(
        &self,
        decoration: &PrintDecoration,
    ) -> Result<(EditSession, PrintDecorationReport), EditError> {
        self.output().decorated_for_print(decoration)
    }
}

impl super::OutputMut<'_> {
    /// **Decorate for print**: stamp `decoration`'s headers and footers
    /// (`page_ops_mut().stamp_running_text`) and then its printer's marks
    /// (`page_ops_mut().add_printer_marks`).
    ///
    /// Meant for a session that is printed and then dropped, never saved:
    /// the decorations are a printed-copy-only change. All or nothing: if
    /// one step is refused, the steps already applied are undone before the
    /// error returns. One undo entry per step on success.
    ///
    /// # Errors
    ///
    /// The first refusal of `page_ops_mut().stamp_running_text` or
    /// `page_ops_mut().add_printer_marks`.
    pub fn decorate_for_print(
        &mut self,
        decoration: &PrintDecoration,
    ) -> Result<PrintDecorationReport, EditError> {
        let mut report = PrintDecorationReport::default();
        let mut applied = 0;
        let result = (|| {
            for stamp in &decoration.running_text {
                report
                    .running_text
                    .push(self.session.page_ops_mut().stamp_running_text(stamp)?);
                applied += 1;
            }
            if let Some(marks) = &decoration.marks {
                report.marks = Some(self.session.page_ops_mut().add_printer_marks(marks)?);
            }
            Ok(())
        })();
        match result {
            Ok(()) => Ok(report),
            Err(err) => {
                for _ in 0..applied {
                    self.session.history_mut().undo();
                }
                Err(err)
            }
        }
    }
}

impl super::Output<'_> {
    /// **Fork for print**: [`Revision::snapshot`](super::Revision::snapshot), for a printed copy that is
    /// decorated and dropped.
    ///
    /// Today it is exactly a snapshot; print-specific preparation, if any is
    /// ever needed, goes here and not into [`Revision::snapshot`](super::Revision::snapshot), whose contract
    /// other readers rely on.
    #[must_use]
    pub fn fork_for_print(&self) -> EditSession {
        self.session.revision().snapshot()
    }
}

impl super::Output<'_> {
    /// [`Self::fork_for_print`] then [`OutputMut::decorate_for_print`](super::OutputMut::decorate_for_print) on the
    /// fork: the decorated printed copy, leaving `self` untouched.
    ///
    /// # Errors
    ///
    /// As [`OutputMut::decorate_for_print`](super::OutputMut::decorate_for_print); the fork is dropped.
    pub fn decorated_for_print(
        &self,
        decoration: &PrintDecoration,
    ) -> Result<(EditSession, PrintDecorationReport), EditError> {
        let mut fork = self.fork_for_print();
        let report = fork.output_mut().decorate_for_print(decoration)?;
        Ok((fork, report))
    }
}
