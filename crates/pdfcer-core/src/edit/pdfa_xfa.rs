//! The XFA step of [`EditSession::convert_to_pdfa`], run by
//! [`pdfcer_preflight::verbs::pdfa_xfa`].

use super::EditSession;
use crate::preflight::PdfaConversionReport;
use pdfcer_preflight::verbs::pdfa_claim::Log;
use pdfcer_preflight::verbs::pdfa_steps::PdfaSteps;

impl EditSession {
    /// Drop a static form's `/XFA` and any `/NeedsRendering`, or disclose a
    /// dynamic form.
    pub(super) fn settle_pdfa_xfa(&mut self, report: &mut PdfaConversionReport) {
        let mut log = Log {
            steps: &mut report.steps,
            disclosures: &mut report.disclosures,
        };
        PdfaSteps::new(self).settle_pdfa_xfa(&mut log);
    }
}
