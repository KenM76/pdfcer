//! Text lines stamped along a page edge: Bates labels and headers/footers
//! share one writer, [`EditSession::write_page_labels`].

use super::{EditError, EditSession};
use pdfcer_pagemarks::running_text::{RunningText, RunningTextOutcome};

impl EditSession {
    /// The refusals every page-stamping verb shares: encryption forbidding
    /// content changes, a certification forbidding page changes, hidden
    /// objects a new object number could expose.
    pub(super) fn check_page_stamp(&self) -> Result<(), EditError> {
        Ok(pdfcer_pageops::verbs::check_page_stamp(&self.core)?)
    }

    /// Deprecated: use `session.page_ops_mut().stamp_running_text(..)`.
    #[deprecated(
        since = "0.202.0",
        note = "use session.page_ops_mut().stamp_running_text(..); forwarder: gui"
    )]
    pub fn stamp_running_text(
        &mut self,
        stamp: &RunningText,
    ) -> Result<RunningTextOutcome, EditError> {
        self.page_ops_mut().stamp_running_text(stamp)
    }
}
