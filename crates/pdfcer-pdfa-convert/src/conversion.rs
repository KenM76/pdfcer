//! The options, engines and report of a PDF/A conversion.

use pdfcer_fontsub::font_embed_missing::{EmbedPlan, EmbedRequest};
use pdfcer_preflight::transparency::{
    FlattenOptions, FlattenTransparencyReport, TransparencyFlattener,
};
use pdfcer_preflight::{PdfaLevel, PdfaReport, PdfaVerdict};
use pdfcer_prepress::{ColourConverter, ConvertColoursReport};

/// The engines `EditSession::convert_to_pdfa_using` may call.
/// pdfcer rasterises and converts colour through nothing else; a step
/// whose engine is `None` is skipped and what it would have fixed is
/// disclosed.
#[derive(Clone, Copy, Default)]
#[non_exhaustive]
pub struct PdfaEngines<'a> {
    /// Flattens transparency at PDF/A-1b (ISO 19005-1 §6.4).
    pub flattener: Option<&'a dyn TransparencyFlattener>,
    /// Converts device colour the output intent does not cover to the
    /// intent's profile (ISO 19005-1 §6.2.3.3, -2/-3 §6.2.4.3).
    pub converter: Option<&'a dyn ColourConverter>,
}

impl<'a> PdfaEngines<'a> {
    /// No engines.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            flattener: None,
            converter: None,
        }
    }

    /// Set [`Self::flattener`].
    #[must_use]
    pub const fn with_flattener(mut self, flattener: &'a dyn TransparencyFlattener) -> Self {
        self.flattener = Some(flattener);
        self
    }

    /// Set [`Self::converter`].
    #[must_use]
    pub const fn with_converter(mut self, converter: &'a dyn ColourConverter) -> Self {
        self.converter = Some(converter);
        self
    }
}

impl std::fmt::Debug for PdfaEngines<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PdfaEngines")
            .field("flattener", &self.flattener.is_some())
            .field("converter", &self.converter.is_some())
            .finish()
    }
}

/// How `EditSession::convert_to_pdfa` converts.
#[derive(Debug, Clone, PartialEq, Default)]
#[non_exhaustive]
pub struct PdfaConversion {
    /// An RGB ICC profile (sRGB is the usual choice) for the `/GTS_PDFA1`
    /// output intent, used only when the document has no output intent to
    /// share a profile with. pdfcer ships no profile (decision 064), so
    /// `None` adds no intent, and a page painting device colour then fails
    /// validation.
    pub output_profile: Option<Vec<u8>>,
    /// Fonts to embed first (`EditSession::embed_fonts`).
    /// `None` embeds nothing.
    pub embed: Option<EmbedRequest>,
    /// Seconds since 1970-01-01 UTC, written as `/ModDate` and
    /// `xmp:ModifyDate`, and as the creation date when there is none.
    /// `None` writes no date; pdfcer never reads the clock.
    pub at: Option<i64>,
    /// Convert a signed document. Off by default: the conversion changes
    /// what every signature covers (spec RAG `pdfa__req__interactive.md`
    /// IA-X2), so a signed input is refused.
    pub allow_signed: bool,
    /// Remove every signature first, so a signed document converts and the
    /// result claims no signature it no longer satisfies: each signed
    /// field loses its value but keeps its appearance, and the
    /// certification, usage rights and `/SigFlags` go; each disclosed
    /// (IA-X2). Implies [`Self::allow_signed`], and lifts the certification
    /// gate. Off by default.
    pub remove_signatures: bool,
    /// Write the claim only on [`PdfaVerdict::Conforms`]. Off by default:
    /// every level has rows pdfcer cannot check yet, so `Conforms` is
    /// unreachable today and the default claims on
    /// [`PdfaVerdict::Unconfirmed`], disclosed.
    pub require_conforms: bool,
    /// When the claim is refused, keep the conversion steps (one undo
    /// entry) without the claim. Off by default: a refused conversion
    /// changes nothing.
    pub keep_partial: bool,
    /// Remove the embedded files the level forbids: every one at PDF/A-1
    /// (with the `/EmbeddedFiles` name tree), and at PDF/A-2 each that is
    /// not itself a PDF/A-1 or -2 file. The file specifications stay, so
    /// links to them still name the file. Off by default: the files are
    /// kept, disclosed, and the claim is refused.
    pub remove_attachments: bool,
    /// How transparency is flattened at PDF/A-1b, which forbids it
    /// (ISO 19005-1 §6.4). Used only by
    /// `EditSession::convert_to_pdfa_using` with a flattener.
    pub flatten: FlattenOptions,
    /// ICC profiles to install as default colour spaces at PDF/A-2 and -3
    /// (ISO 19005-2 §6.2.4.3; ISO 32000-2 §8.6.5.6): one whose data
    /// colour space is RGB, CMYK or grey becomes `/DefaultRGB`,
    /// `/DefaultCMYK` or `/DefaultGray` in every resource dictionary, when
    /// the document paints that device family and the output intent does
    /// not cover it. Unused at PDF/A-1, where whether a default space
    /// satisfies the requirement is not sourced. Empty by default.
    pub default_profiles: Vec<Vec<u8>>,
}

impl PdfaConversion {
    /// No profile, no font embedding, no date; a signed input refused.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Set [`Self::output_profile`].
    #[must_use]
    pub fn with_output_profile(mut self, icc: Vec<u8>) -> Self {
        self.output_profile = Some(icc);
        self
    }

    /// Set [`Self::embed`].
    #[must_use]
    pub fn with_embed(mut self, request: EmbedRequest) -> Self {
        self.embed = Some(request);
        self
    }

    /// Set [`Self::at`].
    #[must_use]
    pub const fn with_time(mut self, unix_seconds: i64) -> Self {
        self.at = Some(unix_seconds);
        self
    }

    /// Set [`Self::allow_signed`].
    #[must_use]
    pub const fn with_allow_signed(mut self, allow: bool) -> Self {
        self.allow_signed = allow;
        self
    }

    /// Set [`Self::remove_signatures`].
    #[must_use]
    pub const fn with_remove_signatures(mut self, remove: bool) -> Self {
        self.remove_signatures = remove;
        self
    }

    /// Set [`Self::require_conforms`].
    #[must_use]
    pub const fn with_require_conforms(mut self, require: bool) -> Self {
        self.require_conforms = require;
        self
    }

    /// Set [`Self::remove_attachments`].
    #[must_use]
    pub const fn with_remove_attachments(mut self, remove: bool) -> Self {
        self.remove_attachments = remove;
        self
    }

    /// Add one of [`Self::default_profiles`].
    #[must_use]
    pub fn with_default_profile(mut self, icc: Vec<u8>) -> Self {
        self.default_profiles.push(icc);
        self
    }

    /// Set [`Self::flatten`].
    #[must_use]
    pub fn with_flatten(mut self, flatten: FlattenOptions) -> Self {
        self.flatten = flatten;
        self
    }

    /// Set [`Self::keep_partial`].
    #[must_use]
    pub const fn with_keep_partial(mut self, keep: bool) -> Self {
        self.keep_partial = keep;
        self
    }
}

pub use pdfcer_preflight::verbs::pdfa_actions::RemovedAction;

/// What `EditSession::convert_to_pdfa` did.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct PdfaConversionReport {
    /// The level converted to.
    pub level: PdfaLevel,
    /// The verdict on the document as it was.
    pub before: PdfaVerdict,
    /// The verdict on the converted document with the claim written.
    pub after: PdfaVerdict,
    /// The claim is in the document (one undo entry).
    pub claimed: bool,
    /// The claim was refused and the steps were kept without it
    /// ([`PdfaConversion::keep_partial`]).
    pub kept_partial: bool,
    /// The font embedding, when asked for and anything was embedded.
    pub fonts: Option<EmbedPlan>,
    /// The transparency flatten, at PDF/A-1b through
    /// `EditSession::convert_to_pdfa_using` with a flattener.
    pub flatten: Option<FlattenTransparencyReport>,
    /// The colour conversion to the output intent's profile, when one ran.
    pub colours: Option<ConvertColoursReport>,
    /// Every action and action entry removed.
    pub removed_actions: Vec<RemovedAction>,
    /// One sentence per step taken, in order.
    pub steps: Vec<String>,
    /// Everything inferred, removed, left or refused, one sentence each
    /// (rule 4).
    pub disclosures: Vec<String>,
    /// The validation of the converted document with the claim written:
    /// on a refusal, what remains.
    pub validation: PdfaReport,
}

impl PdfaConversionReport {
    /// An empty report for `level`, with `validation` standing for both
    /// verdicts until the conversion runs.
    pub fn new(level: PdfaLevel, validation: PdfaReport) -> Self {
        let before = validation.verdict();
        Self {
            level,
            before,
            after: before,
            claimed: false,
            kept_partial: false,
            fonts: None,
            flatten: None,
            colours: None,
            removed_actions: Vec::new(),
            steps: Vec::new(),
            disclosures: Vec::new(),
            validation,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builders_set_their_fields() {
        let c = PdfaConversion::new()
            .with_output_profile(vec![1, 2])
            .with_time(7)
            .with_allow_signed(true)
            .with_remove_signatures(true)
            .with_require_conforms(true)
            .with_keep_partial(true)
            .with_remove_attachments(true)
            .with_default_profile(vec![3]);
        assert_eq!(c.output_profile, Some(vec![1, 2]));
        assert_eq!(c.at, Some(7));
        assert!(c.allow_signed && c.remove_signatures && c.require_conforms);
        assert!(c.keep_partial && c.remove_attachments);
        assert_eq!(c.default_profiles, vec![vec![3]]);
    }

    #[test]
    fn default_conversion_refuses_signed_input_and_embeds_nothing() {
        let c = PdfaConversion::default();
        assert!(!c.allow_signed && c.embed.is_none() && c.at.is_none());
    }

    #[test]
    fn engines_default_to_none() {
        let e = PdfaEngines::new();
        assert!(e.flattener.is_none() && e.converter.is_none());
        assert_eq!(
            format!("{e:?}"),
            "PdfaEngines { flattener: false, converter: false }"
        );
    }
}
