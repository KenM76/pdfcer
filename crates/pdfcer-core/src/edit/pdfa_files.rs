//! The lossless attachment step of [`PdfaMut::convert_to_pdfa`](crate::edit::PdfaMut::convert_to_pdfa): file
//! specification keys PDF/A-2 and -3 require of an embedded file (spec RAG
//! `pdfa__req__embedded_oc_misc.md` rows EO-3, EO-5, EO-6, EO-7; ISO
//! 19005-2/-3 §6.8). Removing attachments (EO-1, EO-2, EO-4) is not done
//! here.

use super::{EditError, EditSession};
use crate::preflight::{PdfaConversionReport, PdfaLevel};
use pdfcer_preflight::verbs::Claims;
use pdfcer_preflight::verbs::pdfa_claim::Log;

/// Move every inline file specification into an object of its own;
/// see [`Claims::promote_inline_file_specs`].
pub(super) fn promote_inline_file_specs(
    session: &mut EditSession,
    report: &mut PdfaConversionReport,
) -> Result<(), EditError> {
    let mut log = Log {
        steps: &mut report.steps,
        disclosures: &mut report.disclosures,
    };
    Ok(Claims::new(session).promote_inline_file_specs(&mut log)?)
}

/// EO-3, EO-5, EO-6, EO-7; see [`Claims::settle_pdfa_files`].
pub(super) fn settle_pdfa_files(
    session: &mut EditSession,
    level: PdfaLevel,
    report: &mut PdfaConversionReport,
) -> Result<(), EditError> {
    let specs = crate::edit::pdfa_detach::file_specs(session);
    let mut log = Log {
        steps: &mut report.steps,
        disclosures: &mut report.disclosures,
    };
    Ok(Claims::new(session).settle_pdfa_files(level, specs, &mut log)?)
}
