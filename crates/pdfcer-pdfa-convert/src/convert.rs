//! The PDF/A conversion run over a [`PdfaHost`]: the gates, the ordered
//! steps, and the settlement of the claim.

use crate::steps::{self, PageAnnotation};
use crate::{PdfaConversion, PdfaConversionReport, PdfaEngines};
use pdfcer_edit_error::EditError;
use pdfcer_fontsub::font_embed_missing::{EmbedPlan, EmbedRequest};
use pdfcer_forms::verbs::RegenOutcome;
use pdfcer_model::object::ObjId;
use pdfcer_preflight::transparency::{
    FlattenOptions, FlattenTransparencyReport, TransparencyFlattener,
};
use pdfcer_preflight::verbs::conversion_txn::{
    Settlement, Staged, UndoGroupHost, run_conversion, settle_claim,
};
use pdfcer_preflight::{ColourFamily, PdfaIntent, PdfaLevel, PdfaReport, Severity};
use pdfcer_prepress::{ColourConversion, ColourConverter, ConvertColoursReport, ConvertScope};
use pdfcer_session::kind::CommandKind;
use pdfcer_vector::annot_outcome::AnnotFlattenOutcome;
use pdfcer_vector::verbs::bake_appearances::BakeAppearancesOutcome;

/// The session operations a PDF/A conversion runs on. Each step method
/// records what it did into `report` and changes the document through the
/// host's undo log.
pub trait PdfaHost: UndoGroupHost {
    /// The document's permissions forbid modifying contents.
    fn forbids_modify_contents(&self) -> bool;
    /// The refusal of an ordinary ink edit: encryption, then certification.
    ///
    /// # Errors
    ///
    /// [`EditError::DocumentEncrypted`] or the certification refusal.
    fn check_edit_allowed(&self) -> Result<(), EditError>;
    /// How many objects the document hides from the session.
    fn suppressed_object_count(&self) -> usize;
    /// How many signatures the document carries.
    fn signature_count(&self) -> usize;
    /// The validation of the document as the session holds it.
    fn validate(&self, level: PdfaLevel) -> PdfaReport;
    /// The validation of the bytes an incremental save writes now, `None`
    /// when they cannot be produced or reopened.
    fn validate_saved(&self, level: PdfaLevel) -> Option<PdfaReport>;
    /// Remove every signature, each disclosed.
    fn strip_pdfa_signatures(&mut self, report: &mut PdfaConversionReport);
    /// Embed the document's missing fonts.
    ///
    /// # Errors
    ///
    /// Any error of font embedding, including [`EditError::NoFontsToEmbed`].
    fn embed_fonts(&mut self, request: &EmbedRequest) -> Result<EmbedPlan, EditError>;
    /// Flatten every page's transparency (PDF/A-1b).
    ///
    /// # Errors
    ///
    /// Any error of the flatten.
    fn flatten_every_page(
        &mut self,
        options: &FlattenOptions,
        flattener: &dyn TransparencyFlattener,
        steps: &mut Vec<String>,
        disclosures: &mut Vec<String>,
    ) -> Result<FlattenTransparencyReport, EditError>;
    /// Remove every action `level` forbids.
    ///
    /// # Errors
    ///
    /// A failed write.
    fn strip_pdfa_actions(
        &mut self,
        level: PdfaLevel,
    ) -> Result<Vec<crate::RemovedAction>, EditError>;
    /// The output intent's colour space and the device colour families the
    /// document paints.
    fn pdfa_colour_state(&self) -> (PdfaIntent, Vec<ColourFamily>);
    /// Convert colours as `conversion` asks, through `converter`.
    ///
    /// # Errors
    ///
    /// Any error of colour conversion.
    fn convert_colours(
        &mut self,
        scope: &ConvertScope,
        conversion: &ColourConversion,
        converter: &dyn ColourConverter,
    ) -> Result<ConvertColoursReport, EditError>;
    /// Generate the markup appearances annotations lack.
    ///
    /// # Errors
    ///
    /// Any error of the bake.
    fn bake_missing_appearances(&mut self) -> Result<BakeAppearancesOutcome, EditError>;
    /// Every page's annotations, in page order.
    ///
    /// # Errors
    ///
    /// A page-tree error.
    fn page_annotations(&self) -> Result<Vec<Vec<PageAnnotation>>, EditError>;
    /// Burn the annotation `id` of page `page_index` into the page.
    ///
    /// # Errors
    ///
    /// [`EditError::AnnotationNotFlattenable`] and the flatten refusals.
    fn flatten_page_annotation(
        &mut self,
        page_index: usize,
        id: ObjId,
    ) -> Result<AnnotFlattenOutcome, EditError>;
    /// Delete the annotation `id`.
    ///
    /// # Errors
    ///
    /// Any error of the deletion.
    fn delete_annotation(&mut self, id: ObjId) -> Result<(), EditError>;
    /// A variable-text field needs its appearance generated: the AcroForm
    /// sets `/NeedAppearances`, or a text or choice field with widgets has
    /// none.
    fn needs_appearance_regeneration(&self) -> bool;
    /// Regenerate variable-text appearances and drop `/NeedAppearances`.
    ///
    /// # Errors
    ///
    /// Any error of the regeneration.
    fn regenerate_appearances(&mut self) -> Result<RegenOutcome, EditError>;
    /// Fix annotation flags, opacity and appearances.
    ///
    /// # Errors
    ///
    /// A failed write.
    fn settle_pdfa_annotations(
        &mut self,
        level: PdfaLevel,
        report: &mut PdfaConversionReport,
    ) -> Result<(), EditError>;
    /// Give inline file specifications their own objects.
    ///
    /// # Errors
    ///
    /// A failed write.
    fn promote_inline_file_specs(
        &mut self,
        report: &mut PdfaConversionReport,
    ) -> Result<(), EditError>;
    /// Remove the embedded files `level` forbids, when asked.
    fn remove_pdfa_files(
        &mut self,
        level: PdfaLevel,
        conversion: &PdfaConversion,
        report: &mut PdfaConversionReport,
    );
    /// Supply the attachment keys PDF/A requires.
    ///
    /// # Errors
    ///
    /// A failed write.
    fn settle_pdfa_files(
        &mut self,
        level: PdfaLevel,
        report: &mut PdfaConversionReport,
    ) -> Result<(), EditError>;
    /// Remove a static XFA form's `/XFA` and any `/NeedsRendering`.
    fn settle_pdfa_xfa(&mut self, report: &mut PdfaConversionReport);
    /// The `/GTS_PDFA1` output intent.
    ///
    /// # Errors
    ///
    /// A failed write.
    fn settle_pdfa_intent(
        &mut self,
        level: PdfaLevel,
        conversion: &PdfaConversion,
        report: &mut PdfaConversionReport,
    ) -> Result<(), EditError>;
    /// Install the default colour spaces (PDF/A-2 and -3).
    ///
    /// # Errors
    ///
    /// A failed write.
    fn settle_pdfa_defaults(
        &mut self,
        level: PdfaLevel,
        conversion: &PdfaConversion,
        report: &mut PdfaConversionReport,
    ) -> Result<(), EditError>;
    /// Give every widget an appearance.
    ///
    /// # Errors
    ///
    /// A failed write.
    fn settle_pdfa_widgets(&mut self, report: &mut PdfaConversionReport) -> Result<(), EditError>;
    /// Add a trailer `/ID` when there is none.
    ///
    /// # Errors
    ///
    /// A failed write.
    fn ensure_document_id(&mut self, report: &mut PdfaConversionReport) -> Result<(), EditError>;
    /// Write the claim: Info dates and the XMP packet.
    ///
    /// # Errors
    ///
    /// A failed write.
    fn write_pdfa_claim(
        &mut self,
        level: PdfaLevel,
        conversion: &PdfaConversion,
        report: &mut PdfaConversionReport,
    ) -> Result<(), EditError>;
}

/// Convert the document to PDF/A `level`, writing the claim only when the
/// result passes validation; one undo entry. Nothing is changed on any error.
///
/// # Errors
///
/// [`EditError::SignedInputRefused`] for a signed document without
/// [`PdfaConversion::allow_signed`] or [`PdfaConversion::remove_signatures`];
/// [`EditError::DocumentEncrypted`] and the certification gate (lifted by
/// `remove_signatures`);
/// [`EditError::ObjectCreationWouldExposeHiddenObjects`]; any step's error.
pub fn convert_to_pdfa_using<H: PdfaHost>(
    host: &mut H,
    level: PdfaLevel,
    conversion: &PdfaConversion,
    engines: PdfaEngines<'_>,
) -> Result<PdfaConversionReport, EditError> {
    debug_assert!(
        !host.in_undo_group(),
        "convert_to_pdfa reverts its own entries"
    );
    if conversion.remove_signatures {
        if host.forbids_modify_contents() {
            return Err(EditError::DocumentEncrypted);
        }
    } else {
        host.check_edit_allowed()?;
    }
    let suppressed = host.suppressed_object_count();
    if suppressed > 0 {
        return Err(EditError::ObjectCreationWouldExposeHiddenObjects { count: suppressed });
    }
    let signatures = host.signature_count();
    if signatures > 0 && !conversion.allow_signed && !conversion.remove_signatures {
        return Err(EditError::SignedInputRefused { signatures });
    }
    let mut report = PdfaConversionReport::new(level, host.validate(level));
    if signatures > 0 && !conversion.remove_signatures {
        report.disclosures.push(format!(
            "The document carries {signatures} signature(s); the conversion invalidates them."
        ));
    }
    let staged = run_conversion(
        host,
        CommandKind::ConvertToPdfa,
        &mut report,
        |s, r| pdfa_steps(s, level, conversion, engines, r),
        |s, r| s.write_pdfa_claim(level, conversion, r),
    )?;
    report.validation = saved_validation(host, level, &mut report.disclosures);
    report.after = report.validation.verdict();
    settle(host, conversion, staged, &mut report);
    Ok(report)
}

fn saved_validation<H: PdfaHost>(
    host: &H,
    level: PdfaLevel,
    disclosures: &mut Vec<String>,
) -> PdfaReport {
    if let Some(saved) = host.validate_saved(level) {
        return saved;
    }
    disclosures.push(
        "The converted document could not be saved for validation; the file-structure \
         rows were not checked."
            .to_owned(),
    );
    host.validate(level)
}

fn pdfa_steps<H: PdfaHost>(
    host: &mut H,
    level: PdfaLevel,
    conversion: &PdfaConversion,
    engines: PdfaEngines<'_>,
    report: &mut PdfaConversionReport,
) -> Result<(), EditError> {
    if conversion.remove_signatures {
        host.strip_pdfa_signatures(report);
    }
    embed_missing_fonts(host, conversion, report)?;
    if let (PdfaLevel::A1b, Some(flattener)) = (level, engines.flattener) {
        let flat = host.flatten_every_page(
            &conversion.flatten,
            flattener,
            &mut report.steps,
            &mut report.disclosures,
        )?;
        report.flatten = Some(flat);
    }
    let removed = host.strip_pdfa_actions(level)?;
    if !removed.is_empty() {
        report.steps.push(format!(
            "Removed {} action(s) PDF/A forbids.",
            removed.len()
        ));
        for r in &removed {
            report.disclosures.push(format!(
                "Removed /{} from {} R: {}.",
                r.key, r.holder, r.reason
            ));
        }
    }
    report.removed_actions = removed;
    steps::bake_pdfa_appearances(host, level, report)?;
    steps::remove_forbidden_annotations(host, level, report)?;
    host.settle_pdfa_annotations(level, report)?;
    host.promote_inline_file_specs(report)?;
    host.remove_pdfa_files(level, conversion, report);
    host.settle_pdfa_files(level, report)?;
    host.settle_pdfa_xfa(report);
    host.settle_pdfa_intent(level, conversion, report)?;
    steps::convert_pdfa_colours(host, level, conversion, engines.converter, report)?;
    host.settle_pdfa_defaults(level, conversion, report)?;
    steps::resolve_need_appearances(host, report);
    host.settle_pdfa_widgets(report)?;
    host.ensure_document_id(report)
}

fn embed_missing_fonts<H: PdfaHost>(
    host: &mut H,
    conversion: &PdfaConversion,
    report: &mut PdfaConversionReport,
) -> Result<(), EditError> {
    let Some(request) = &conversion.embed else {
        return Ok(());
    };
    match host.embed_fonts(request) {
        Ok(plan) => {
            report
                .steps
                .push("Embedded the document's missing fonts.".to_owned());
            report.fonts = Some(plan);
        }
        Err(EditError::NoFontsToEmbed { blocked }) => report.disclosures.push(format!(
            "No font was embedded: {blocked} candidate(s) were refused."
        )),
        Err(e) => return Err(e),
    }
    Ok(())
}

fn settle<H: PdfaHost>(
    host: &mut H,
    conversion: &PdfaConversion,
    staged: Staged,
    report: &mut PdfaConversionReport,
) {
    let failed = report
        .validation
        .preflight
        .findings
        .iter()
        .filter(|f| f.severity == Severity::Error)
        .count();
    let settlement = Settlement {
        verdict: report.after.into(),
        claim: report.level.claim(),
        require_conforms: conversion.require_conforms,
        keep_partial: conversion.keep_partial,
        failed,
    };
    let settled = settle_claim(
        host,
        CommandKind::ConvertToPdfa,
        &settlement,
        staged,
        &mut report.disclosures,
    );
    report.claimed = settled.claimed;
    report.kept_partial = settled.kept_partial;
}
