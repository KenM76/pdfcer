//! # `text_edit` — the editable text model (READ-ONLY first slice)
//!
//! Pass 14.0 of pdfcer (`docs/decisions/014-acrobat-text-editing.md` §5.2's
//! 13.0 slice): the first, **read-only** slice of the Acrobat-style
//! in-place text-editing subsystem. It builds a reviewable
//! **Run → Line → Column → Block** hierarchy on top of Pass 4's extraction
//! ([`pdfcer_text::text_extract`]) and offers a hit-test and caret/selection
//! resolver over it — the substrate a later Pass turns into real editing.
//!
//! ## What this Pass is, and is emphatically NOT
//!
//! It is the **model + navigation** half of decision 014, and nothing
//! more. Concretely:
//!
//! - **No write.** Zero content-stream mutation happens anywhere in this
//!   module. The block model is a derived *view*; editing (the
//!   advance-preserving content-stream surgery that extends Pass 8.0's
//!   redaction machinery) is decision 014's Pass 14.1, deliberately not
//!   here.
//! - **No reflow, no formatting, no UI.** Those are later slices (14.1+)
//!   and the fast-follow ladder (`014` §5.3).
//! - **No new dependency.** Everything is a second pass over data Pass 4
//!   already produced; the one font parser (R21) and the existing crate
//!   graph are untouched.
//!
//! ## The two things it produces
//!
//! 1. **[`EditableTextModel`]** — the recognized structure of one
//!    extracted page: [`Block`]s (paragraphs), [`Line`]s, and column
//!    bands, every inference **counted** in [`BlockDiagnostics`] and the
//!    **sourced-only** [`pdfcer_text::text_extract::PageText`] always retrievable
//!    via [`EditableTextModel::sourced_view`]. This is the "fuzzy, never
//!    sneaky" contract (rule 4) made structural: the guesses are made
//!    visibly, and the honest lower bound is one call away.
//! 2. **Provenance linkage** — when the page was extracted with
//!    [`ExtractOptions::capture_provenance`](pdfcer_text::text_extract::ExtractOptions),
//!    each glyph carries a
//!    [`GlyphProvenance`](pdfcer_text::text_extract::GlyphProvenance) (its show
//!    operator's byte span + stream, governing font resource and `Tf`
//!    size, fill colour, and text/CTM matrices), reachable through
//!    [`EditableTextModel::provenance`]. That is the substrate the Pass
//!    14.1 surgery needs to locate and re-encode a run in place.
//!
//! ## Why it derives, and cites the spec for doing so
//!
//! Words, lines, paragraphs, columns and reading order **do not exist** in
//! an untagged content stream — ISO 32000-1 §14.8's sourced negative
//! results **S1–S9**, the same ones `text_extract/layout.rs` documents. An
//! editor needs those concepts anyway, so the only honest path (decision
//! 014 §4.1) is to derive them, count them, and present them as a
//! reviewable hint the operator corrects — never a silent, authoritative
//! re-layout. See [`model`]'s documentation for the full pipeline and the
//! per-stage spec citations.
//!
//! ## GUI-core separation (load-bearing)
//!
//! This crate introduces **no** GUI/windowing type: hit-testing takes and returns plain page-space coordinates and
//! indices ([`TextPosition`], [`GlyphRef`]). That is what lets the future
//! `pdfce-gui` canvas edit tool and the `pdfcer inspect --text-blocks`
//! command share exactly one recognizer (`ARCHITECTURE.md` §3).
//!
//! `pdfcer-core` re-exports this crate at `pdfcer_core::text_edit`, adding
//! `set_format` (whose decoration branch runs an edit session) and the
//! `EditSession` text verbs. No GUI or network dependency.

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

pub mod addtext;
pub(crate) mod augment_route;
pub mod block_text;
pub mod cause;
pub(crate) mod cid_augment;
pub(crate) mod cid_extend;
pub(crate) mod code_alloc;
pub(crate) mod cross_object;
pub mod decoration;
pub mod edit;
pub mod encoding;
pub mod face_ladder;
pub mod fallback;
pub(crate) mod font_extend;
mod font_usage;
pub mod format;
#[doc(hidden)] // workspace-internal: pdfcer-core's batch format verb, not API
pub mod format_plan;
pub mod forms;
mod fresh_text;
pub(crate) mod glyph_find;
pub mod literal_find;
pub mod merge;
pub mod model;
#[doc(hidden)] // workspace-internal: pdfcer-core's text-opacity verb, not API
pub mod opacity;
/// Pouring a plain-text file into as many NEW pages as it needs — the import
/// half of `export_text`. Paginates around the shipped 16.1 boxed
/// [`add_text`] rather than adding a second wrapper or a second emitter.
pub mod placetext;
pub use pdfcer_fonts::program_glyphs;
pub mod recognised_block;
pub mod reflow;
pub mod reflow_apply;
mod reflow_disclose;
pub mod reflow_fit;
mod reflow_request;
pub(crate) mod reflow_spacing;
pub(crate) mod reflow_style;
pub(crate) mod reflow_walk;
pub mod refusal_kind;
#[doc(hidden)] // workspace-internal: pdfcer-core's repertoire query, not API
pub mod repertoire;
pub(crate) mod retype;
pub mod same_program;
pub mod scan;
pub mod search;
mod session_error;
pub(crate) mod sibling;
pub(crate) mod size_span;
pub use pdfcer_fonts::subset_augment;
pub mod synth;
pub(crate) mod unicode_map;
#[doc(hidden)]
pub mod verbs;
pub mod walk_cache;
pub mod walk_deps;
pub mod workaround;

pub use addtext::{
    AddTextError, AddTextOutcome, AddTextReport, AddTextRequest, AddTextWrapPreview,
    FontProvenance, NewTextColor, NewTextFace, WrapPreviewLine, add_text, preview_wrap,
};
pub use cause::{NotFoundReason, UnsupportedCause};
pub use edit::{
    EditError, EditGlyphSource, EditOptions, EditOutcome, EditReport, EditRequest, EditTarget,
    FollowerDisposition, PreviewColour, PreviewGlyph, TextEditPreview, edit_text,
};
pub use face_ladder::{
    FaceCandidate, FaceClass, FaceLadder, FaceMatch, FaceRequest, FaceRung, ReplacementFaces,
    SkippedFace, embedding_refusal, postscript_name_matches, rank_replacement_faces,
    standard14_for, strip_subset_tag,
};
pub use fallback::{FallbackFace, FallbackSource, FallbackUse, PreviewFallback};
pub use program_glyphs::{EmbeddedGlyphs, ProgramGlyph};
pub use refusal_kind::{RefusalClass, RefusalKind};
pub use same_program::{CidFontProgram, CidProgramUse};
pub use session_error::SessionError;
pub use subset_augment::{
    AugmentRefusal, AugmentRequest, AugmentedProgram, HintingMismatch, OutlineCheck,
    ProgramAddressing, SubsetAugment, SubsetAugmenter,
};
pub use workaround::{Workaround, WorkaroundPolicy, WorkaroundUse};
// `CompositeEncoding` sits beside `InverseEncoding` deliberately: they are the
// two halves of ONE seam (`plan_edit` picks between them on `font.is_simple()`
// and both answer the same two questions — per-code values for the §9.4.4
// advance sum, and bytes for the show string). Pass 29.0 made composite fonts
// editable but left its types out of this list, so the simple-font half was
// public API and the composite half was reachable only by module path — an
// asymmetry with no reason behind it.
pub use block_text::{
    BlockEditError, BlockEditLine, BlockEditOptions, BlockEditPreview, BlockEditReport, BlockHit,
};
pub use encoding::{
    CharEncoding, CompositeEncodeResult, CompositeEncoding, EncodeResult, InverseEncoding,
    RInvTrigger, Refusal, faces_clause, std14_faces_covering,
};
pub use format::{
    FillModel, FontAcceptance, FontPreflight, FontResourceEntry, FontSelector, FontSibling,
    FormatError, FormatOptions, FormatOutcome, FormatReport, FormatRequest, MetricSpec, NewFill,
    PassedOver, RunRepertoire, SUBSCRIPT, SUPERSCRIPT, ScriptMetrics, ScriptPosition, Std14Entry,
    Std14Presence, StyleLadder, StyleOutcome, StyleResolution, StyleRung, StyleTarget,
    TextRenderMode, set_format_undecorated,
};
pub use format_plan::{FormatBatch, FormatBatchError};
pub use forms::{
    FormRef, FormScan, InvocationSet, InvocationSite, MAX_FORM_DEPTH, ResourceTier,
    form_objects_on_page, invocation_set, scan_page_forms,
};
pub use merge::{MergeFit, MergeOptions, MergeReport, MergeSeparator};
pub use model::{
    Block, BlockDiagnostics, BlockKind, BlockRecognitionOptions, CellRegion, EditableTextModel,
    GlyphRef, Line, LineEnd, LineEndSource, LineMarks, TextPosition, detect_cell_regions,
};
pub use placetext::{
    DEFAULT_MARGIN_PT, PageTemplate, PlaceTextError, PlaceTextReport, Unmappable, blank_document,
};
pub use recognised_block::{
    RecognisedBlockEditPreview, RecognisedBlockEditReport, RecognisedBlockHit, RecognisedWord,
    WordFit,
};
pub use reflow::{
    AlignmentSource, BlockAlignment, DetectedAlignment, LineBreaks, PageOverflow,
    ReflowDiagnostics, ReflowEngine, ReflowError, ReflowLine, ReflowPreview, ReflowRequest,
    reflow_recognition_options,
};
pub use reflow_apply::{
    ReflowApplyError, ReflowApplyReport, ReflowDecline, ReflowOutcome, apply_reflow,
};
pub use reflow_fit::CellOverflow;
pub use synth::{
    BOLD_STROKE_RATIO, OBLIQUE_TAN, StyleSynthesis, SynthesisOffer, SynthesisPath,
    bold_stroke_width, detect as detect_style_synthesis,
};

/// A Format colour ([`NewFill`]) in the device space it
/// names. A missing component reads as 0.
impl From<&NewFill> for pdfcer_forms::annot_author::Color {
    fn from(fill: &NewFill) -> Self {
        let c = |i: usize| fill.components.get(i).copied().unwrap_or(0.0);
        match fill.model {
            FillModel::Gray => Self::Gray(c(0)),
            FillModel::Rgb => Self::Rgb(c(0), c(1), c(2)),
            FillModel::Cmyk => Self::Cmyk(c(0), c(1), c(2), c(3)),
        }
    }
}
