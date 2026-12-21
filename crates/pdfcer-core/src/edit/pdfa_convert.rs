//! Convert a document to a PDF/A level: fonts embedded, forbidden actions
//! removed, an output intent and file identifier added, the claim
//! written, and the result validated before the claim may stay.

use super::{CommandKind, EditError, EditSession};
use crate::document::Document;
use crate::preflight::{
    PdfaConversion, PdfaConversionReport, PdfaEngines, PdfaLevel, PdfaReport, PdfaVerdict,
    Severity, validate_pdfa,
};
use pdfcer_print_ready::InkHost as _;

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
    /// [`PdfaVerdict::Fails`] (or anything but `Conforms` with [`PdfaConversion::require_conforms`])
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
    /// its pages with [`Self::materialize_xfa`] first). A full-rewrite save that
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
        debug_assert!(
            !self.in_undo_group(),
            "convert_to_pdfa reverts its own entries"
        );
        if conversion.remove_signatures {
            if crate::encryption_gate::forbids(
                &self.core.base,
                &[crate::crypto::PermissionBit::ModifyContents],
            ) {
                return Err(EditError::DocumentEncrypted);
            }
        } else {
            self.check_ink_edit()?;
        }
        let suppressed = self.core.base.suppressed_object_count();
        if suppressed > 0 {
            return Err(EditError::ObjectCreationWouldExposeHiddenObjects { count: suppressed });
        }
        let signatures = self.signing().signature_census().signatures;
        if signatures > 0 && !conversion.allow_signed && !conversion.remove_signatures {
            return Err(EditError::SignedInputRefused { signatures });
        }
        let mut report = PdfaConversionReport::new(level, validate_pdfa(&self.view(), level));
        if signatures > 0 && !conversion.remove_signatures {
            report.disclosures.push(format!(
                "The document carries {signatures} signature(s); the conversion invalidates them."
            ));
        }
        let kind = CommandKind::ConvertToPdfa;
        let start = self.undo_top_serial();
        let ran = self.grouped(kind, |s| {
            s.pdfa_steps(level, conversion, engines, &mut report)
        });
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

    /// Steps 1 to 5 of [`Self::convert_to_pdfa`], inside its undo group.
    fn pdfa_steps(
        &mut self,
        level: PdfaLevel,
        conversion: &PdfaConversion,
        engines: PdfaEngines<'_>,
        report: &mut PdfaConversionReport,
    ) -> Result<(), EditError> {
        if conversion.remove_signatures {
            self.strip_pdfa_signatures(report);
        }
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
        if let (PdfaLevel::A1b, Some(flattener)) = (level, engines.flattener) {
            let flat = self.flatten_every_page(
                &conversion.flatten,
                flattener,
                &mut report.steps,
                &mut report.disclosures,
            )?;
            report.flatten = Some(flat);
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
        self.bake_pdfa_appearances(report)?;
        self.remove_forbidden_annotations(level, report)?;
        self.settle_pdfa_annotations(level, report)?;
        self.promote_inline_file_specs(report)?;
        self.remove_pdfa_files(level, conversion, report);
        self.settle_pdfa_files(level, report)?;
        self.settle_pdfa_xfa(report);
        self.settle_pdfa_intent(level, conversion, report)?;
        self.convert_pdfa_colours(level, conversion, engines.converter, report)?;
        self.settle_pdfa_defaults(level, conversion, report)?;
        self.resolve_need_appearances(report);
        self.settle_pdfa_widgets(report)?;
        self.ensure_document_id(report)
    }

    /// IA-11, IA-12: regenerate every variable-text appearance from its
    /// value and drop `/NeedAppearances` ([`Self::regenerate_appearances`]);
    /// without the flag, only fields with no appearance are drawn. The
    /// appearances are inferred, so they are disclosed (rule 4); a form the
    /// generator refuses is disclosed and left for the validation to report.
    fn resolve_need_appearances(&mut self, report: &mut PdfaConversionReport) {
        let needs = crate::forms::parse_acroform(&self.graph()).is_some_and(|f| {
            f.need_appearances
                || f.fields.iter().any(|field| {
                    matches!(
                        field.field_type,
                        Some(crate::forms::FieldType::Text | crate::forms::FieldType::Choice)
                    ) && !field.widgets.is_empty()
                        && !field.has_appearance()
                })
        });
        if !needs {
            return;
        }
        match self.regenerate_appearances() {
            Ok(regen) => {
                let cleared = if regen.need_appearances_cleared {
                    " and removed /NeedAppearances"
                } else {
                    ""
                };
                report.steps.push(format!(
                    "Generated {} field appearance(s){cleared}.",
                    regen.regenerated
                ));
                report.disclosures.push(
                    "Field appearances were generated by pdfcer from the field values, not drawn \
                     by the document's author."
                        .to_owned(),
                );
                if regen.unencodable_chars > 0 {
                    report.disclosures.push(format!(
                        "{} character(s) in field values had no WinAnsi code and are not drawn.",
                        regen.unencodable_chars
                    ));
                }
                if regen.da_colour_unmodelled {
                    report.disclosures.push(
                        "A field's text colour uses an unmodelled colour space; it was \
                         drawn black."
                            .to_owned(),
                    );
                }
            }
            Err(e) => report.disclosures.push(format!(
                "The field appearances could not be generated: {e}."
            )),
        }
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
