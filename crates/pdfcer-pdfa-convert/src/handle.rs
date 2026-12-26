//! The PDF/A feature handle: convert a document to a PDF/A level.

use pdfcer_edit_error::EditError;
use pdfcer_preflight::PdfaLevel;

use crate::convert::{PdfaHost, convert_to_pdfa_using};
use crate::{PdfaConversion, PdfaConversionReport, PdfaEngines};

/// Mutating PDF/A verbs over a session.
pub struct PdfaMut<'a, H> {
    session: &'a mut H,
}

impl<'a, H> PdfaMut<'a, H> {
    /// A handle over `session`.
    pub const fn new(session: &'a mut H) -> Self {
        Self { session }
    }
}

impl<H: PdfaHost> PdfaMut<'_, H> {
    /// Convert the document to PDF/A `level` (conformance B), and write the
    /// claim only when the result passes `validate_pdfa`. One undo entry.
    ///
    /// The steps, each reported in `PdfaConversionReport::steps`:
    ///
    /// 1. `PdfaConversion::embed`, when set (`Self::embed_fonts`); a
    ///    plan that embeds nothing is disclosed, not an error.
    /// 2. Every action PDF/A forbids is removed (ISO 19005-1 §6.6, -2/-3
    ///    §6.5; spec RAG `pdfa__req__interactive.md` IA-20 to IA-28):
    ///    widget `/A`, `/AA` on the catalog, pages, widgets and fields,
    ///    document JavaScript, and any action of a forbidden type or named
    ///    action. Each is listed in `PdfaConversionReport::removed_actions`.
    /// 3. A `/GTS_PDFA1` output intent (OI-1 to OI-5): an existing one is
    ///    kept; otherwise one sharing another intent's profile; otherwise
    ///    `PdfaConversion::output_profile`, when it is an RGB monitor or
    ///    printer profile of an ICC version the level allows.
    /// 4. When the AcroForm sets `/NeedAppearances` (IA-11), every text and
    ///    choice field appearance is generated from its value and the flag
    ///    removed (`Self::regenerate_appearances`); without the flag, only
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
    /// `crate::preflight::PdfaVerdict::Fails` (or anything but `Conforms` with `PdfaConversion::require_conforms`)
    /// the claim is taken back and, unless `PdfaConversion::keep_partial`,
    /// every step too. A claim is never left on a file that fails.
    ///
    /// Between steps 2 and 3, annotations are settled (missing markup
    /// appearances generated, forbidden subtypes flattened or deleted,
    /// flags and 1b opacity fixed; IA-1 to IA-10) and, at 2b/3b, the
    /// attachment keys supplied (EO-3, EO-5 to EO-7); each is disclosed.
    /// After step 3, `Self::convert_to_pdfa_using` converts uncovered
    /// `DeviceRGB` to the intent, and `PdfaConversion::default_profiles`
    /// cover the rest at 2b/3b. At 1b, it also flattens every
    /// page's transparency first (ISO 19005-1 §6.4; TG-1 to TG-6).
    /// With `PdfaConversion::remove_signatures`, every signature is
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
    /// `PdfaConversion::remove_attachments`, a dynamic XFA form (write
    /// its pages with `forms_mut().materialize_xfa` first). A full-rewrite save that
    /// sets the producer breaks the `pdf:Producer` mirror; save
    /// incrementally or preserve the producer.
    ///
    /// # Errors
    ///
    /// Nothing is changed on any error.
    /// `EditError::SignedInputRefused` for a signed document without
    /// `PdfaConversion::allow_signed` or
    /// `PdfaConversion::remove_signatures`; `EditError::DocumentEncrypted`
    /// and the certification gate (lifted by `remove_signatures`);
    /// `EditError::ObjectCreationWouldExposeHiddenObjects`; any error of
    /// `Self::embed_fonts` except `EditError::NoFontsToEmbed`.
    pub fn convert_to_pdfa(
        &mut self,
        level: PdfaLevel,
        conversion: &PdfaConversion,
    ) -> Result<PdfaConversionReport, EditError> {
        self.convert_to_pdfa_using(level, conversion, PdfaEngines::new())
    }

    /// `Self::convert_to_pdfa`, with the engines it cannot do without:
    ///
    /// - `PdfaEngines::flattener`: at `PdfaLevel::A1b`, which forbids
    ///   transparency (ISO 19005-1 §6.4), every page's content is first
    ///   flattened by `PdfaConversion::flatten`
    ///   (`Self::flatten_transparency`); reported in
    ///   `PdfaConversionReport::flatten`. Annotations using transparency
    ///   are left and disclosed. Not used at 2b and 3b.
    /// - `PdfaEngines::converter`: `DeviceRGB` the output intent does not
    ///   cover (a CMYK or grey intent; PAI-CS-4) is converted to the
    ///   intent's profile (`Self::convert_colours`), unless a
    ///   `PdfaConversion::default_profiles` entry covers it at 2b/3b;
    ///   reported in `PdfaConversionReport::colours`. `DeviceCMYK`
    ///   beside an RGB intent is not converted (no CMYK source), and is
    ///   disclosed.
    ///
    /// # Errors
    ///
    /// Those of `Self::convert_to_pdfa`, `Self::flatten_transparency`
    /// and `Self::convert_colours`; nothing is changed on any error.
    pub fn convert_to_pdfa_using(
        &mut self,
        level: PdfaLevel,
        conversion: &PdfaConversion,
        engines: PdfaEngines<'_>,
    ) -> Result<PdfaConversionReport, EditError> {
        convert_to_pdfa_using(self.session, level, conversion, engines)
    }
}
