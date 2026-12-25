//! The annotation step of [`EditSession::convert_to_pdfa`]: annotation
//! flags and the shape of the appearance dictionary (spec RAG
//! `pdfa__req__interactive.md` rows IA-1 to IA-10).
//!
//! A changed `/AP` is written as a direct dictionary on the annotation, so
//! an appearance dictionary shared with another annotation is never edited.

use super::{EditError, EditSession};
use crate::preflight::{PdfaConversionReport, PdfaLevel};
use pdfcer_model::object::{Dict, ObjId, Object};
use pdfcer_preflight::verbs::Claims;
use pdfcer_preflight::verbs::pdfa_claim::Log;

impl EditSession {
    /// Make every page annotation's `/F` and `/AP` conform to `level`, as
    /// one commit, and report it (rule 4: annotations made visible and
    /// appearance states removed are disclosed).
    pub(super) fn settle_pdfa_annotations(
        &mut self,
        level: PdfaLevel,
        report: &mut PdfaConversionReport,
    ) -> Result<(), EditError> {
        let pages: Vec<ObjId> = self.pages()?.iter().map(|p| p.id).collect();
        let mut log = Log {
            steps: &mut report.steps,
            disclosures: &mut report.disclosures,
        };
        Ok(Claims::new(self).settle_pdfa_annotations(level, &pages, &mut log)?)
    }

    /// The page's `/Annots` entries, through one reference.
    pub(super) fn page_annots(&self, page: ObjId) -> Vec<Object> {
        let annots = self
            .value(page)
            .and_then(Object::as_dict)
            .and_then(|d| d.get(b"Annots"));
        match annots.and_then(|o| self.deref(o)) {
            Some(Object::Array(items)) => items.clone(),
            _ => Vec::new(),
        }
    }

    /// The name at `key`, following one reference.
    pub(super) fn name_of(&self, d: &Dict, key: &[u8]) -> Option<Vec<u8>> {
        pdfcer_preflight::verbs::pdfa_annots::name_of(&self.core, d, key)
    }

    /// `value`, following one reference.
    pub(super) fn deref<'v>(&'v self, value: &'v Object) -> Option<&'v Object> {
        self.core.deref(Some(value))
    }
}
