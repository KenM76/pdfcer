//! One fixup step: run the verb a [`Fixup`] wraps and turn its report into
//! a [`FixupStep`], over a [`FixupHost`].

use super::fixup_plan::Reach;
use crate::fixup::{Fixup, FixupOutcome, FixupStep, FixupTools};
use crate::pdfua_fixup::{
    FixPdfuaOptions, FixPdfuaReport, PdfuaFixup, PdfuaFixupOutcome, PdfuaFixupResult,
};
use crate::pdfx_conversion::{PdfxConversion, PdfxConversionReport};
use crate::transparency::{FlattenOptions, FlattenTransparencyReport, TransparencyFlattener};
use crate::{PdfuaPart, PdfxLevel};
use pdfcer_prepress::{
    ColourConversion, ColourConverter, ColourDestination, ConvertColoursReport, ConvertScope,
    InkEditReport, InkKind, InkList, InkSelection,
};
use pdfcer_samples::ResampleMethod;
use pdfcer_session::apply::SessionHost;

/// What a hairline fix changed, as a fixup step reports it.
#[derive(Debug, Clone, PartialEq, Default)]
#[non_exhaustive]
pub struct HairlineOutcome {
    /// Strokes widened.
    pub changed: usize,
    /// `(page index, reason)` for each page left unchanged.
    pub skipped: Vec<(usize, String)>,
    /// What a shell must show.
    pub disclosures: Vec<String>,
}

/// The session verbs a fixup step drives. Every error is the verb's
/// rendered message: a step reports it as a failure and nothing more.
pub trait FixupHost: SessionHost + Sized {
    /// Flatten transparency on `pages`.
    fn flatten_transparency(
        &mut self,
        pages: &[usize],
        options: &FlattenOptions,
        flattener: &dyn TransparencyFlattener,
    ) -> Result<FlattenTransparencyReport, String>;
    /// Widen strokes below `min_width_pt` on `pages`.
    fn fix_hairlines(
        &mut self,
        pages: &[usize],
        min_width_pt: f64,
    ) -> Result<HairlineOutcome, String>;
    /// Rename the ink `from` to `to`.
    fn alias_ink(&mut self, from: &str, to: &str) -> Result<InkEditReport, String>;
    /// The document's inks.
    fn inks(&self) -> InkList;
    /// Convert the selected spot inks to process.
    fn spot_to_process(&mut self, selection: &InkSelection) -> Result<InkEditReport, String>;
    /// Convert colours in `scope`.
    fn convert_colours(
        &mut self,
        scope: &ConvertScope,
        conversion: &ColourConversion,
        converter: &dyn ColourConverter,
    ) -> Result<ConvertColoursReport, String>;
    /// Convert to PDF/X `level`.
    fn convert_to_pdfx(
        &mut self,
        level: PdfxLevel,
        conversion: &PdfxConversion,
        flattener: &dyn TransparencyFlattener,
        converter: &dyn ColourConverter,
    ) -> Result<PdfxConversionReport, String>;
    /// The serial of the newest undo entry.
    fn undo_top_serial(&self) -> u64;
    /// Run every PDF/UA fixup.
    fn fix_pdfua(
        &mut self,
        part: PdfuaPart,
        options: &FixPdfuaOptions,
    ) -> Result<FixPdfuaReport, String>;
    /// Run one PDF/UA fixup inside its own undo group, after the metadata
    /// edit check.
    fn run_pdfua_one(
        &mut self,
        step: PdfuaFixup,
        part: PdfuaPart,
        options: &FixPdfuaOptions,
        disclosures: &mut Vec<String>,
    ) -> Result<PdfuaFixupResult, String>;
    /// Resample images as the downsample fixup asks, reporting into `step`.
    fn downsample(
        &mut self,
        step: FixupStep,
        reach: &Reach,
        above_to: (u16, u16),
        method: ResampleMethod,
    ) -> FixupStep;
}

const WHOLE_DOCUMENT: &str = "This fixup acts on the whole document, not only the scope.";

/// Run `fixup` over `reach`.
pub fn fixup_step<H: FixupHost>(
    host: &mut H,
    fixup: &Fixup,
    reach: &Reach,
    tools: &FixupTools<'_>,
    rule: Option<&str>,
) -> FixupStep {
    let step = FixupStep::new(fixup.name(), rule);
    let pages = match &reach.pages {
        Ok(p) => p.clone(),
        Err(why) => return step.unavailable(format!("Not run: {why}.")),
    };
    let mut step = match fixup {
        Fixup::FlattenTransparency(o) => step_flatten(host, step, &pages, o, tools),
        Fixup::FixHairlines { min_width_pt } => step_hairlines(host, step, &pages, *min_width_pt),
        Fixup::AliasInk { from, to } => {
            let r = host.alias_ink(from, to);
            ink_step(step, r, &format!("Renamed ink {from} to {to}"))
        }
        Fixup::SpotToProcess { keep } => step_spot(host, step, keep),
        Fixup::ConvertColours(c) => step_colours(host, step, &pages, reach.narrowed, c, tools),
        Fixup::ConvertToPdfx { level, conversion } => {
            step_pdfx(host, step, *level, conversion, tools)
        }
        Fixup::FixPdfua {
            part,
            options,
            step: one,
        } => step_pdfua(host, step, *part, options, *one),
        Fixup::DownsampleImages {
            above_ppi,
            to_ppi,
            method,
        } => host.downsample(step, reach, (*above_ppi, *to_ppi), *method),
    };
    let document_wide = matches!(
        fixup,
        Fixup::AliasInk { .. }
            | Fixup::SpotToProcess { .. }
            | Fixup::ConvertToPdfx { .. }
            | Fixup::FixPdfua { .. }
    );
    if document_wide && reach.narrowed {
        step.disclosures.push(WHOLE_DOCUMENT.to_owned());
    }
    step
}

fn step_flatten<H: FixupHost>(
    host: &mut H,
    step: FixupStep,
    pages: &[usize],
    options: &FlattenOptions,
    tools: &FixupTools<'_>,
) -> FixupStep {
    let Some(flattener) = tools.flattener else {
        return step.unavailable("Not run: no transparency flattener was supplied.");
    };
    let mut step = step;
    match host.flatten_transparency(pages, options, flattener) {
        Ok(r) => {
            for p in r.pages.iter().filter(|p| p.mode.is_some()) {
                step.wrote(1, format!("Flattened page {}.", p.page.saturating_add(1)));
                for a in &p.annotations_left {
                    step.not_done.push(format!(
                        "Page {}: annotation {a} still uses transparency.",
                        p.page.saturating_add(1)
                    ));
                }
                step.disclosures.extend(p.notes.iter().cloned());
            }
            step.disclosures.extend(r.disclosures);
            step
        }
        Err(e) => step.failed(e),
    }
}

fn step_hairlines<H: FixupHost>(
    host: &mut H,
    step: FixupStep,
    pages: &[usize],
    min: f64,
) -> FixupStep {
    let mut step = step;
    match host.fix_hairlines(pages, min) {
        Ok(r) => {
            step.wrote(
                r.changed,
                format!("Widened {} stroke(s) to {min} pt.", r.changed),
            );
            for (page, why) in r.skipped {
                step.not_done
                    .push(format!("Page {}: {why}", page.saturating_add(1)));
            }
            step.disclosures.extend(r.disclosures);
            step
        }
        Err(e) => step.failed(e),
    }
}

fn step_spot<H: FixupHost>(host: &mut H, step: FixupStep, keep: &[String]) -> FixupStep {
    let converted: Vec<String> = host
        .inks()
        .inks
        .into_iter()
        .filter(|i| i.kind == InkKind::Spot && !keep.contains(&i.name))
        .map(|i| i.name)
        .collect();
    if converted.is_empty() {
        return step;
    }
    let what = format!("Converted spot ink(s) {} to process", converted.join(", "));
    let r = host.spot_to_process(&InkSelection::Only(converted));
    ink_step(step, r, &what)
}

fn step_colours<H: FixupHost>(
    host: &mut H,
    step: FixupStep,
    pages: &[usize],
    narrowed: bool,
    conversion: &ColourConversion,
    tools: &FixupTools<'_>,
) -> FixupStep {
    let Some(converter) = tools.converter else {
        return step.unavailable("Not run: no colour converter was supplied.");
    };
    let mut conversion = conversion.clone();
    if let ColourDestination::Profile(bytes) = &mut conversion.destination
        && bytes.is_empty()
    {
        let Some(icc) = tools.icc_profile else {
            return step.unavailable(
                "Not run: it converts to a supplied ICC profile and none was supplied.",
            );
        };
        *bytes = icc.to_vec();
    }
    let scope = if narrowed {
        ConvertScope::Pages(pages.to_vec())
    } else {
        ConvertScope::All
    };
    let mut step = step;
    match host.convert_colours(&scope, &conversion, converter) {
        Ok(r) => {
            step.wrote(
                r.changed.len(),
                format!("Converted colours in {} object(s).", r.changed.len()),
            );
            for u in r.unconverted {
                let at = u.object.map(|o| format!("{o}: ")).unwrap_or_default();
                step.not_done.push(format!("{at}{}", u.reason));
            }
            step.disclosures.extend(r.disclosures);
            step
        }
        Err(e) => step.failed(e),
    }
}

fn step_pdfx<H: FixupHost>(
    host: &mut H,
    step: FixupStep,
    level: PdfxLevel,
    conversion: &PdfxConversion,
    tools: &FixupTools<'_>,
) -> FixupStep {
    if host.in_undo_group() {
        return step
            .unavailable("Not run: a PDF/X conversion cannot run inside another undo group.");
    }
    let (Some(flattener), Some(converter)) = (tools.flattener, tools.converter) else {
        return step.unavailable("Not run: a PDF/X conversion needs both a transparency flattener and a colour converter.");
    };
    let mut conversion = conversion.clone();
    if conversion.intent.profile.is_empty() {
        let Some(icc) = tools.icc_profile else {
            return step.unavailable("Not run: a PDF/X conversion needs the output intent's ICC profile and none was supplied.");
        };
        conversion.intent.profile = icc.to_vec();
    }
    conversion.at = conversion.at.or(tools.at);
    if conversion.title.is_none() {
        conversion.title = tools.title.map(str::to_owned);
    }
    let start = host.undo_top_serial();
    let r = match host.convert_to_pdfx(level, &conversion, flattener, converter) {
        Ok(r) => r,
        Err(e) => return step.failed(e),
    };
    let mut step = step;
    let wrote = host.undo_top_serial() != start;
    step.disclosures.extend(r.disclosures);
    if r.claimed {
        step.wrote(
            1,
            format!(
                "Converted to PDF/{}; it now {}.",
                level.as_str().to_ascii_uppercase(),
                r.after.as_str()
            ),
        );
        step.changed.extend(r.steps);
        return step;
    }
    let left = r.validation.preflight.findings.len();
    if wrote && r.kept_partial {
        step.wrote(1, "Kept the partial conversion.");
        step.changed.extend(r.steps);
        step.not_done.push(format!(
            "No PDF/X claim was written: the file still {} ({left} finding(s)).",
            r.after.as_str()
        ));
        return step;
    }
    step.failed(format!(
        "Not converted: the result {} PDF/{} ({left} finding(s)), so every step was taken back.",
        r.after.as_str(),
        level.as_str().to_ascii_uppercase()
    ))
}

fn step_pdfua<H: FixupHost>(
    host: &mut H,
    step: FixupStep,
    part: PdfuaPart,
    options: &FixPdfuaOptions,
    one: Option<PdfuaFixup>,
) -> FixupStep {
    let mut disclosures = Vec::new();
    let results = match one {
        None => match host.fix_pdfua(part, options) {
            Ok(r) => {
                disclosures = r.disclosures;
                r.results
            }
            Err(e) => return step.failed(e),
        },
        Some(s) => match host.run_pdfua_one(s, part, options, &mut disclosures) {
            Ok(r) => vec![r],
            Err(e) => return step.failed(e),
        },
    };
    let mut step = step;
    for r in results {
        let line = format!("{}: {}", r.fixup.as_str(), r.detail);
        match r.outcome {
            PdfuaFixupOutcome::Applied => step.wrote(1, line),
            PdfuaFixupOutcome::AlreadyDone => {}
            _ => step.not_done.push(line),
        }
    }
    if step.count == 0 && !step.not_done.is_empty() {
        step.outcome = FixupOutcome::Failed;
    }
    step.disclosures.extend(disclosures);
    step
}

fn ink_step(step: FixupStep, result: Result<InkEditReport, String>, what: &str) -> FixupStep {
    let r = match result {
        Ok(r) => r,
        Err(e) => return step.failed(e),
    };
    let mut step = step;
    step.wrote(
        r.changed.len(),
        format!("{what} in {} object(s).", r.changed.len()),
    );
    for refusal in r.refused {
        let at = refusal
            .object
            .map(|o| format!(" in {o}"))
            .unwrap_or_default();
        step.not_done
            .push(format!("Ink {}{at}: {}", refusal.ink, refusal.reason));
    }
    for o in r.overprint_lost {
        step.disclosures.push(format!(
            "{o} paints a converted ink under overprint and no longer overprints."
        ));
    }
    step.disclosures.extend(r.disclosures);
    step
}
