//! The preflight feature handles: [`Preflight`] reads (PDF/UA validation,
//! document language); [`PreflightMut`] fixes up, converts and marks.

use crate::pdfx_conversion::{PdfxConversion, PdfxConversionReport};
use pdfcer_prepress::ColourConverter;
use pdfcer_session::apply::SessionHost;
use pdfcer_session::fold;
use pdfcer_session::kind::CommandKind;

use super::fixup_plan::{fixup_reach, plan_profile_fixups};
use super::fixup_steps::{FixupHost, fixup_step};
use super::hairline_fix::{self as hairline_fix, HairlineFixHost, HairlineFixReport};
use super::pdfua_fix::{self as pdfua_fix, PdfuaFixHost};
use super::pdfx_convert::{self as pdfx_convert, PdfxHost};
use super::ua_artifacts::{self, ArtifactHost, ArtifactMarkReport};
use super::ua_title;
use crate::fixup::{Fixup, FixupReport, FixupScope, FixupStep, FixupTools};
use crate::pdfua_fixup::{FixPdfuaOptions, FixPdfuaReport};
use crate::transparency::TransparencyFlattener;
use crate::{PdfuaPart, PdfuaReport, PdfxLevel, PreflightReport, Profile};

/// Read-only preflight verbs over a session.
pub struct Preflight<'a, H> {
    session: &'a H,
}

impl<H> Clone for Preflight<'_, H> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<H> Copy for Preflight<'_, H> {}

impl<'a, H> Preflight<'a, H> {
    /// A handle over `session`.
    pub const fn new(session: &'a H) -> Self {
        Self { session }
    }
}

impl<H: SessionHost> Preflight<'_, H> {
    /// The catalog's `/Lang`, decoded, when it is a string.
    #[must_use]
    pub fn document_language(&self) -> Option<String> {
        ua_title::document_language(self.session.core())
    }

    /// `validate_pdfua` on the session as it stands. The header row
    /// (veraPDF 6.1-1) reads file bytes, which an edited session has none
    /// of; a save keeps the opened file's header, so that row is answered
    /// from the opened file.
    #[must_use]
    pub fn validate_pdfua(&self, part: PdfuaPart) -> PdfuaReport {
        ua_title::validate(self.session.core(), part)
    }
}

/// Mutating preflight verbs over a session.
pub struct PreflightMut<'a, H> {
    session: &'a mut H,
}

impl<'a, H> PreflightMut<'a, H> {
    /// A handle over `session`.
    pub const fn new(session: &'a mut H) -> Self {
        Self { session }
    }
}

impl<H: FixupHost> PreflightMut<'_, H> {
    /// Run one preflight fixup over `scope` as ONE undo step
    /// (`CommandKind::ApplyFixup`), and say what it changed and what it
    /// could not.
    ///
    /// The scope narrows page-scoped fixups (flatten, hairlines, colour
    /// conversion) to the pages of its violations, and a downsample to the
    /// images they point at; a document-level violation widens to every
    /// page. Ink, PDF/UA and PDF/X fixups always act on the whole document,
    /// and the step says so when the scope was narrower. A scope with no
    /// violation runs nothing and says so. Needs-a-person and incomplete
    /// findings never select anything.
    ///
    /// Never fails: a verb's refusal, a missing engine or ICC profile, and
    /// anything the verb left undone are in `FixupReport::steps`. A failed
    /// verb writes nothing. `Fixup::ConvertToPdfx` is reported unavailable
    /// when this runs inside an outer undo group, because that verb takes
    /// back its own entries.
    pub fn apply_fixup(
        &mut self,
        fixup: &Fixup,
        scope: &FixupScope<'_>,
        tools: &FixupTools<'_>,
    ) -> FixupReport {
        let rule = match scope {
            FixupScope::Rule { rule_id, .. } => Some(*rule_id),
            _ => None,
        };
        let reach = fixup_reach(&self.session.core().view(), fixup, scope);
        fixup_run(self.session, |s| {
            vec![fixup_step(s, fixup, &reach, tools, rule)]
        })
    }

    /// Run the fixups of every rule of `profile` that has a violation in
    /// `report`, in profile order, as ONE undo step. A rule's own
    /// `crate::preflight::ProfileRule::fixups` are used; with `suggest`, a
    /// rule that names none uses `Fixup::suggested`. A rule with
    /// violations and no fixup gets an unavailable `none` step, and a fixup
    /// two rules share runs once with both rule ids. Every reach is resolved
    /// before the first write.
    ///
    /// `report` should come from this session as it stands; findings point
    /// at objects by index. Re-run preflight afterwards for what remains.
    pub fn apply_profile_fixups(
        &mut self,
        profile: &Profile,
        report: &PreflightReport,
        tools: &FixupTools<'_>,
        suggest: bool,
    ) -> FixupReport {
        let (planned, none) = {
            let view = self.session.core().view();
            plan_profile_fixups(profile, report, suggest, |fixup, scope| {
                fixup_reach(&view, fixup, scope)
            })
        };
        let mut out = fixup_run(self.session, |s| {
            let mut steps = Vec::new();
            for (fixup, reach, rules) in &planned {
                let mut step = fixup_step(s, fixup, reach, tools, None);
                step.rule_ids.clone_from(rules);
                steps.push(step);
            }
            steps
        });
        out.steps.extend(none);
        out
    }
}

impl<H: PdfuaFixHost> PreflightMut<'_, H> {
    /// Run every PDF/UA fixup in order, as one undo step, then re-validate:
    /// language, title, tab order, artifacts, identification. A fixup that
    /// is refused or skipped is recorded and the rest still run; the
    /// identification is written only when nothing else fails (see
    /// `Self::write_pdfua_identification`).
    ///
    /// # Errors
    ///
    /// Only the encryption and certification refusals; every fixup's own
    /// refusal lands in the report.
    pub fn fix_pdfua(
        &mut self,
        part: PdfuaPart,
        options: &FixPdfuaOptions,
    ) -> Result<FixPdfuaReport, H::Error> {
        pdfua_fix::fix_pdfua(self.session, part, options)
    }
}

impl<H: ArtifactHost> PreflightMut<'_, H> {
    /// Wrap content that is neither tagged nor an artifact in
    /// `/Artifact BMC … EMC` (ISO 32000-1 §14.8.2.2.2) on the tagged pages
    /// in `pages` (0-based; empty means every page). One undo step; only
    /// the content streams that change are rewritten.
    ///
    /// This is an **inference**: it treats every untagged item as
    /// decorative, which hides it from assistive technology. The report's
    /// `disclosures` says so, and names what was left: sequences whose
    /// `/MCID` the structure tree does not claim, and forms mixing tagged
    /// and untagged content. Annotation appearances are not page content
    /// and are not touched.
    ///
    /// A page is *tagged* when it has `/StructParents` or the structure
    /// tree claims one of its MCIDs; a page that is not is skipped, since
    /// marking all of it as artifacts would hide a whole page. Wraps never
    /// split a text object, a `q`/`Q` pair or a compatibility section, and
    /// never enclose tagged content (§14.6).
    ///
    /// # Errors
    ///
    /// `EditError::DocumentNotTagged` with no `/StructTreeRoot`;
    /// `EditError::PageOutOfRange`; the encryption and certification
    /// refusals; the content-write errors.
    pub fn mark_untagged_as_artifacts(
        &mut self,
        pages: &[usize],
    ) -> Result<ArtifactMarkReport, H::Error> {
        ua_artifacts::mark_untagged_as_artifacts(self.session, pages)
    }
}

impl<H: HairlineFixHost> PreflightMut<'_, H> {
    /// Widen every stroke on `pages` (0-based; duplicates ignored) that prints
    /// thinner than `min_width_pt` points along its thinnest axis, or has line
    /// width 0, so it prints exactly `min_width_pt` wide (ISO 32000-2
    /// §8.4.3.2). Each stroke is set in its own user space (`q <w> w … Q`
    /// around its bytes, the form's own stream for a form leaf), so nothing
    /// else on the page moves.
    ///
    /// A shared form is edited in place, so the widening reaches every place
    /// it is drawn; [`HairlineFixReport::forms`] says how far. Any pdf
    /// dimensions among the strokes now print at the new lineweight, which the
    /// report discloses. Strokes in Type 3 glyphs, tiling patterns,
    /// annotation appearances and stroked text are not changed
    /// ([`HAIRLINES_NOT_COVERED`](crate::HAIRLINES_NOT_COVERED)).
    ///
    /// The whole run is one undo step.
    ///
    /// # Errors
    ///
    /// The host's error: an invalid stroke style for a minimum that is not
    /// finite and positive; a page out of range; the encryption and
    /// certification refusals every content edit has. A page whose content
    /// cannot be read is reported in [`HairlineFixReport::skipped`] instead.
    pub fn fix_hairlines(
        &mut self,
        pages: &[usize],
        min_width_pt: f64,
    ) -> Result<HairlineFixReport, H::Error> {
        hairline_fix::fix_hairlines(self.session, pages, min_width_pt)
    }
}

impl<H: PdfxHost> PreflightMut<'_, H> {
    /// Convert the document to PDF/X `level` for `conversion`'s printing
    /// condition, and write the claim only when the result passes
    /// `validate_pdfx`. One undo entry.
    ///
    /// The steps, each reported in `PdfxConversionReport::steps`:
    ///
    /// 1. X-1a and X-3 forbid transparency (ISO 15930-4 §6.13, -6 §6.13):
    ///    every page's content is flattened through `flattener`
    ///    (`Self::flatten_transparency`). Annotations using transparency
    ///    are left and disclosed. X-4 keeps transparency.
    /// 2. `PdfxConversion::spot_to_process`, when set
    ///    (`Self::spot_to_process`).
    /// 3. Colours move to the intent's profile through `converter`
    ///    (`Self::convert_colours`; pdfcer-core does no colour
    ///    arithmetic, decision 064). X-1a converts `DeviceRGB`, ICC RGB,
    ///    `CalRGB` and `Lab`, and grey too when `CalGray` or ICC grey is
    ///    drawn (ISO 15930-4 §6.2.4); X-3 and X-4 convert `DeviceRGB` only,
    ///    since their colour-managed spaces are allowed. The profile becomes
    ///    the one `/GTS_PDFX` output intent (ISO 32000-2 §14.11.5, Table
    ///    365), with `crate::prepress::PdfxOutputIntent`'s condition
    ///    entries; any further `/GTS_PDFX` intent is removed.
    /// 4. Pages with neither a `/TrimBox` nor an `/ArtBox` get a `/TrimBox`
    ///    equal to the crop box, the value Table 30 already defaults it to;
    ///    disclosed as inferred. A page whose written `/BleedBox` does not
    ///    contain its crop box is left and disclosed. `/BleedBox` is never
    ///    written: it defaults to the crop box (§14.11.2).
    /// 5. The claim: Info `GTS_PDFXVersion` (and `GTS_PDFXConformance`
    ///    `PDF/X-1a:2001` for that level), `/Trapped`, `/Title`,
    ///    `/CreationDate` and `/ModDate` as asked; the XMP packet's
    ///    `pdfxid:GTS_PDFXVersion` with `pdfx:` and `pdf:Trapped` mirrors,
    ///    a packet created for X-4, which requires one (spec RAG
    ///    `pdfx__ref__file_identification.md`).
    ///
    /// Then the document is validated. On `crate::preflight::PdfxVerdict::Fails` (or
    /// anything but `Conforms` with `PdfxConversion::require_conforms`)
    /// the claim is taken back and, unless `PdfxConversion::keep_partial`,
    /// every step too: the document is as it was, and
    /// `PdfxConversionReport::validation` lists what remains. A claim is
    /// never left on a file that fails. On `Unconfirmed` the claim stays
    /// and the report says which rows pdfcer could not check.
    ///
    /// # Errors
    ///
    /// Any error of the verbs it runs, after which nothing is changed:
    /// `EditError::DocumentEncrypted` and the certification gate,
    /// `EditError::ObjectCreationWouldExposeHiddenObjects`,
    /// `EditError::FlattenPpiOutOfRange`,
    /// `EditError::TransparencyFlattenFailed`,
    /// `EditError::ColourConversionRefused` (an unusable profile).
    pub fn convert_to_pdfx(
        &mut self,
        level: PdfxLevel,
        conversion: &PdfxConversion,
        flattener: &dyn TransparencyFlattener,
        converter: &dyn ColourConverter,
    ) -> Result<PdfxConversionReport, H::Error> {
        pdfx_convert::convert_to_pdfx(self.session, level, conversion, flattener, converter)
    }
}

/// Run `body` on the host and fold what it committed into one undo entry
/// (none when the host already folds into an open group).
fn fixup_run<H: FixupHost>(
    host: &mut H,
    body: impl FnOnce(&mut H) -> Vec<FixupStep>,
) -> FixupReport {
    let start = host.undo_top_serial();
    let nested = host.in_undo_group();
    let steps = body(host);
    let own = host
        .core()
        .undo
        .iter()
        .rev()
        .take_while(|e| e.serial > start)
        .count();
    let undo_entries = if nested {
        0
    } else {
        fold::coalesce(host, own, CommandKind::ApplyFixup);
        own.min(1)
    };
    FixupReport::new(steps, undo_entries)
}
