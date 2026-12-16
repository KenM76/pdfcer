//! The action strip of [`EditSession::convert_to_pdfa`], run by
//! [`pdfcer_preflight::verbs::pdfa_actions`].

use super::{EditError, EditSession};
use crate::preflight::{PdfaLevel, RemovedAction};

impl EditSession {
    /// Remove every action PDF/A `level` forbids from every live object,
    /// as one commit; what was removed, in object order.
    pub(super) fn strip_pdfa_actions(
        &mut self,
        level: PdfaLevel,
    ) -> Result<Vec<RemovedAction>, EditError> {
        Ok(pdfcer_preflight::verbs::pdfa_actions::strip_pdfa_actions(
            self, level,
        ))
    }
}
