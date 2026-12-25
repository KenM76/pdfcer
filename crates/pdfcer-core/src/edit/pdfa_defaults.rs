//! PDF/A colour the output intent does not cover: `DeviceRGB` converted to
//! the intent through a supplied converter, and at PDF/A-2 and -3 default
//! colour spaces. With the latter, a device family the output intent
//! does not cover becomes device-independent through a `/Default*` entry
//! (ISO 19005-2 §6.2.4.3; spec RAG `pdfa__req__output_intent_colour.md`
//! PAI-CS-4 to CS-6). The lookup is per resource dictionary (ISO 32000-2
//! §8.6.5.6, RAG `DEF-4`), so every dictionary gets the entry: pages and
//! page-tree nodes, forms, tiling patterns and Type 3 fonts alike. A
//! dictionary whose content never paints the family is unaffected by it.

use super::{EditError, EditSession};
use crate::preflight::{PdfaConversion, PdfaConversionReport, PdfaLevel};
use pdfcer_model::editable::EditableSource;
use pdfcer_preflight::verbs::Claims;
use pdfcer_preflight::verbs::pdfa_claim::Log;

impl EditSession {
    /// Install the conversion's default profiles; see
    /// [`Claims::settle_pdfa_defaults`].
    pub(super) fn settle_pdfa_defaults(
        &mut self,
        level: PdfaLevel,
        conversion: &PdfaConversion,
        report: &mut PdfaConversionReport,
    ) -> Result<(), EditError> {
        let ids = self.object_ids();
        let mut log = Log {
            steps: &mut report.steps,
            disclosures: &mut report.disclosures,
        };
        Ok(Claims::new(self).settle_pdfa_defaults(
            level,
            &conversion.default_profiles,
            ids,
            &mut log,
        )?)
    }
}
