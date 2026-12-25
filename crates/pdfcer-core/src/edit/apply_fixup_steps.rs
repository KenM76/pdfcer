//! One fixup step: delegates to the preflight verbs over this session.

use super::apply_fixup::Reach;
use super::{CommandKind, EditSession, FixPdfuaOptions, PdfuaFixup, PdfuaFixupResult};
use crate::optimize::ResampleMethod;
use crate::preflight::{
    FixPdfuaReport, Fixup, FixupStep, FixupTools, PdfuaPart, PdfxConversion, PdfxConversionReport,
    PdfxLevel,
};
use crate::prepress::{
    ColourConversion, ColourConverter, ConvertColoursReport, ConvertScope, InkEditReport, InkList,
    InkSelection,
};
use pdfcer_preflight::transparency::{
    FlattenOptions, FlattenTransparencyReport, TransparencyFlattener,
};
use pdfcer_preflight::verbs::fixup_steps::{self as steps, FixupHost, HairlineOutcome};

impl EditSession {
    /// Run `fixup` over `reach`.
    pub(super) fn fixup_step(
        &mut self,
        fixup: &Fixup,
        reach: &Reach,
        tools: &FixupTools<'_>,
        rule: Option<&str>,
    ) -> FixupStep {
        steps::fixup_step(self, fixup, reach, tools, rule)
    }
}

fn text<T, E: std::fmt::Display>(r: Result<T, E>) -> Result<T, String> {
    r.map_err(|e| e.to_string())
}

impl FixupHost for EditSession {
    fn flatten_transparency(
        &mut self,
        pages: &[usize],
        options: &FlattenOptions,
        flattener: &dyn TransparencyFlattener,
    ) -> Result<FlattenTransparencyReport, String> {
        text(EditSession::flatten_transparency(
            self, pages, options, flattener,
        ))
    }
    fn fix_hairlines(
        &mut self,
        pages: &[usize],
        min_width_pt: f64,
    ) -> Result<HairlineOutcome, String> {
        let r = text(EditSession::fix_hairlines(self, pages, min_width_pt))?;
        let mut out = HairlineOutcome::default();
        out.changed = r.changed;
        out.skipped = r.skipped;
        out.disclosures = r.disclosures;
        Ok(out)
    }
    fn alias_ink(&mut self, from: &str, to: &str) -> Result<InkEditReport, String> {
        text(EditSession::alias_ink(self, from, to))
    }
    fn inks(&self) -> InkList {
        EditSession::inks(self)
    }
    fn spot_to_process(&mut self, selection: &InkSelection) -> Result<InkEditReport, String> {
        text(EditSession::spot_to_process(self, selection))
    }
    fn convert_colours(
        &mut self,
        scope: &ConvertScope,
        conversion: &ColourConversion,
        converter: &dyn ColourConverter,
    ) -> Result<ConvertColoursReport, String> {
        text(EditSession::convert_colours(
            self, scope, conversion, converter,
        ))
    }
    fn convert_to_pdfx(
        &mut self,
        level: PdfxLevel,
        conversion: &PdfxConversion,
        flattener: &dyn TransparencyFlattener,
        converter: &dyn ColourConverter,
    ) -> Result<PdfxConversionReport, String> {
        text(EditSession::convert_to_pdfx(
            self, level, conversion, flattener, converter,
        ))
    }
    fn undo_top_serial(&self) -> u64 {
        EditSession::undo_top_serial(self)
    }
    fn fix_pdfua(
        &mut self,
        part: PdfuaPart,
        options: &FixPdfuaOptions,
    ) -> Result<FixPdfuaReport, String> {
        text(EditSession::fix_pdfua(self, part, options))
    }
    fn run_pdfua_one(
        &mut self,
        step: PdfuaFixup,
        part: PdfuaPart,
        options: &FixPdfuaOptions,
        disclosures: &mut Vec<String>,
    ) -> Result<PdfuaFixupResult, String> {
        text(self.check_content_edit())?;
        Ok(self.grouped(CommandKind::FixPdfua, |me| {
            pdfcer_preflight::verbs::pdfua_fix::run_pdfua_step(me, step, part, options, disclosures)
        }))
    }
    fn downsample(
        &mut self,
        step: FixupStep,
        reach: &Reach,
        above_to: (u16, u16),
        method: ResampleMethod,
    ) -> FixupStep {
        pdfcer_optimize::verbs::fixup_downsample::step_downsample(
            self, step, reach, above_to, method,
        )
    }
}
