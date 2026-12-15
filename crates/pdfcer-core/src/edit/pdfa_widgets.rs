//! The widget-appearance step of [`EditSession::convert_to_pdfa`]; the body is
//! `pdfcer_forms::verbs::pdfa_widgets`.

use super::{EditError, EditSession};

impl EditSession {
    /// Give every indirect widget with no `/AP /N` an appearance, each kind
    /// disclosed; see `pdfcer_forms::verbs::pdfa_widgets`.
    pub(super) fn settle_pdfa_widgets(
        &mut self,
        report: &mut crate::preflight::PdfaConversionReport,
    ) -> Result<(), EditError> {
        Ok(pdfcer_forms::verbs::pdfa_widgets::settle_pdfa_widgets(
            self,
            &mut report.steps,
            &mut report.disclosures,
        )?)
    }
}
