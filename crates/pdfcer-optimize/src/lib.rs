//! Optimize: operator-chosen size reduction (Pass 616.1, decision 191).
//!
//! An optimize run is three steps:
//! 1. **Settings.** An [`OptimizeSettings`] comes from a [`Preset`], a
//!    profile file ([`profile`]), or code. It names a default action for every
//!    eligible stream, an ordered list of [`Rule`]s, and per-object overrides.
//! 2. **Plan.** `EditSession::plan_optimize` performs every encoding in
//!    memory and returns an [`OptimizePlan`]. Its per-object sizes are real
//!    results, not estimates, so the plan is also the dry run.
//! 3. **Apply and save.** `EditSession::apply_optimize` commits the plan as
//!    one undoable command. `EditSession::save_optimized` writes a full
//!    rewrite, rebuilds its structure under [`OptimizeSettings::structure`],
//!    and keeps the original instead when the result is not smaller.
//!
//! Decision 191's guarantees:
//! - An object no action selected is copied byte-identical, unless a
//!   [`OptimizeSettings::structure`] option is on: a structure rebuild
//!   renumbers and re-serializes every object, still without changing any
//!   decoded content.
//! - **Never larger.** An object whose re-encoding is not strictly smaller
//!   keeps its stored form, and a whole file that is not strictly smaller is
//!   not written.
//! - A signed document is refused unless [`OptimizeSettings::allow_signed`]
//!   is set, and the plan then states how many signatures break.
//! - Every lossy change is listed in the plan. The actions in this Pass are
//!   all lossless.
//!
//! Precedence: a per-object override beats every rule, a later rule beats an
//! earlier one, and any rule beats the default.
//!
//! The session verbs (`EditSession::plan_optimize` and the rest) and
//! `lower_version`, which opens a session, live in `pdfcer-core`, which
//! re-exports this crate as `pdfcer_core::optimize`. [`space_audit`]
//! attributes a file's bytes to content categories.

#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented
)]

pub mod space_audit;
pub use pdfcer_visual_diff::ssim;
#[cfg(test)]
#[path = "test_pdf_tests.rs"]
pub(crate) mod test_pdf;

#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub mod actions;
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub mod annots;
pub mod budget;
pub mod cleanup;
mod compat;
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub mod content;
pub mod discard;
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub mod fragments;
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub mod glyph_usage;
pub mod image;
mod lower_version;
pub(crate) mod object_data;
pub mod objects;
mod preset;
pub mod profile;
pub mod resubset;
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub mod resubset_list;
mod resubset_merge;
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub mod resubset_plan;
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub mod select;
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub mod smooth;
pub(crate) mod smooth_fit;
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub mod streams;
mod struct_dest;
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub mod verbs;
mod version_floor;

use std::collections::BTreeMap;
use std::fmt;

pub use crate::space_audit::ImageClass;
pub use cleanup::{BrokenBookmark, BrokenLink, BrokenTarget, CleanupOptions, CleanupPlan};
pub use compat::{FeatureUse, VersionFeature, features_used};
pub use content::{
    ContentChange, ContentPatch, ContentSkip, Numbers, Rounding, Tolerance, Unrounded, Whitespace,
};
pub use discard::DiscardOptions;
pub use image::jpeg_quality::estimate_jpeg_quality;
pub use image::pipeline::{ImageChange, JpegQuality};
pub use image::{
    COLORS_RANGE, Chroma, Conversion, ImageConvert, ImageEncode, ImagePatch, ImageSkip, ImageStep,
    KeyedResample, Predictor, QUALITY_LEVELS, ResampleMethod, ResolvedImage, SettingSource,
    Sourced, SsimPick, SsimScore, Threshold, VersionRaise, structural_similarity,
};
pub use lower_version::{LowerError, LowerOptions, LowerRoute, LoweredVersion, lower_version};
pub use objects::{DiscardObject, ObjectDiscard};
pub use preset::Preset;
pub use select::{PageRanges, Selector};
pub use version_floor::{
    FloorOptions, IccProfile, IccVersionGate, Requirement, Unprovable, VersionFloor, version_floor,
    version_floor_with,
};

pub use pdfcer_model::writer::{RebuildOptions, RebuildReport};

use crate::space_audit::SpaceCategory;
use pdfcer_attach::doc_metadata::{MetadataItem, MetadataItemId, MetadataKind};
use pdfcer_model::object::ObjId;

/// What to do with one stream.
///
/// `#[non_exhaustive]`: later Passes add image, font and content actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum StreamAction {
    /// Keep the stream exactly as stored.
    Leave,
    /// Decode the generic filter chain and re-encode as one `/FlateDecode`
    /// at zlib `level` (0 to 9; 9 is smallest). Lossless in decoded content.
    ///
    /// Applies to unfiltered streams and to chains of `FlateDecode`,
    /// `LZWDecode`, `ASCIIHexDecode`, `ASCII85Decode` and `RunLengthDecode`.
    /// Predictor `/DecodeParms` are dropped, because the stored data is no
    /// longer predicted.
    Recompress {
        /// zlib level, 0 to 9.
        level: u8,
    },
    /// As [`Self::Recompress`], but one `/BrotliDecode` at Brotli `quality`
    /// (0 to 11; 11 is smallest). Written only when named, never by a preset
    /// or `auto` (decision 194): committing it adds the PDF Association
    /// Brotli extension (EXTN-BROTLI-1) to the catalog's `/Extensions` and
    /// raises `/Version` to 2.0. Skipped under a PDF/A claim.
    Brotli {
        /// Brotli quality, 0 to 11.
        quality: u8,
    },
    /// Image settings, merged field by field over the actions before it
    /// (decision 192). A non-image stream gets the last `leave` or
    /// `recompress-N` before it instead.
    Image(ImagePatch),
    /// Content-stream compaction, merged the same way over the actions
    /// before it; lossless. Applies to page content, form XObjects and
    /// tiling patterns, re-encoded with the last `recompress-N` or
    /// `brotli-N` before it (`recompress-9` after `leave`). Other streams
    /// get that action instead.
    Content(ContentPatch),
}

impl StreamAction {
    /// The profile spelling: `leave` or `recompress-N`.
    #[must_use]
    pub fn to_profile_string(self) -> String {
        match self {
            Self::Leave => "leave".to_owned(),
            Self::Recompress { level } => format!("recompress-{level}"),
            Self::Brotli { quality } => format!("brotli-{quality}"),
            Self::Image(patch) => patch.to_string(),
            Self::Content(patch) => patch.to_string(),
        }
    }

    /// Parse the profile spelling. `recompress` alone means level 9;
    /// `image(...)` is [`ImagePatch::parse`], `content(...)`
    /// [`ContentPatch::parse`].
    ///
    /// # Errors
    ///
    /// A message naming the accepted spellings.
    pub fn parse(text: &str) -> Result<Self, String> {
        if text.trim_start().starts_with("image(") {
            return ImagePatch::parse(text).map(Self::Image);
        }
        if text.trim_start().starts_with("content(") {
            return ContentPatch::parse(text).map(Self::Content);
        }
        match text {
            "leave" => Ok(Self::Leave),
            "recompress" => Ok(Self::Recompress { level: 9 }),
            "brotli" => Ok(Self::Brotli { quality: 11 }),
            _ => numbered(text, "recompress-", 9)
                .map(|level| Self::Recompress { level })
                .or_else(|| numbered(text, "brotli-", 11).map(|quality| Self::Brotli { quality }))
                .ok_or_else(|| {
                    format!(
                        "unknown action {text:?}; expected leave, recompress, recompress-0..9, brotli, brotli-0..11, image(...) or content(...)"
                    )
                }),
        }
    }

    /// Whether the action can change decoded content: an image patch that
    /// sets a target `ppi` with a method other than `off`, asks for JPEG, or
    /// converts to another format. A plan says per image whether it did
    /// ([`ImageChange::is_lossy`]); an exact palette is not lossy there.
    #[must_use]
    pub fn is_lossy(self) -> bool {
        match self {
            Self::Leave | Self::Recompress { .. } | Self::Brotli { .. } => false,
            Self::Content(p) => matches!(p.round, Some(content::Rounding::Within(_))),
            Self::Image(p) => {
                (p.ppi.is_some() && p.method != Some(ResampleMethod::Off))
                    || p.encode == Some(ImageEncode::Jpeg)
                    || p.convert.is_some_and(|c| c != ImageConvert::Keep)
            }
        }
    }
}

impl fmt::Display for StreamAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_profile_string())
    }
}

/// An action applied to every object a [`Selector`] matches.
#[derive(Debug, Clone, PartialEq)]
pub struct Rule {
    /// Which objects the rule covers.
    pub select: Selector,
    /// What to do with them.
    pub action: StreamAction,
}

/// Everything an optimize run is told to do.
///
/// `#[non_exhaustive]`: build one with [`OptimizeSettings::new`] or
/// [`Preset::settings`] and set fields.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct OptimizeSettings {
    /// The action for an eligible stream no rule or override selects. An
    /// [`StreamAction::Image`] here leaves every non-image stream as stored;
    /// image settings that keep a preset's recompression go in
    /// [`Self::images`].
    pub streams: StreamAction,
    /// Image settings for every image, merged over `streams` and under every
    /// rule and override; [`ImagePatch::new`] sets none. Non-image streams
    /// keep `streams`.
    pub images: ImagePatch,
    /// Content-stream compaction for every eligible stream, merged after
    /// `images` and under every rule and override; `None` compacts none.
    pub content: Option<ContentPatch>,
    /// Rules, in order. A later match beats an earlier one.
    pub rules: Vec<Rule>,
    /// Per-object overrides. These beat every rule.
    pub objects: BTreeMap<ObjId, StreamAction>,
    /// Proceed on a signed document, invalidating its signatures.
    pub allow_signed: bool,
    /// The structure rebuild done at save: drop unreferenced objects, merge
    /// identical ones, pack objects into object streams. All off keeps the
    /// file's structure.
    pub structure: RebuildOptions,
    /// Links and bookmarks that go nowhere, and named destinations nothing
    /// names, removed before saving. See [`cleanup`].
    pub cleanup: CleanupOptions,
    /// User data removed before saving, by metadata kind. See [`discard`].
    pub discard: DiscardOptions,
    /// How far, in points, [`DiscardObject::SmoothLines`] may move the
    /// drawing; [`DEFAULT_SMOOTH_TOLERANCE`] to start. Not a positive
    /// finite number smooths nothing.
    pub smooth_tolerance: f64,
    /// Embedded font programs removed before saving, chosen as
    /// [`pdfcer_fontsub::font_unembed`] chooses them; `None` removes none. Skipped,
    /// with a note, in a document that identifies itself as PDF/A, which
    /// requires embedded fonts.
    pub unembed: Option<pdfcer_fontsub::font_unembed::UnembedRequest>,
    /// Embedded TrueType programs cut down to the glyphs the document
    /// draws, by the cutter a shell installs; `None` cuts none. See
    /// [`resubset`].
    pub resubset: Option<resubset::ResubsetFonts>,
    /// The highest PDF version the result may need. `None` raises the
    /// version as the changes need (JBIG2 to 1.4, Brotli to 2.0, object
    /// streams to 1.5); `Some` skips every change needing more, with a
    /// reason, and leaves object streams unpacked under 1.5. Features the
    /// document already uses above it are reported by [`features_used`],
    /// not removed.
    pub compatibility: Option<pdfcer_model::PdfVersion>,
}

/// The tolerance [`OptimizeSettings::new`] starts with, in points: a fifth
/// of a typical 0.5 pt drawing line, under a pixel at 600 dpi.
pub const DEFAULT_SMOOTH_TOLERANCE: f64 = 0.1;

impl OptimizeSettings {
    /// Settings that change nothing: every stream is left, nothing allowed.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            streams: StreamAction::Leave,
            images: ImagePatch::new(),
            content: None,
            rules: Vec::new(),
            objects: BTreeMap::new(),
            allow_signed: false,
            structure: RebuildOptions::none(),
            cleanup: CleanupOptions::none(),
            discard: DiscardOptions::none(),
            smooth_tolerance: DEFAULT_SMOOTH_TOLERANCE,
            unembed: None,
            resubset: None,
            compatibility: None,
        }
    }

    /// Install `source` as the font cutter of a [`Self::resubset`] request
    /// that has none ([`resubset::ResubsetFonts::unbound`], as a parsed
    /// profile gives); a request already naming a cutter is left as it is.
    pub fn install_resubsetter(&mut self, source: &'static dyn resubset::FontResubsetter) {
        if let Some(r) = self.resubset.as_mut().filter(|r| !r.is_bound()) {
            *r = r.with_source(source);
        }
    }

    /// Every action matching one object, folded in the precedence in the
    /// module docs: `streams`, then `images`, then `content`, then matching
    /// rules in order,
    /// then the per-object override.
    #[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
    pub fn resolve(&self, id: ObjId, facts: &select::ObjectFacts<'_>) -> image::Resolved {
        let rules = self
            .rules
            .iter()
            .enumerate()
            .filter(|(_, r)| r.select.matches(id, facts))
            .map(|(n, r)| (r.action, SettingSource::Rule(n)));
        let object = self.objects.get(&id).map(|a| (*a, SettingSource::Object));
        image::fold(
            std::iter::once((self.streams, SettingSource::Streams))
                .chain(
                    (self.images != ImagePatch::new())
                        .then_some((StreamAction::Image(self.images), SettingSource::Images)),
                )
                .chain(
                    self.content
                        .map(|p| (StreamAction::Content(p), SettingSource::Streams)),
                )
                .chain(rules)
                .chain(object),
        )
    }
}

impl Default for OptimizeSettings {
    fn default() -> Self {
        Self::new()
    }
}

/// Why a plan was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Refusal {
    /// The document is signed and [`OptimizeSettings::allow_signed`] is not
    /// set. A full rewrite invalidates every signature.
    Signed {
        /// Signature dictionaries found.
        signatures: usize,
        /// Of those, certification signatures.
        certifications: usize,
    },
    /// The document is encrypted. pdfcer's full rewrite does not re-encrypt,
    /// so there is no override: decrypt, optimize, then encrypt again.
    Encrypted,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Signed {
                signatures,
                certifications,
            } => write!(
                f,
                "the document has {signatures} signature(s) ({certifications} certification); \
                 optimizing invalidates all of them. Allow it explicitly to proceed"
            ),
            Self::Encrypted => f.write_str(
                "the document is encrypted and an optimized rewrite cannot be re-encrypted; \
                 decrypt it, optimize, then encrypt the result",
            ),
        }
    }
}

/// Why an optimize plan or apply failed.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum OptimizeError {
    /// The document is refused; nothing was planned.
    #[error("optimize refused: {}", join(.0))]
    Refused(Vec<Refusal>),
    /// A clean-up deletion failed; everything the apply had committed was
    /// undone.
    #[error("clean-up of object {id} failed: {reason}; nothing was changed")]
    CleanupFailed {
        /// The link, bookmark or catalog being changed.
        id: ObjId,
        /// The deletion's error.
        reason: String,
    },
    /// A discarded item could not be removed; everything the apply had
    /// committed was undone.
    #[error("discarding {item} failed: {reason}; nothing was changed")]
    DiscardFailed {
        /// The metadata item.
        item: MetadataItemId,
        /// Why it was not removed.
        reason: String,
    },
    /// A document object could not be discarded; everything the apply had
    /// committed was undone.
    #[error("discarding {object} from object {owner} failed: {reason}; nothing was changed")]
    ObjectDiscardFailed {
        /// The class.
        object: DiscardObject,
        /// The object holding it.
        owner: ObjId,
        /// Why it was not removed.
        reason: String,
    },
    /// Removing embedded fonts failed; everything the apply had committed
    /// was undone.
    #[error("unembedding fonts failed: {reason}; nothing was changed")]
    UnembedFailed {
        /// The unembed error.
        reason: String,
    },
    /// Writing a re-subset program or its fonts failed; everything the
    /// apply had committed was undone.
    #[error("re-subsetting fonts failed: {reason}; nothing was changed")]
    ResubsetFailed {
        /// The write's error.
        reason: String,
    },
    /// The session changed after the plan was made.
    #[error("object {id} changed after the optimize plan was made; plan again")]
    StalePlan {
        /// The first object found changed.
        id: ObjId,
    },
}

fn join(refusals: &[Refusal]) -> String {
    refusals
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("; ")
}

/// One object a plan rewrites.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct PlannedChange {
    /// The object.
    pub id: ObjId,
    /// Its space-audit category.
    pub category: SpaceCategory,
    /// The action applied.
    pub action: StreamAction,
    /// The filters before, in chain order (empty when unfiltered).
    pub filters_before: Vec<String>,
    /// Stored stream bytes before.
    pub before_bytes: u64,
    /// Stored stream bytes after.
    pub after_bytes: u64,
    /// Whether decoded content changes.
    pub lossy: bool,
    /// For a downsampled image: sizes, the binding placement and the
    /// settings with their sources.
    pub image: Option<ImageChange>,
    /// For a compacted content stream: decoded sizes and what changed.
    pub content: Option<ContentChange>,
}

impl PlannedChange {
    #[doc(hidden)] // workspace-internal: pdfcer-core builds these, not API
    /// A lossless change with neither an image nor a content report.
    #[must_use]
    pub const fn new(
        id: ObjId,
        category: SpaceCategory,
        action: StreamAction,
        filters_before: Vec<String>,
        before_bytes: u64,
        after_bytes: u64,
    ) -> Self {
        Self {
            id,
            category,
            action,
            filters_before,
            before_bytes,
            after_bytes,
            lossy: false,
            image: None,
            content: None,
        }
    }
}

/// Why a selected object was left as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum SkipReason {
    /// Re-encoding was not strictly smaller (never larger).
    NotSmaller {
        /// Stored bytes.
        before: u64,
        /// Bytes the re-encoding produced.
        after: u64,
    },
    /// The chain holds a filter this action cannot re-encode.
    UnsupportedFilter(String),
    /// The stream would not decode.
    Undecodable(String),
    /// An image drawn on no page: with no placement there is no resolution
    /// to measure, so it is not resampled.
    Unplaced,
    /// The result was smaller, but by less than the `min-saving` percent.
    BelowMinSaving {
        /// Stored bytes.
        before: u64,
        /// Bytes the re-encoding produced.
        after: u64,
        /// The required saving, percent.
        pct: u8,
    },
    /// An image the settings ask to rewrite that is not rewritten, and why.
    ImageUnsupported(ImageSkip),
    /// A role this action never rewrites: XMP metadata (PDF/A-1 §6.7.2
    /// forbids a `/Filter` on it), object and cross-reference streams (the
    /// writer owns them) and external-file streams.
    Protected(&'static str),
    /// Brotli under a PDF/A claim, which does not admit the filter.
    BrotliUnderPdfa,
    /// A content stream `content(...)` selects that is not rewritten.
    Content(ContentSkip),
    /// The action writes a filter needing a version above
    /// [`OptimizeSettings::compatibility`].
    AboveCompatibility {
        /// What needs it.
        what: &'static str,
        /// The version it needs.
        needs: pdfcer_model::PdfVersion,
        /// The target.
        target: pdfcer_model::PdfVersion,
    },
}

impl fmt::Display for SkipReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotSmaller { before, after } => {
                write!(f, "not smaller ({before} B -> {after} B), kept")
            }
            Self::UnsupportedFilter(name) => write!(f, "filter {name} is not re-encoded"),
            Self::Undecodable(why) => write!(f, "does not decode: {why}"),
            Self::Unplaced => {
                f.write_str("drawn on no page, so not resampled (max-pixels=N caps it)")
            }
            Self::BelowMinSaving { before, after, pct } => {
                write!(f, "saves less than {pct}% ({before} B -> {after} B), kept")
            }
            Self::ImageUnsupported(why) => write!(f, "not rewritten: {why}"),
            Self::Protected(what) => write!(f, "{what} is never rewritten"),
            Self::BrotliUnderPdfa => f.write_str("Brotli is not allowed in PDF/A, kept"),
            Self::Content(why) => write!(f, "not compacted: {why}"),
            Self::AboveCompatibility {
                what,
                needs,
                target,
            } => write!(
                f,
                "{what} needs PDF {}.{}, above the compatibility target {}.{}, kept",
                needs.major, needs.minor, target.major, target.minor
            ),
        }
    }
}

/// A selected object the plan leaves as stored, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Skipped {
    /// The object.
    pub id: ObjId,
    /// The action that was selected.
    pub action: StreamAction,
    /// Why it was not applied.
    pub reason: SkipReason,
}

impl Skipped {
    /// Workspace-internal constructor: pdfcer-core builds these; not public API.
    #[doc(hidden)] // workspace-internal: pdfcer-core builds these, not API
    #[must_use]
    pub const fn new(id: ObjId, action: StreamAction, reason: SkipReason) -> Self {
        Self { id, action, reason }
    }
}

/// What an optimize run will do, computed by performing it in memory.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct OptimizePlan {
    /// The file's size when planned.
    pub file_bytes: u64,
    /// Objects the plan rewrites, in id order.
    pub changes: Vec<PlannedChange>,
    /// Objects selected for an action and left as stored.
    pub skipped: Vec<Skipped>,
    /// Disclosures: overridden refusals and coverage limits.
    pub notes: Vec<String>,
    /// Links, bookmarks and named destinations the apply removes.
    pub cleanup: CleanupPlan,
    /// User data the apply removes, from the metadata inventory.
    pub discard: Vec<MetadataItem>,
    /// Document objects the apply removes.
    pub discard_objects: Vec<ObjectDiscard>,
    /// The embedded fonts the apply removes and the ones it refuses, each
    /// with its reason; `None` when [`OptimizeSettings::unembed`] is unset
    /// or the document is PDF/A.
    pub unembed: Option<pdfcer_fontsub::font_unembed::UnembedPlan>,
    #[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
    pub unembed_request: Option<pdfcer_fontsub::font_unembed::UnembedRequest>,
    /// The font programs the apply cuts and the fonts it leaves; `None`
    /// when [`OptimizeSettings::resubset`] is unset.
    pub resubset: Option<resubset::ResubsetPlan>,
    #[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
    pub resubset_request: Option<resubset::ResubsetFonts>,
    #[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
    pub writes: Vec<streams::Rewrite>,
    /// The settings' smoothing tolerance, for the apply to redo it with.
    #[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
    pub smooth_tolerance: f64,
    /// [`OptimizeSettings::compatibility`], for the save to hold to.
    #[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
    pub compatibility: Option<pdfcer_model::PdfVersion>,
}

impl OptimizePlan {
    #[doc(hidden)] // workspace-internal: pdfcer-core builds these, not API
    /// An empty plan for a `file_bytes`-long file.
    #[must_use]
    pub fn new(
        file_bytes: u64,
        smooth_tolerance: f64,
        compatibility: Option<pdfcer_model::PdfVersion>,
    ) -> Self {
        Self {
            file_bytes,
            changes: Vec::new(),
            skipped: Vec::new(),
            notes: Vec::new(),
            cleanup: CleanupPlan::default(),
            discard: Vec::new(),
            discard_objects: Vec::new(),
            unembed: None,
            unembed_request: None,
            resubset: None,
            resubset_request: None,
            writes: Vec::new(),
            smooth_tolerance,
            compatibility,
        }
    }
}

/// `text` as `prefix` then a number no greater than `max`.
fn numbered(text: &str, prefix: &str, max: u8) -> Option<u8> {
    text.strip_prefix(prefix)?
        .parse::<u8>()
        .ok()
        .filter(|n| *n <= max)
}

impl OptimizePlan {
    /// Stored stream bytes the changes save. The file saving also includes
    /// dictionary and cross-reference changes, which only the save measures.
    #[must_use]
    pub fn stream_saving(&self) -> u64 {
        self.changes
            .iter()
            .map(|c| c.before_bytes.saturating_sub(c.after_bytes))
            .sum()
    }

    /// The highest version an image change needs above the document's
    /// ([`ImageChange::raises_version`]); committing the plan sets the
    /// catalog's `/Version` to it. `None` when no change raises it.
    #[must_use]
    pub fn version_raise(&self) -> Option<pdfcer_model::PdfVersion> {
        let brotli = self
            .uses_brotli()
            .then_some(pdfcer_model::PdfVersion { major: 2, minor: 0 });
        self.changes
            .iter()
            .filter_map(|c| c.image.as_ref()?.raises_version)
            .chain(brotli)
            .max()
    }

    /// Whether a change writes `/BrotliDecode` (a `brotli` stream action or
    /// an image written with `encode=brotli`), so committing the plan adds
    /// the Brotli developer extension to the catalog (decision 194).
    #[must_use]
    pub fn uses_brotli(&self) -> bool {
        self.changes.iter().any(|c| {
            matches!(c.action, StreamAction::Brotli { .. })
                || c.image
                    .as_ref()
                    .is_some_and(|i| matches!(i.encoded_as, ImageEncode::Brotli { .. }))
                || c.content
                    .is_some_and(|k| matches!(k.encoded_as, StreamAction::Brotli { .. }))
        })
    }

    /// Whether the plan removes content: a clean-up, a discard or an
    /// unembedded font, as opposed to a pure size saving.
    #[must_use]
    pub fn removes_content(&self) -> bool {
        !self.cleanup.is_empty()
            || !self.discard.is_empty()
            || !self.discard_objects.is_empty()
            || self.unembed.as_ref().is_some_and(|u| !u.is_empty())
    }

    /// Font-program bytes the unembedding drops on the full rewrite the
    /// optimize save writes ([`pdfcer_fontsub::font_unembed::UnembedPlan::bytes_reclaimable`]),
    /// plus what the re-subsetting saves ([`resubset::ResubsetPlan::saving`]).
    #[must_use]
    pub fn font_saving(&self) -> u64 {
        self.unembed.as_ref().map_or(
            0,
            pdfcer_fontsub::font_unembed::UnembedPlan::bytes_reclaimable,
        ) + self
            .resubset
            .as_ref()
            .map_or(0, resubset::ResubsetPlan::saving)
    }

    /// Whether any change is lossy.
    #[must_use]
    pub fn is_lossy(&self) -> bool {
        self.changes.iter().any(|c| c.lossy)
    }
}

/// The outcome of `EditSession::save_optimized`.
///
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum OptimizedFile {
    /// The rewrite is strictly smaller; these are its bytes.
    Smaller(Vec<u8>),
    /// The rewrite is not smaller, but the plan removes content the
    /// operator asked to remove (clean-up or discard), so these bytes are
    /// written anyway: the never-larger rule covers what is only a size
    /// saving. A caller holding to the size rule alone treats this as
    /// [`Self::KeptOriginal`].
    NotSmaller {
        /// The rewrite.
        bytes: Vec<u8>,
        /// The original file's length.
        original: u64,
    },
    /// The rewrite was not smaller and removes nothing, so nothing should be
    /// written.
    KeptOriginal {
        /// The original file's length.
        original: u64,
        /// The rewrite's length.
        rewritten: u64,
    },
}

/// `bytes` if strictly shorter than `original`, or if `removes` content.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn keep_if_smaller(bytes: Vec<u8>, original: u64, removes: bool) -> OptimizedFile {
    let rewritten = bytes.len() as u64;
    if rewritten < original {
        OptimizedFile::Smaller(bytes)
    } else if removes {
        OptimizedFile::NotSmaller { bytes, original }
    } else {
        OptimizedFile::KeptOriginal {
            original,
            rewritten,
        }
    }
}
