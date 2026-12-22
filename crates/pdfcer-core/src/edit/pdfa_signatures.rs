//! The signature step of [`EditSession::convert_to_pdfa`], run by
//! [`pdfcer_preflight::verbs::pdfa_signatures`].

use super::EditSession;
use crate::preflight::PdfaConversionReport;
use pdfcer_preflight::verbs::pdfa_claim::Log;
use pdfcer_preflight::verbs::pdfa_steps::PdfaSteps;

impl EditSession {
    /// Remove every signature, each disclosed.
    pub(super) fn strip_pdfa_signatures(&mut self, report: &mut PdfaConversionReport) {
        let mut log = Log {
            steps: &mut report.steps,
            disclosures: &mut report.disclosures,
        };
        PdfaSteps::new(self).strip_pdfa_signatures(&mut log);
    }
}
