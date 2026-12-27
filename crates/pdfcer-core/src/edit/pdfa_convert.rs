//! Convert a document to a PDF/A level: fonts embedded, forbidden actions
//! removed, an output intent and file identifier added, the claim
//! written, and the result validated before the claim may stay.

use super::{EditError, EditSession};
use crate::preflight::{
    PdfaConversion, PdfaConversionReport, PdfaEngines, PdfaIntent, PdfaLevel, PdfaReport,
    validate_pdfa,
};
use pdfcer_model::document::Document;
use pdfcer_model::writer::SaveOptions;
use pdfcer_pdfa_convert::{PageAnnotation, PdfaHost};
use pdfcer_print_ready::InkHost as _;

/// PDF/A conversion verbs.
pub type PdfaMut<'a> = pdfcer_pdfa_convert::PdfaMut<'a, EditSession>;

impl EditSession {
    /// Deprecated: use `session.output_mut().pdfa()`.
    #[deprecated(
        since = "0.203.0",
        note = "use session.output_mut().pdfa(); forwarder: gui"
    )]
    pub const fn pdfa_mut(&mut self) -> PdfaMut<'_> {
        self.output_mut().pdfa()
    }

    /// Moved: [`PdfaMut::convert_to_pdfa`](crate::edit::PdfaMut).
    #[deprecated(
        since = "0.202.0",
        note = "use session.output_mut().pdfa().convert_to_pdfa(..); forwarder: gui"
    )]
    pub fn convert_to_pdfa(
        &mut self,
        level: PdfaLevel,
        conversion: &PdfaConversion,
    ) -> Result<PdfaConversionReport, EditError> {
        self.output_mut().pdfa().convert_to_pdfa(level, conversion)
    }

    /// Moved: [`PdfaMut::convert_to_pdfa_using`](crate::edit::PdfaMut).
    #[deprecated(
        since = "0.202.0",
        note = "use session.output_mut().pdfa().convert_to_pdfa_using(..); forwarder: gui"
    )]
    pub fn convert_to_pdfa_using(
        &mut self,
        level: PdfaLevel,
        conversion: &PdfaConversion,
        engines: PdfaEngines<'_>,
    ) -> Result<PdfaConversionReport, EditError> {
        self.output_mut()
            .pdfa()
            .convert_to_pdfa_using(level, conversion, engines)
    }
}

impl PdfaHost for EditSession {
    fn forbids_modify_contents(&self) -> bool {
        crate::encryption_gate::forbids(
            &self.core.base,
            &[pdfcer_model::crypto::PermissionBit::ModifyContents],
        )
    }
    fn check_edit_allowed(&self) -> Result<(), EditError> {
        self.check_ink_edit()
    }
    fn suppressed_object_count(&self) -> usize {
        self.core.base.suppressed_object_count()
    }
    fn signature_count(&self) -> usize {
        self.signing().signature_census().signatures
    }
    fn validate(&self, level: PdfaLevel) -> PdfaReport {
        validate_pdfa(&self.view(), level)
    }
    /// The validation of the file an incremental save writes now: the
    /// header, binary comment and trailing-byte rows (FS-1, FS-2, FS-6)
    /// need bytes, which an edited session does not have.
    fn validate_saved(&self, level: PdfaLevel) -> Option<PdfaReport> {
        let (bytes, _) = self.to_incremental_bytes(&SaveOptions::identity()).ok()?;
        let doc = Document::from_bytes(bytes).ok()?;
        Some(validate_pdfa(&doc.view(), level))
    }
    fn strip_pdfa_signatures(&mut self, report: &mut PdfaConversionReport) {
        crate::edit::pdfa_signatures::strip_pdfa_signatures(self, report);
    }
    fn embed_fonts(
        &mut self,
        request: &pdfcer_fontsub::font_embed_missing::EmbedRequest,
    ) -> Result<pdfcer_fontsub::font_embed_missing::EmbedPlan, EditError> {
        self.fonts_mut().embed_fonts(request)
    }
    fn flatten_every_page(
        &mut self,
        options: &pdfcer_preflight::transparency::FlattenOptions,
        flattener: &dyn pdfcer_preflight::transparency::TransparencyFlattener,
        steps: &mut Vec<String>,
        disclosures: &mut Vec<String>,
    ) -> Result<pdfcer_preflight::transparency::FlattenTransparencyReport, EditError> {
        crate::edit::flatten_transparency::flatten_every_page(
            self,
            options,
            flattener,
            steps,
            disclosures,
        )
    }
    fn strip_pdfa_actions(
        &mut self,
        level: PdfaLevel,
    ) -> Result<Vec<crate::preflight::RemovedAction>, EditError> {
        crate::edit::pdfa_actions::strip_pdfa_actions(self, level)
    }
    fn settle_pdfa_annotations(
        &mut self,
        level: PdfaLevel,
        report: &mut PdfaConversionReport,
    ) -> Result<(), EditError> {
        crate::edit::pdfa_annots::settle_pdfa_annotations(self, level, report)
    }
    fn promote_inline_file_specs(
        &mut self,
        report: &mut PdfaConversionReport,
    ) -> Result<(), EditError> {
        crate::edit::pdfa_files::promote_inline_file_specs(self, report)
    }
    fn remove_pdfa_files(
        &mut self,
        level: PdfaLevel,
        conversion: &PdfaConversion,
        report: &mut PdfaConversionReport,
    ) {
        crate::edit::pdfa_detach::remove_pdfa_files(self, level, conversion, report);
    }
    fn settle_pdfa_files(
        &mut self,
        level: PdfaLevel,
        report: &mut PdfaConversionReport,
    ) -> Result<(), EditError> {
        crate::edit::pdfa_files::settle_pdfa_files(self, level, report)
    }
    fn settle_pdfa_xfa(&mut self, report: &mut PdfaConversionReport) {
        crate::edit::pdfa_xfa::settle_pdfa_xfa(self, report);
    }
    fn settle_pdfa_intent(
        &mut self,
        level: PdfaLevel,
        conversion: &PdfaConversion,
        report: &mut PdfaConversionReport,
    ) -> Result<(), EditError> {
        crate::edit::claims::settle_pdfa_intent(self, level, conversion, report)
    }
    fn settle_pdfa_defaults(
        &mut self,
        level: PdfaLevel,
        conversion: &PdfaConversion,
        report: &mut PdfaConversionReport,
    ) -> Result<(), EditError> {
        crate::edit::pdfa_defaults::settle_pdfa_defaults(self, level, conversion, report)
    }
    fn pdfa_colour_state(&self) -> (PdfaIntent, Vec<crate::preflight::ColourFamily>) {
        let view = self.view();
        (
            crate::preflight::pdfa_intent_space(&view),
            pdfcer_preflight::verbs::pdfa_defaults::used_families(&view),
        )
    }
    fn convert_colours(
        &mut self,
        scope: &crate::prepress::ConvertScope,
        conversion: &crate::prepress::ColourConversion,
        converter: &dyn crate::prepress::ColourConverter,
    ) -> Result<crate::prepress::ConvertColoursReport, EditError> {
        self.output_mut()
            .convert_colours(scope, conversion, converter)
    }
    fn bake_missing_appearances(&mut self) -> Result<super::BakeAppearancesOutcome, EditError> {
        self.annotations_mut()
            .bake_missing_appearances(Default::default())
    }
    fn page_annotations(&self) -> Result<Vec<Vec<PageAnnotation>>, EditError> {
        Ok(self
            .pages()?
            .into_iter()
            .map(|page| {
                crate::edit::pdfa_annots::page_annots(self, page.id)
                    .iter()
                    .filter_map(|item| {
                        let d = crate::edit::pdfa_annots::deref(self, item)?.as_dict()?;
                        let subtype = crate::edit::pdfa_annots::name_of(self, d, b"Subtype")
                            .unwrap_or_default();
                        Some((item.as_reference(), subtype))
                    })
                    .collect()
            })
            .collect())
    }
    fn flatten_page_annotation(
        &mut self,
        page_index: usize,
        id: pdfcer_model::object::ObjId,
    ) -> Result<super::AnnotFlattenOutcome, EditError> {
        self.annotations_mut()
            .flatten_annotations(page_index, Some(&[id]))
    }
    fn delete_annotation(&mut self, id: pdfcer_model::object::ObjId) -> Result<(), EditError> {
        self.annotations_mut().delete_annotation(id).map(|_| ())
    }
    fn needs_appearance_regeneration(&self) -> bool {
        pdfcer_forms::forms::parse_acroform(&self.graph()).is_some_and(|f| {
            f.need_appearances
                || f.fields.iter().any(|field| {
                    matches!(
                        field.field_type,
                        Some(
                            pdfcer_forms::forms::FieldType::Text
                                | pdfcer_forms::forms::FieldType::Choice
                        )
                    ) && !field.widgets.is_empty()
                        && !field.has_appearance()
                })
        })
    }
    fn regenerate_appearances(&mut self) -> Result<super::RegenOutcome, EditError> {
        self.forms_mut().regenerate_appearances()
    }
    fn settle_pdfa_widgets(&mut self, report: &mut PdfaConversionReport) -> Result<(), EditError> {
        crate::edit::pdfa_widgets::settle_pdfa_widgets(self, report)
    }
    fn ensure_document_id(&mut self, report: &mut PdfaConversionReport) -> Result<(), EditError> {
        crate::edit::claims::ensure_document_id(self, report)
    }
    fn write_pdfa_claim(
        &mut self,
        level: PdfaLevel,
        conversion: &PdfaConversion,
        report: &mut PdfaConversionReport,
    ) -> Result<(), EditError> {
        crate::edit::claims::write_pdfa_claim(self, level, conversion, report)
    }
}
