//! The XFA step of [`PdfaMut::convert_to_pdfa`](crate::edit::PdfaMut::convert_to_pdfa), run by
//! [`pdfcer_preflight::verbs::pdfa_xfa`].

use super::EditSession;
use crate::preflight::PdfaConversionReport;
use pdfcer_preflight::verbs::pdfa_claim::Log;
use pdfcer_preflight::verbs::pdfa_steps::PdfaSteps;

/// Drop a static form's `/XFA` and any `/NeedsRendering`, or disclose a
/// dynamic form.
pub(super) fn settle_pdfa_xfa(session: &mut EditSession, report: &mut PdfaConversionReport) {
    let mut log = Log {
        steps: &mut report.steps,
        disclosures: &mut report.disclosures,
    };
    PdfaSteps::new(session).settle_pdfa_xfa(&mut log);
}
