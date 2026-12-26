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

impl EditSession {
    /// Convert the document to PDF/A `level` (conformance B), and write the
    /// claim only when the result passes [`validate_pdfa`]. One undo entry.
    ///
    /// The steps, each reported in [`PdfaConversionReport::steps`]:
    ///
    /// 1. [`PdfaConversion::embed`], when set ([`Self::embed_fonts`]); a
    ///    plan that embeds nothing is disclosed, not an error.
    /// 2. Every action PDF/A forbids is removed (ISO 19005-1 §6.6, -2/-3
    ///    §6.5; spec RAG `pdfa__req__interactive.md` IA-20 to IA-28):
    ///    widget `/A`, `/AA` on the catalog, pages, widgets and fields,
    ///    document JavaScript, and any action of a forbidden type or named
    ///    action. Each is listed in [`PdfaConversionReport::removed_actions`].
    /// 3. A `/GTS_PDFA1` output intent (OI-1 to OI-5): an existing one is
    ///    kept; otherwise one sharing another intent's profile; otherwise
    ///    [`PdfaConversion::output_profile`], when it is an RGB monitor or
    ///    printer profile of an ICC version the level allows.
    /// 4. When the AcroForm sets `/NeedAppearances` (IA-11), every text and
    ///    choice field appearance is generated from its value and the flag
    ///    removed ([`Self::regenerate_appearances`]); without the flag, only
    ///    fields with no appearance. Any widget still without one (IA-12,
    ///    IA-7) then gets pdfcer's check box or push button artwork, or an
    ///    empty appearance (signature boxes, empty fields); all disclosed as
    ///    inferred. A radio button with no on-state name is left, disclosed.
    /// 5. A trailer `/ID` when there is none (FS-3).
    /// 6. The claim: Info dates as asked, and an unfiltered XMP packet
    ///    (created when absent) with `pdfaid:part`, `pdfaid:conformance`
    ///    `B`, and every Info text entry mirrored (MD-15 to MD-27).
    ///
    /// Then the bytes an incremental save would write are validated. On
    /// [`crate::preflight::PdfaVerdict::Fails`] (or anything but `Conforms` with [`PdfaConversion::require_conforms`])
    /// the claim is taken back and, unless [`PdfaConversion::keep_partial`],
    /// every step too. A claim is never left on a file that fails.
    ///
    /// Between steps 2 and 3, annotations are settled (missing markup
    /// appearances generated, forbidden subtypes flattened or deleted,
    /// flags and 1b opacity fixed; IA-1 to IA-10) and, at 2b/3b, the
    /// attachment keys supplied (EO-3, EO-5 to EO-7); each is disclosed.
    /// After step 3, [`Self::convert_to_pdfa_using`] converts uncovered
    /// `DeviceRGB` to the intent, and [`PdfaConversion::default_profiles`]
    /// cover the rest at 2b/3b. At 1b, it also flattens every
    /// page's transparency first (ISO 19005-1 §6.4; TG-1 to TG-6).
    /// With [`PdfaConversion::remove_signatures`], every signature is
    /// removed before step 1 (IA-X2), each disclosed.
    /// A static XFA form's `/XFA` and any `/NeedsRendering` are removed
    /// (IA-13, IA-14), leaving its AcroForm fields; disclosed.
    ///
    /// Not converted, so still reported by the validation: annotations
    /// held as direct objects or whose appearance cannot be derived, a
    /// radio button with no appearance and no on-state name,
    /// transparency at 1b (unless flattened), device colour beyond what the intent covers
    /// (unless converted or given a default space),
    /// attachments PDF/A forbids (EO-1, EO-2, EO-4) unless
    /// [`PdfaConversion::remove_attachments`], a dynamic XFA form (write
    /// its pages with `forms_mut().materialize_xfa` first). A full-rewrite save that
    /// sets the producer breaks the `pdf:Producer` mirror; save
    /// incrementally or preserve the producer.
    ///
    /// # Errors
    ///
    /// Nothing is changed on any error.
    /// [`EditError::SignedInputRefused`] for a signed document without
    /// [`PdfaConversion::allow_signed`] or
    /// [`PdfaConversion::remove_signatures`]; [`EditError::DocumentEncrypted`]
    /// and the certification gate (lifted by `remove_signatures`);
    /// [`EditError::ObjectCreationWouldExposeHiddenObjects`]; any error of
    /// [`Self::embed_fonts`] except [`EditError::NoFontsToEmbed`].
    ///
    /// # Examples
    ///
    /// ```no_run
    /// # fn demo(
    /// #     session: &mut pdfcer_core::edit::EditSession,
    /// #     srgb: Vec<u8>,
    /// # ) -> Result<(), pdfcer_core::edit::EditError> {
    /// use pdfcer_core::preflight::{PdfaConversion, PdfaLevel};
    ///
    /// let conversion = PdfaConversion::new().with_output_profile(srgb);
    /// let report = session.convert_to_pdfa(PdfaLevel::A2b, &conversion)?;
    /// for line in report.steps.iter().chain(&report.disclosures) {
    ///     println!("{line}");
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub fn convert_to_pdfa(
        &mut self,
        level: PdfaLevel,
        conversion: &PdfaConversion,
    ) -> Result<PdfaConversionReport, EditError> {
        self.convert_to_pdfa_using(level, conversion, PdfaEngines::new())
    }

    /// [`Self::convert_to_pdfa`], with the engines it cannot do without:
    ///
    /// - [`PdfaEngines::flattener`]: at [`PdfaLevel::A1b`], which forbids
    ///   transparency (ISO 19005-1 §6.4), every page's content is first
    ///   flattened by [`PdfaConversion::flatten`]
    ///   ([`Self::flatten_transparency`]); reported in
    ///   [`PdfaConversionReport::flatten`]. Annotations using transparency
    ///   are left and disclosed. Not used at 2b and 3b.
    /// - [`PdfaEngines::converter`]: `DeviceRGB` the output intent does not
    ///   cover (a CMYK or grey intent; PAI-CS-4) is converted to the
    ///   intent's profile ([`Self::convert_colours`]), unless a
    ///   [`PdfaConversion::default_profiles`] entry covers it at 2b/3b;
    ///   reported in [`PdfaConversionReport::colours`]. `DeviceCMYK`
    ///   beside an RGB intent is not converted (no CMYK source), and is
    ///   disclosed.
    ///
    /// # Errors
    ///
    /// Those of [`Self::convert_to_pdfa`], [`Self::flatten_transparency`]
    /// and [`Self::convert_colours`]; nothing is changed on any error.
    pub fn convert_to_pdfa_using(
        &mut self,
        level: PdfaLevel,
        conversion: &PdfaConversion,
        engines: PdfaEngines<'_>,
    ) -> Result<PdfaConversionReport, EditError> {
        pdfcer_pdfa_convert::convert_to_pdfa_using(self, level, conversion, engines)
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
        EditSession::strip_pdfa_signatures(self, report);
    }
    fn embed_fonts(
        &mut self,
        request: &pdfcer_fontsub::font_embed_missing::EmbedRequest,
    ) -> Result<pdfcer_fontsub::font_embed_missing::EmbedPlan, EditError> {
        EditSession::embed_fonts(self, request)
    }
    fn flatten_every_page(
        &mut self,
        options: &pdfcer_preflight::transparency::FlattenOptions,
        flattener: &dyn pdfcer_preflight::transparency::TransparencyFlattener,
        steps: &mut Vec<String>,
        disclosures: &mut Vec<String>,
    ) -> Result<pdfcer_preflight::transparency::FlattenTransparencyReport, EditError> {
        EditSession::flatten_every_page(self, options, flattener, steps, disclosures)
    }
    fn strip_pdfa_actions(
        &mut self,
        level: PdfaLevel,
    ) -> Result<Vec<crate::preflight::RemovedAction>, EditError> {
        EditSession::strip_pdfa_actions(self, level)
    }
    fn settle_pdfa_annotations(
        &mut self,
        level: PdfaLevel,
        report: &mut PdfaConversionReport,
    ) -> Result<(), EditError> {
        EditSession::settle_pdfa_annotations(self, level, report)
    }
    fn promote_inline_file_specs(
        &mut self,
        report: &mut PdfaConversionReport,
    ) -> Result<(), EditError> {
        EditSession::promote_inline_file_specs(self, report)
    }
    fn remove_pdfa_files(
        &mut self,
        level: PdfaLevel,
        conversion: &PdfaConversion,
        report: &mut PdfaConversionReport,
    ) {
        EditSession::remove_pdfa_files(self, level, conversion, report);
    }
    fn settle_pdfa_files(
        &mut self,
        level: PdfaLevel,
        report: &mut PdfaConversionReport,
    ) -> Result<(), EditError> {
        EditSession::settle_pdfa_files(self, level, report)
    }
    fn settle_pdfa_xfa(&mut self, report: &mut PdfaConversionReport) {
        EditSession::settle_pdfa_xfa(self, report);
    }
    fn settle_pdfa_intent(
        &mut self,
        level: PdfaLevel,
        conversion: &PdfaConversion,
        report: &mut PdfaConversionReport,
    ) -> Result<(), EditError> {
        EditSession::settle_pdfa_intent(self, level, conversion, report)
    }
    fn settle_pdfa_defaults(
        &mut self,
        level: PdfaLevel,
        conversion: &PdfaConversion,
        report: &mut PdfaConversionReport,
    ) -> Result<(), EditError> {
        EditSession::settle_pdfa_defaults(self, level, conversion, report)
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
        EditSession::convert_colours(self, scope, conversion, converter)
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
                self.page_annots(page.id)
                    .iter()
                    .filter_map(|item| {
                        let d = self.deref(item)?.as_dict()?;
                        let subtype = self.name_of(d, b"Subtype").unwrap_or_default();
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
        EditSession::settle_pdfa_widgets(self, report)
    }
    fn ensure_document_id(&mut self, report: &mut PdfaConversionReport) -> Result<(), EditError> {
        EditSession::ensure_document_id(self, report)
    }
    fn write_pdfa_claim(
        &mut self,
        level: PdfaLevel,
        conversion: &PdfaConversion,
        report: &mut PdfaConversionReport,
    ) -> Result<(), EditError> {
        EditSession::write_pdfa_claim(self, level, conversion, report)
    }
}
