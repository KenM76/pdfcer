//! The PDF/A and PDF/X claim writes, which live in
//! `pdfcer_preflight::verbs`; these delegators adapt core's conversion types
//! and its error.

use super::{CommandKind, EditError, EditSession, ObjectWrite};
use crate::object::{ObjId, Object};
use crate::preflight::{PdfaConversion, PdfaConversionReport, PdfaLevel};
use crate::prepress::{PdfxConversion, PdfxConversionReport, PdfxOutputIntent};
use pdfcer_preflight::PdfxLevel;
use pdfcer_preflight::verbs::pdfa_claim::{Conversion, Log};
use pdfcer_preflight::verbs::{Claims, ObjectNumbersExhausted};

impl From<ObjectNumbersExhausted> for EditError {
    fn from(_: ObjectNumbersExhausted) -> Self {
        Self::ObjectNumbersExhausted
    }
}

impl EditSession {
    /// The write that makes `id` hold `after`.
    pub(super) fn write_of(&self, id: ObjId, after: Object) -> ObjectWrite {
        pdfcer_preflight::verbs::write_of(&self.core, id, after)
    }

    /// Commit `objects` as one command of `kind`, when there are any.
    pub(super) fn commit_writes(&mut self, kind: CommandKind, objects: Vec<ObjectWrite>) {
        Claims::new(self).commit_writes(kind, objects);
    }

    /// A new profile object of `n` components, Flate-compressed.
    pub(super) fn profile_stream(&mut self, id: ObjId, icc: &[u8], n: i64) -> ObjectWrite {
        Claims::new(self).profile_stream(id, icc, n)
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

    /// The one `/GTS_PDFX` output intent carries `intent`'s condition.
    pub(super) fn settle_pdfx_intent(
        &mut self,
        intent: &PdfxOutputIntent,
        report: &mut PdfxConversionReport,
    ) -> Result<(), EditError> {
        Ok(Claims::new(self).settle_pdfx_intent(intent, report)?)
    }

    /// The PDF/X claim in Info and XMP, as one commit.
    pub(super) fn write_pdfx_claim(
        &mut self,
        level: PdfxLevel,
        conversion: &PdfxConversion,
        report: &mut PdfxConversionReport,
    ) -> Result<(), EditError> {
        Ok(Claims::new(self).write_pdfx_claim(level, conversion, report)?)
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
