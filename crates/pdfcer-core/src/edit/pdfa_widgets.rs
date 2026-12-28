//! The widget-appearance step of [`PdfaMut::convert_to_pdfa`](crate::edit::PdfaMut::convert_to_pdfa); the body is
//! `pdfcer_forms::verbs::pdfa_widgets`.

use super::{EditError, EditSession};

/// Give every indirect widget with no `/AP /N` an appearance, each kind
/// disclosed; see `pdfcer_forms::verbs::pdfa_widgets`.
pub(super) fn settle_pdfa_widgets(
    session: &mut EditSession,
    report: &mut crate::preflight::PdfaConversionReport,
) -> Result<(), EditError> {
    Ok(pdfcer_forms::verbs::pdfa_widgets::settle_pdfa_widgets(
        session,
        &mut report.steps,
        &mut report.disclosures,
    )?)
}
