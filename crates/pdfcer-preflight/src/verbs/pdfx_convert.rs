//! Convert a document to a PDF/X level: the shipped prepress verbs run in
//! order, the claim is written, and the result is validated before the
//! claim is allowed to stay.

use super::Claims;
use super::conversion_host::{ConversionHost, flatten_every_page, refuse_hidden_objects};
use super::conversion_txn::{Settlement, Staged, run_conversion, settle_claim};
use crate::transparency::TransparencyFlattener;
use crate::{
    Check, ColourFamily, PdfxConversion, PdfxConversionReport, PdfxLevel, Profile, ProfileRule,
    Severity, validate_pdfx,
};
use pdfcer_model::page_tree::{BoxResolution, Page, Rect};
use pdfcer_model::view::DocumentView;
use pdfcer_pageops::page_box::{PageBox, PageBoxEdit};
use pdfcer_pageops::page_change::CropBoxEdit;
use pdfcer_prepress::{
    ColourConversion, ColourConverter, ColourDestination, ConvertColoursReport, ConvertScope,
    InkEditReport, InkSelection,
};
use pdfcer_session::kind::CommandKind;

/// The session verbs the PDF/X conversion's own steps drive.
pub trait PdfxHost: ConversionHost {
    /// Convert the selected spot inks to process.
    ///
    /// # Errors
    ///
    /// The verb's refusals.
    fn spot_to_process(&mut self, selection: &InkSelection) -> Result<InkEditReport, Self::Error>;
    /// Convert colours in `scope`.
    ///
    /// # Errors
    ///
    /// The verb's refusals.
    fn convert_colours(
        &mut self,
        scope: &ConvertScope,
        conversion: &ColourConversion,
        converter: &dyn ColourConverter,
    ) -> Result<ConvertColoursReport, Self::Error>;
    /// The document's pages.
    ///
    /// # Errors
    ///
    /// The page tree cannot be read.
    fn pages(&self) -> Result<Vec<Page>, Self::Error>;
    /// Write the page box edits as one command.
    ///
    /// # Errors
    ///
    /// The verb's refusals.
    fn set_page_boxes(&mut self, edits: &[PageBoxEdit]) -> Result<(), Self::Error>;
}

/// Convert to PDF/X `level` for `conversion`'s printing condition, and
/// write the claim only when the result passes [`validate_pdfx`]. One undo
/// entry.
///
/// # Errors
///
/// Any error of the verbs it runs, after which nothing is changed.
pub fn convert_to_pdfx<H: PdfxHost>(
    host: &mut H,
    level: PdfxLevel,
    conversion: &PdfxConversion,
    flattener: &dyn TransparencyFlattener,
    converter: &dyn ColourConverter,
) -> Result<PdfxConversionReport, H::Error> {
    debug_assert!(
        !host.in_undo_group(),
        "convert_to_pdfx reverts its own entries"
    );
    host.check_ink_edit()?;
    refuse_hidden_objects(host)?;
    let mut report = PdfxConversionReport::new(level, validate_pdfx(&host.core().view(), level));
    let staged = run_conversion(
        host,
        CommandKind::ConvertToPdfx,
        &mut report,
        |s, r| pdfx_steps(s, level, conversion, flattener, converter, r),
        |s, r| Ok(Claims::new(s).write_pdfx_claim(level, conversion, r)?),
    )?;
    report.validation = validate_pdfx(&host.core().view(), level);
    report.after = report.validation.verdict();
    settle_pdfx_claim(host, conversion, staged, &mut report);
    Ok(report)
}

fn settle_pdfx_claim<H: PdfxHost>(
    host: &mut H,
    conversion: &PdfxConversion,
    staged: Staged,
    report: &mut PdfxConversionReport,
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
        CommandKind::ConvertToPdfx,
        &settlement,
        staged,
        &mut report.disclosures,
    );
    report.claimed = settled.claimed;
    report.kept_partial = settled.kept_partial;
}

fn pdfx_steps<H: PdfxHost>(
    host: &mut H,
    level: PdfxLevel,
    conversion: &PdfxConversion,
    flattener: &dyn TransparencyFlattener,
    converter: &dyn ColourConverter,
    report: &mut PdfxConversionReport,
) -> Result<(), H::Error> {
    if level != PdfxLevel::X4 {
        let flat = flatten_every_page(
            host,
            &conversion.flatten,
            flattener,
            &mut report.steps,
            &mut report.disclosures,
        )?;
        report.flatten = Some(flat);
    }
    if let Some(inks) = &conversion.spot_to_process {
        let spot = host.spot_to_process(inks)?;
        report.steps.push(format!(
            "Converted spot inks to process: {} colour space(s) changed.",
            spot.spaces
        ));
        for r in &spot.refused {
            report
                .disclosures
                .push(format!("Spot ink \"{}\" left: {}", r.ink, r.reason));
        }
        report.disclosures.extend(spot.disclosures.iter().cloned());
        report.spot_to_process = Some(spot);
    }
    pdfx_colours(host, level, conversion, converter, report)?;
    Claims::new(host).settle_pdfx_intent(&conversion.intent, report)?;
    if conversion.infer_trim_boxes {
        infer_trim_boxes(host, report)?;
    }
    Ok(())
}

/// Step 3: convert what `level` forbids to the intent's profile and embed
/// it as the `/GTS_PDFX` output intent.
fn pdfx_colours<H: PdfxHost>(
    host: &mut H,
    level: PdfxLevel,
    conversion: &PdfxConversion,
    converter: &dyn ColourConverter,
    report: &mut PdfxConversionReport,
) -> Result<(), H::Error> {
    let destination = ColourDestination::Profile(conversion.intent.profile.clone());
    let mut colours = ColourConversion::new(destination);
    colours.intent = conversion.rendering_intent;
    colours.embed_output_intent = Some("GTS_PDFX".to_owned());
    if matches!(level, PdfxLevel::X1a2001 | PdfxLevel::X1a2003) {
        colours.grey = draws_calibrated_grey(&host.core().view());
        if colours.grey {
            report.disclosures.push(
                "CalGray or ICC grey is drawn, which X-1a forbids, so every grey \
                 (DeviceGray too) was converted to the output profile."
                    .to_owned(),
            );
        }
    } else {
        colours.icc_rgb = false;
        colours.cal_rgb = false;
        colours.lab = false;
    }
    let done = host.convert_colours(&ConvertScope::All, &colours, converter)?;
    let families: Vec<&str> = done.by_source.iter().map(|c| c.source.name()).collect();
    report.steps.push(if families.is_empty() {
        "No colour needed converting.".to_owned()
    } else {
        format!(
            "Converted {} to the output profile ({} object(s) changed).",
            families.join(", "),
            done.changed.len()
        )
    });
    for u in &done.unconverted {
        report.disclosures.push(match u.object {
            Some(id) => format!("Not converted, {id} R: {}", u.reason),
            None => format!("Not converted: {}", u.reason),
        });
    }
    report.disclosures.extend(done.disclosures.iter().cloned());
    report.colours = Some(done);
    Ok(())
}

/// Whether anything drawn is `CalGray` or ICC grey.
fn draws_calibrated_grey(view: &DocumentView<'_>) -> bool {
    let profile = Profile {
        name: "calibrated grey".to_owned(),
        description: String::new(),
        rules: vec![ProfileRule::new(
            "grey",
            Check::ColourSpaceUsed {
                families: vec![ColourFamily::CalGray, ColourFamily::IccGray],
            },
            Severity::Info,
        )],
    };
    !crate::run(view, &profile).findings.is_empty()
}

/// Step 4: a `/TrimBox` equal to the crop box where neither a trim nor an
/// art box is written.
fn infer_trim_boxes<H: PdfxHost>(
    host: &mut H,
    report: &mut PdfxConversionReport,
) -> Result<(), H::Error> {
    let mut edits = Vec::new();
    for (i, page) in host.pages()?.iter().enumerate() {
        let defaulted = |r: BoxResolution| r == BoxResolution::Defaulted;
        if !defaulted(page.trim_box_resolution) || !defaulted(page.art_box_resolution) {
            continue;
        }
        let crop = page.crop_box;
        if !defaulted(page.bleed_box_resolution) && !contains(page.bleed_box, crop) {
            report.disclosures.push(format!(
                "Page {}: no trim box was written; the crop box lies outside the \
                 bleed box, so the finished size cannot be determined.",
                i.saturating_add(1)
            ));
            continue;
        }
        edits.push(PageBoxEdit::new(i, PageBox::Trim, CropBoxEdit::Set(crop)));
        report.trim_boxes.push(i);
    }
    if edits.is_empty() {
        return Ok(());
    }
    host.set_page_boxes(&edits)?;
    let pages: Vec<String> = report
        .trim_boxes
        .iter()
        .map(|i| i.saturating_add(1).to_string())
        .collect();
    report.steps.push(format!(
        "Wrote a TrimBox on {} page(s).",
        report.trim_boxes.len()
    ));
    report.disclosures.push(format!(
        "Inferred: the TrimBox of page(s) {} is the crop box, the finished size the \
         file implied (ISO 32000-2 Table 30); check it against the job.",
        pages.join(", ")
    ));
    Ok(())
}

/// `outer` contains `inner`.
fn contains(outer: Rect, inner: Rect) -> bool {
    outer.llx <= inner.llx
        && outer.lly <= inner.lly
        && outer.urx >= inner.urx
        && outer.ury >= inner.ury
}
