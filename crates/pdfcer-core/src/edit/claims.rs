//! The PDF/A and PDF/X claim writes, which live in
//! `pdfcer_preflight::verbs`; these delegators adapt core's conversion types
//! and its error.

use super::{CommandKind, EditError, EditSession, ObjectWrite};
use crate::preflight::{PdfaConversion, PdfaConversionReport, PdfaLevel};
use pdfcer_preflight::transparency::{
    FlattenOptions, FlattenTransparencyReport, TransparencyFlattener,
};
use pdfcer_preflight::verbs::Claims;
use pdfcer_preflight::verbs::conversion_host::ConversionHost;
use pdfcer_preflight::verbs::conversion_txn::UndoGroupHost;
use pdfcer_preflight::verbs::pdfa_claim::{Conversion, Log};
use pdfcer_print_ready::InkHost;

impl EditSession {
    /// Commit `objects` as one command of `kind`, when there are any.
    pub(super) fn commit_writes(&mut self, kind: CommandKind, objects: Vec<ObjectWrite>) {
        Claims::new(self).commit_writes(kind, objects);
    }

    /// A `/GTS_PDFA1` output intent: kept, shared from another intent, or
    /// `conversion`'s profile embedded when PDF/A accepts it.
    pub(super) fn settle_pdfa_intent(
        &mut self,
        level: PdfaLevel,
        conversion: &PdfaConversion,
        report: &mut PdfaConversionReport,
    ) -> Result<(), EditError> {
        let conversion = pdfa_input(conversion);
        let mut log = pdfa_log(report);
        Ok(Claims::new(self).settle_pdfa_intent(level, &conversion, &mut log)?)
    }

    /// A trailer `/ID` when there is none (ISO 19005-1 §6.1.3).
    pub(super) fn ensure_document_id(
        &mut self,
        report: &mut PdfaConversionReport,
    ) -> Result<(), EditError> {
        let mut log = pdfa_log(report);
        Ok(Claims::new(self).ensure_document_id(&mut log)?)
    }

    /// The PDF/A claim: Info dates, then the XMP packet. One commit.
    pub(super) fn write_pdfa_claim(
        &mut self,
        level: PdfaLevel,
        conversion: &PdfaConversion,
        report: &mut PdfaConversionReport,
    ) -> Result<(), EditError> {
        let conversion = pdfa_input(conversion);
        let mut log = pdfa_log(report);
        Ok(Claims::new(self).write_pdfa_claim(level, &conversion, &mut log)?)
    }
}

impl ConversionHost for EditSession {
    type Error = EditError;

    fn check_ink_edit(&self) -> Result<(), EditError> {
        InkHost::check_ink_edit(self)
    }
    fn hidden_objects(count: usize) -> EditError {
        EditError::ObjectCreationWouldExposeHiddenObjects { count }
    }
    fn suppressed_objects(&self) -> usize {
        self.core.base.suppressed_object_count()
    }
    fn page_count(&self) -> Result<usize, EditError> {
        Ok(self.pages()?.len())
    }
    fn flatten_pages(
        &mut self,
        pages: &[usize],
        options: &FlattenOptions,
        flattener: &dyn TransparencyFlattener,
    ) -> Result<FlattenTransparencyReport, EditError> {
        self.output_mut()
            .flatten_transparency(pages, options, flattener)
    }
}

impl UndoGroupHost for EditSession {
    fn grouped<R>(&mut self, kind: CommandKind, f: impl FnOnce(&mut Self) -> R) -> R {
        EditSession::grouped(self, kind, f)
    }
    fn undo_top_serial(&self) -> u64 {
        EditSession::undo_top_serial(self)
    }
}

fn pdfa_input(conversion: &PdfaConversion) -> Conversion<'_> {
    Conversion {
        output_profile: conversion.output_profile.as_deref(),
        at: conversion.at,
    }
}

fn pdfa_log(report: &mut PdfaConversionReport) -> Log<'_> {
    Log {
        steps: &mut report.steps,
        disclosures: &mut report.disclosures,
    }
}
