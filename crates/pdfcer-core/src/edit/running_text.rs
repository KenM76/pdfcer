//! Text lines stamped along a page edge: Bates labels and headers/footers
//! share one writer, [`EditSession::write_page_labels`].

use super::{EditError, EditSession};
use crate::running_text::{RunningText, RunningTextOutcome};

impl EditSession {
    /// The refusals every page-stamping verb shares: encryption forbidding
    /// content changes, a certification forbidding page changes, hidden
    /// objects a new object number could expose.
    pub(super) fn check_page_stamp(&self) -> Result<(), EditError> {
        Ok(pdfcer_pageops::verbs::check_page_stamp(&self.core)?)
    }

    /// **Stamp a header or footer line** on the selected pages, as page
    /// content marked `/Artifact << /Type /Pagination /Subtype /Header >>`
    /// (or `/Footer`; ISO 32000-1 §14.8.2.2 Table 330).
    ///
    /// `{page}` and `{pages}` in the text are filled per page (1-based page
    /// number, page count). Drawn as [`Self::stamp_bates`] draws a label:
    /// Helvetica, black, upright on the displayed page, the page's own
    /// content streams byte-identical. One [`super::CommandKind::StampRunningText`]
    /// undo entry.
    ///
    /// # Errors
    ///
    /// Checked before anything is written: the [`Self::stamp_bates`] session
    /// refusals; [`EditError::RunningText`] for empty or unencodable text,
    /// bad geometry, an empty selection, or a filled line wider than the
    /// room its position has on a page (as for [`Self::stamp_bates`]);
    /// [`EditError::PageOutOfRange`].
    pub fn stamp_running_text(
        &mut self,
        stamp: &RunningText,
    ) -> Result<RunningTextOutcome, EditError> {
        Ok(pdfcer_pageops::verbs::stamp_running_text(self, stamp)?)
    }
}

/// `selection` (`None` = every page) sorted and deduplicated, refusing an
/// index at or past `count`. May be empty.
pub(super) fn selected_pages(
    selection: Option<&[usize]>,
    count: usize,
) -> Result<Vec<usize>, EditError> {
    Ok(pdfcer_pageops::verbs::selected_pages(selection, count)?)
}
