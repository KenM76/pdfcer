//! The signature step of [`PdfaMut::convert_to_pdfa`](crate::edit::PdfaMut::convert_to_pdfa), run by
//! [`pdfcer_preflight::verbs::pdfa_signatures`].

use super::EditSession;
use crate::preflight::PdfaConversionReport;
use pdfcer_preflight::verbs::pdfa_claim::Log;
use pdfcer_preflight::verbs::pdfa_steps::PdfaSteps;

/// Remove every signature, each disclosed.
pub(super) fn strip_pdfa_signatures(session: &mut EditSession, report: &mut PdfaConversionReport) {
    let mut log = Log {
        steps: &mut report.steps,
        disclosures: &mut report.disclosures,
    };
    PdfaSteps::new(session).strip_pdfa_signatures(&mut log);
}
