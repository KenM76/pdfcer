//! The lossy attachment step of [`EditSession::convert_to_pdfa`], run by
//! [`pdfcer_preflight::verbs::pdfa_detach`].

use super::EditSession;
use crate::preflight::{PdfaConversion, PdfaConversionReport, PdfaLevel};
use pdfcer_model::object::{Dict, ObjId};
use pdfcer_preflight::verbs::Claims;
use pdfcer_preflight::verbs::pdfa_claim::Log;

impl EditSession {
    /// Remove, or disclose, the embedded files `level` forbids; removed only
    /// with [`PdfaConversion::remove_attachments`].
    pub(super) fn remove_pdfa_files(
        &mut self,
        level: PdfaLevel,
        conversion: &PdfaConversion,
        report: &mut PdfaConversionReport,
    ) {
        let mut log = Log {
            steps: &mut report.steps,
            disclosures: &mut report.disclosures,
        };
        Claims::new(self).remove_pdfa_files(level, conversion.remove_attachments, &mut log);
    }

    /// Every top-level file specification holding `/EF`.
    pub(super) fn file_specs(&self) -> Vec<(ObjId, Dict)> {
        pdfcer_preflight::verbs::pdfa_detach::file_specs(&self.core)
    }
}
