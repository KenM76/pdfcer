//! Convert a document to a PDF/A level: fonts embedded, forbidden actions
//! removed, an output intent and file identifier added, the claim
//! written, and the result validated before the claim may stay.

use super::{CommandKind, EditError, EditSession};
use crate::document::Document;
use crate::preflight::{
    PdfaConversion, PdfaConversionReport, PdfaLevel, PdfaReport, PdfaVerdict, Severity,
    validate_pdfa,
};
use crate::writer::SaveOptions;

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
    /// 4. A trailer `/ID` when there is none (FS-3).
    /// 5. The claim: Info dates as asked, and an unfiltered XMP packet
    ///    (created when absent) with `pdfaid:part`, `pdfaid:conformance`
    ///    `B`, and every Info text entry mirrored (MD-15 to MD-27).
    ///
    /// Then the bytes an incremental save would write are validated. On
    /// [`PdfaVerdict::Fails`] (or anything but `Conforms` with [`PdfaConversion::require_conforms`])
    /// the claim is taken back and, unless [`PdfaConversion::keep_partial`],
    /// every step too. A claim is never left on a file that fails.
    ///
    /// Not converted, so still reported by the validation: annotation
    /// appearances and flags, transparency at 1b, device colour beyond
    /// what the intent covers, attachments, XFA. A full-rewrite save that
    /// sets the producer breaks the `pdf:Producer` mirror; save
    /// incrementally or preserve the producer.
    ///
    /// # Errors
    ///
    /// Nothing is changed on any error.
    /// [`EditError::SignedInputRefused`] for a signed document without
    /// [`PdfaConversion::allow_signed`]; [`EditError::DocumentEncrypted`]
    /// and the certification gate;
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
        debug_assert!(
            !self.in_undo_group(),
            "convert_to_pdfa reverts its own entries"
        );
        self.check_ink_edit()?;
        let suppressed = self.base.suppressed_object_count();
        if suppressed > 0 {
            return Err(EditError::ObjectCreationWouldExposeHiddenObjects { count: suppressed });
        }
        let signatures = self.signature_census().signatures;
        if signatures > 0 && !conversion.allow_signed {
            return Err(EditError::SignedInputRefused { signatures });
        }
        let mut report = PdfaConversionReport::new(level, validate_pdfa(&self.view(), level));
        if signatures > 0 {
            report.disclosures.push(format!(
                "The document carries {signatures} signature(s); the conversion invalidates them."
            ));
        }
        let kind = CommandKind::ConvertToPdfa;
        let start = self.undo_top_serial();
        let ran = self.grouped(kind, |s| s.pdfa_steps(level, conversion, &mut report));
        let stepped = self.undo_top_serial() != start;
        if let Err(e) = ran {
            if stepped {
                self.revert_last();
            }
            return Err(e);
        }
        let before_claim = self.undo_top_serial();
        let claim = self.grouped(kind, |s| s.write_pdfa_claim(level, conversion, &mut report));
        let claimed = self.undo_top_serial() != before_claim;
        if let Err(e) = claim {
            for _ in 0..usize::from(claimed) + usize::from(stepped) {
                self.revert_last();
            }
            return Err(e);
        }
        report.validation = self.pdfa_saved_validation(level, &mut report.disclosures);
        report.after = report.validation.verdict();
        self.settle_pdfa_claim(conversion, stepped, claimed, &mut report);
        Ok(report)
    }

    /// The validation of the file an incremental save writes now: the
    /// header, binary comment and trailing-byte rows (FS-1, FS-2, FS-6)
    /// need bytes, which an edited session does not have.
    fn pdfa_saved_validation(&self, level: PdfaLevel, disclosures: &mut Vec<String>) -> PdfaReport {
        let saved = self
            .to_incremental_bytes(&SaveOptions::identity())
            .ok()
            .and_then(|(bytes, _)| Document::from_bytes(bytes).ok());
        if let Some(doc) = saved {
            return validate_pdfa(&doc.view(), level);
        }
        disclosures.push(
            "The converted document could not be saved for validation; the file-structure \
             rows were not checked."
                .to_owned(),
        );
        validate_pdfa(&self.view(), level)
    }

    /// Steps 1 to 4 of [`Self::convert_to_pdfa`], inside its undo group.
    fn pdfa_steps(
        &mut self,
        level: PdfaLevel,
        conversion: &PdfaConversion,
        report: &mut PdfaConversionReport,
    ) -> Result<(), EditError> {
        if let Some(request) = &conversion.embed {
            match self.embed_fonts(request) {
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
        }
        let removed = self.strip_pdfa_actions(level)?;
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
        self.settle_pdfa_intent(level, conversion, report)?;
        self.ensure_document_id(report)
    }

    /// Keep the claim when the validation allows it; otherwise take it,
    /// and the steps unless asked to keep them, back.
    fn settle_pdfa_claim(
        &mut self,
        conversion: &PdfaConversion,
        stepped: bool,
        claimed: bool,
        report: &mut PdfaConversionReport,
    ) {
        let accept = match report.after {
            PdfaVerdict::Conforms => true,
            PdfaVerdict::Unconfirmed => !conversion.require_conforms,
            PdfaVerdict::Fails => false,
        };
        let claim = report.level.claim();
        if accept {
            let entries = usize::from(stepped) + usize::from(claimed);
            self.coalesce_top(entries, CommandKind::ConvertToPdfa);
            report.claimed = claimed;
            if report.after == PdfaVerdict::Unconfirmed {
                report.disclosures.push(format!(
                    "The {claim} claim was written on an unconfirmed validation: nothing \
                     failed, but some requirements were not checked or need a person."
                ));
            }
            return;
        }
        if claimed {
            self.revert_last();
        }
        let failed = report
            .validation
            .preflight
            .findings
            .iter()
            .filter(|f| f.severity == Severity::Error)
            .count();
        let reason = if report.after == PdfaVerdict::Fails {
            format!("{failed} requirement(s) still fail")
        } else {
            "the validation was not confirmed and a confirmed result was required".to_owned()
        };
        report
            .disclosures
            .push(format!("The {claim} claim was NOT written: {reason}."));
        if stepped && conversion.keep_partial {
            report.kept_partial = true;
            report.disclosures.push(
                "The conversion steps were kept without the claim (one undo entry).".to_owned(),
            );
        } else if stepped {
            self.revert_last();
            report.disclosures.push(
                "Every conversion step was taken back; the document is unchanged.".to_owned(),
            );
        }
    }
}
