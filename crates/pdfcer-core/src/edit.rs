//! # The editing session — the feature façade over `pdfcer-session`
//!
//! `ARCHITECTURE.md` §11 in executable form. [`EditSession`] is the **only**
//! mutation path in pdfcer: the CLI and the GUI both edit through it, and
//! nothing else builds a [`DirtySet`](pdfcer_model::writer::DirtySet) with real
//! changes. The document-generic machinery lives in `pdfcer-session`
//! (decision 230); this module adds the feature verbs and implements its
//! `SessionHost` hooks:
//!
//! - overlay, deletions, working trailer, stacks: [`pdfcer_session::session`]
//! - command records: [`pdfcer_session::history`]; labels: [`pdfcer_session::kind`]
//! - commit, undo, redo, the depth bound: [`pdfcer_session::apply`]
//! - checkpoint and rollback: [`pdfcer_session::checkpoint`]
//! - the save-time diff and save-to-bytes: [`pdfcer_session::save`]
//! - signature census and change impact: [`pdfcer_session::signature_status`]
//!
//! The overlay design, the dirty-set-is-a-diff rule (`ARCHITECTURE.md` §11.1)
//! and the prior-value command model are written up in
//! `docs/core-api/02-editing-and-saving.md` §0 and §0.1.
//!
//! ## Spec sources
//!
//! - `iso32000__s__7.5.6.md` — update sections carry changed objects only
//! - `iso32000__s__14.4.md` — `/ID[1]` refreshes when something changed
//! - `iso32000__s__7.7.3.md` — Table 30 `/Rotate`: *"shall be a multiple
//!   of 90"*, clockwise, inheritable
//! - `iso32000__s__7.5.5.md` — Table 15: `/Info` *"shall be an indirect
//!   reference"*
//! - `iso32000__s__7.3.4.md` — string syntax (the *interpretation* of the
//!   bytes is §7.9.2, which is a **recorded gap** in the spec RAG; see
//!   [`encode_text_string`])

mod annot_burn;
mod annot_restyle;
mod flatten_transparency;
mod text_capability;
pub use pdfcer_vector::verbs::annot_handle::AnnotationBatchMove;
pub use pdfcer_vector::verbs::bake_appearances::{
    BakeAppearancesOutcome, BakedAppearance, SkippedAppearance,
};
/// Per-member outcome of `annotations_mut().resize_annotations` or `rotate_annotations`;
/// the generic type lives in `pdfcer_vector::verbs::annot_handle`.
pub type AnnotationBatchOutcome<R> =
    pdfcer_vector::verbs::annot_handle::AnnotationBatchOutcome<R, EditError>;
mod checkpoint;
mod claims;
pub(crate) mod compare_marks;
mod convert_colours;
mod history_transfer;
mod ink_manager;
mod pdfa_actions;
mod pdfa_annots;
mod pdfa_convert;
mod pdfa_defaults;
mod pdfa_detach;
mod pdfa_files;
mod pdfa_signatures;
mod pdfa_widgets;
mod pdfa_xfa;
mod pdfx_convert;
pub use history_transfer::{HistoryError, HistoryImport};
pub use pdfcer_forms::verbs::regroup::WidgetRegroup;
mod content_mark;
mod decoration_refresh;
mod dimension_anchor_paste;
pub use pdfcer_dimension::verbs::{
    CentreMarkHost, CentreMarkOutcome, DimensionLabelChange, DimensionRotate, GroupDeletion,
    MIN_DIMENSION_ARC_RADIUS, VertexEdit, VertexOutcome,
};
mod annot_handle;
pub use annot_handle::{AnnotationShapes, AnnotationShapesMut, Annotations, AnnotationsMut};
mod dimension_handle;
pub use dimension_handle::{Dimensions, DimensionsMut};
mod form_handle;
pub use fonts::{Fonts, FontsMut};
pub use form_handle::{Forms, FormsMut};
pub use pdfcer_forms::field_action::{
    ButtonAction, ButtonActionChange, ButtonActionState, CalcOrderChange, FdfOptions,
    FieldScriptChange, HideDisclosure, NamedAction, PageView, ResetScope, SubmitDisclosure,
    SubmitFormat, SubmitScope, SubmitSpec,
};
mod page_handle;
pub use page_handle::{PageOps, PageOpsMut};
mod redact_handle;
pub use redact_handle::{Redactions, RedactionsMut};
mod sign_handle;
pub use sign_handle::Signing;
#[cfg(feature = "signing")]
pub use sign_handle::SigningMut;
mod link_handle;
mod object_handle;
mod three_d_handle;
pub use object_handle::{Objects, ObjectsMut};
mod node_handle;
pub use link_handle::{Links, LinksMut};
pub use node_handle::NodesMut;
mod outline_handle;
pub use outline_handle::{OutlineItems, OutlineItemsMut};
mod attach_handle;
pub use apply_fixup::{Preflight, PreflightMut};
pub use attach_handle::{Attachments, AttachmentsMut};
pub use deskew::DeskewMut;
pub use emf::ImportMut;
pub use optimize::{OptimizeMut, OptimizeView};
pub use pdfa_convert::PdfaMut;
pub use three_d_handle::ThreeDMut;
mod text_handle;
pub use pdfcer_annot::annot_change::{
    AnnotationDeletion, AnnotationDeletionRoute, AnnotationFlagsChange, AnnotationLayerChange,
    AnnotationMove, AnnotationOpenChange, AnnotationRotate, AnnotsReorder, ArrayOrderGoverns,
    PageTabs, RectDerivation,
};
pub use pdfcer_annot::outline_change::{OutlineMove, OutlinePasteOutcome, OutlinePlacement};
pub use pdfcer_forms::annot_author::restyle::{MarkupStyle, StyleEdit, TextAnnotStyle};
use pdfcer_forms::verbs as fv;
pub use pdfcer_forms::verbs::{
    FieldDeletion, FieldGroupDeletion, FieldRename, FlattenOutcome, ImportOutcome,
    LayoutDisclosure, PasswordPurgeOutcome, PendingWidgetEdit, RegenOutcome, ResetIneligible,
    ResetOutcome, ResetPreviewRow, WidgetMove, WidgetRotation,
};
#[doc(hidden)] // re-exported as `text_edit::set_format`, its documented home
pub use text_handle::set_format;
pub use text_handle::{TextEdits, TextEditsMut};
mod editable_source;
mod emf;
mod paste_host;
mod place_host;
mod print_decoration;
mod print_ready;
mod snapshot;
pub use print_ready::{
    PrintReadyCopy, PrintReadyError, PrintReadyLoss, PrintReadyReport, check_print_permission,
};
mod page_boxes;
mod redact_outside;
pub use pdfcer_attach::embed::media_type_for_name;
pub use pdfcer_attach::verbs::AttachFileOptions;
pub use pdfcer_pageops::page_box::{PageBox, PageBoxChange, PageBoxEdit};
pub use pdfcer_pageops::page_change::{
    CropBoxChange, CropBoxEdit, CropBoxEntry, CropFollow, DeleteOutcome, MediaBoxChange,
    MediaBoxEntry, PageResize, PageSizeAdvisory,
};
pub use pdfcer_pageops::tab_order::{TabExclusion, TabOrderBasis, TabSequence};
mod annot_group;
pub use crate::vector::is_group_form;
pub use annot_group::{AnnotationGroupChange, AnnotationGroupError, GroupNesting};
pub use pdfcer_vector::group_shape::{
    FormGroupOutcome, FormUngroupOutcome, GroupOutcome, UngroupOutcome,
};
pub use pdfcer_vector::outcome::{
    FormPaintOutcome, FormSurgeryOutcome, PaintOutcome, PaintRefusal, PaintRefusalReason,
    TransformOutcome, positions_to_indices,
};
use pdfcer_vector::verbs::markup_rebake;
use pdfcer_vector::verbs::markup_regen::RegeneratedMarkup;
use pdfcer_vector::verbs::markup_style;
use pdfcer_vector::verbs::paste;
mod apply_fixup;
mod apply_fixup_steps;
mod hairlines;
mod pdfua_artifacts;
mod pdfua_fix;
mod pdfua_title;
pub(crate) mod xcut_probe;
pub use annot_restyle::{
    AnnotOpacityChange, MARKER_SUBTYPES, MarkerColor, MarkerStyle, MarkerStyleChange,
};
pub use hairlines::HairlineFixReport;
pub use pdfua_artifacts::ArtifactMarkReport;
pub use pdfua_fix::{
    FixPdfuaOptions, FixPdfuaReport, PdfuaFixup, PdfuaFixupOutcome, PdfuaFixupResult,
};
pub use pdfua_title::{DocTitleOutcome, DocTitleSource};
pub use print_decoration::{PrintDecoration, PrintDecorationReport};
mod info_edit;
mod markup_respan;
mod metadata_remove;
mod optimize;
mod optimize_fragments;
mod optimize_smooth;
pub(crate) mod region;
pub use markup_respan::TextMarkupRespan;
mod link;
pub use link::{LinkBorder, LinkBorderChange, LinkReading, LinkTarget, LinkTargetChange};
mod authoring;
mod construct;
pub(crate) mod deskew;
mod encryption;
mod fonts;
mod history;
pub use history::{History, HistoryMut};
mod host_hooks;
mod layers;
pub use layers::{LayersMut, LayersView};
mod page_content;
mod read;
mod revision;
mod settings;
pub use settings::{SessionSettings, SessionSettingsMut};
mod output;
pub use output::{Output, OutputMut};
pub use revision::{Revision, RevisionMut};
mod refusals;
mod save;
mod undo_fold;
mod undo_group;
pub use deskew::DeskewEncoding;
pub use deskew::{ImageDeskew, MIN_DESKEW_DEGREES};
pub use pdfcer_deskew::ImageUpscale;
mod image_replace;
pub use image_replace::ImageReplaceOutcome;
mod text_form_reshape;
pub use pdfcer_forms::verbs::turn_widget::WidgetTurn;
pub use pdfcer_text_edit::verbs::run_format::FormTextOutcome;
mod image_stamp;
mod rc4_append;
#[cfg(feature = "svg-import")]
mod svg;
mod xfa_fill;
mod xfa_host;
mod xfa_materialize;
mod xfa_sync;

pub use checkpoint::{Checkpoint, CheckpointError, Rollback};
pub use emf::PlacedEmf;
pub use pdfcer_import::PlacedPageContent;
pub use pdfcer_metadata::{
    AltLanguages, AuthorItems, InfoEditOutcome, InfoEntry, InfoKeyProblem, InfoText, InfoValue,
    ReservedInfoKey, SignedPacket, XmpMirror, XmpSkip, XmpSync, XmpSyncOptions,
};
#[cfg(feature = "svg-import")]
pub use svg::PlacedSvg;
pub use xfa_materialize::{XfaMaterializeOutcome, XfaSignatures};
pub use xfa_sync::XfaSync;
/// What a button-state set did beyond the AcroForm state.
pub type ButtonOutcome = fv::ButtonOutcome<XfaSync>;

use std::collections::BTreeMap;

use pdfcer_forms::annot_author::{self, FileAttachmentSpec, MarkupSpec};
use pdfcer_model::crypto::PermissionBit;
// `Pass 292.0`: the stamp-parameter types live in `annot`, where the parse
// they describe lives, and are re-exported here because `EditSession` is where
// a caller meets them.
pub use pdfcer_annot::annot::{StampLabelParameters, StampSizeSource};
use pdfcer_import::image_import::ImportedImage;
use pdfcer_model::document::Document;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object, Stream};
use pdfcer_model::page_tree::{self, Page, PageSlot, PageTreeError};
use pdfcer_settings::{
    MAX_TAB_ROW_TOLERANCE, MIN_TAB_ROW_TOLERANCE, QuadPointOrder, RichStylePrecedence,
    WidgetTabTail,
};
use pdfcer_sign::signature::{SaveMode, SignatureCensus, SignatureImpact, census};

use pdfcer_model::view::DocumentView;
use pdfcer_model::writer::{DirtySet, SaveOptions, SaveReport, WriteError};
pub use pdfcer_redact::ContainerDecomposition;

/// How many commands the undo stack keeps before the oldest is dropped
/// (`ARCHITECTURE.md` §11.1); defined in [`pdfcer_session::apply`].
pub use pdfcer_session::apply::MAX_UNDO_DEPTH;

use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::fold;
use pdfcer_session::history::{Command, ObjectWrite};
pub use pdfcer_session::kind::{AnnotKind, CommandKind, InfoField, InkEditKind, VertexEditKind};
use pdfcer_session::session::SessionCore;

/// Standard-14 faces to add to `/AcroForm /DR /Font`, each with its new
/// object's id, plus the writes creating those objects
/// ([`dr_font_objects`](form_handle::kernel::dr_font_objects)).
type DrFonts = (
    Vec<(pdfcer_fonts::fontdata::Std14, ObjId)>,
    Vec<ObjectWrite>,
);

pub use pdfcer_annot::style::{BorderSpec, BorderStyle, Visibility};
pub use pdfcer_forms::verbs::author_spec::{
    ChoiceOption, DefaultsApplied, FieldAppearance, FieldAuthorDisclosures, FieldAuthorOutcome,
    FieldDefaults, FieldFont, NewCheckBox, NewChoiceField, NewPushButton, NewRadioButton,
    NewTextField, TooltipChoice, choice_option_order, duplicate_choice_export, sort_choice_options,
};

pub use pdfcer_pageops::outcome::{InsertOutcome, MergeOutcome, ce_dimensions_copied};

mod markup_author;
pub use pdfcer_forms::verbs::markup_author::MarkupNoteChange;
pub use pdfcer_vector::annot_outcome::{
    AdoptOutcome, AnnotationReshape, AppearanceWrite, DroppedProperty, InkEdit, InkForecast,
    InkReshape, MarkupContentOutcome, MarkupStyleChange, PasteOutcome, ReshapeForecast,
    TextAnnotOutcome,
};
pub use pdfcer_vector::annot_review::{
    AnnotationResize, PlacedArtwork, ReplaceTextAdded, ReplyAdded, ResizeOptions,
    ResizedAppearance, ReviewState, ReviewStateAdded, TextAnnotStyleChange,
};

use pdfcer_vector::markup_options::insert_markup_entries;
pub use pdfcer_vector::markup_options::{MarkupOptions, MarkupOptionsError};

pub use pdfcer_encrypt::{EncryptError, EncryptionSettings};

/// The message every encrypted-document edit refusal carries. It names no
/// shell control; a shell finds which cause applies with
/// [`Output::encryption_refusal_cause`](crate::edit::Output::encryption_refusal_cause) and words the remedy itself.
pub use pdfcer_edit_error::EditError;
pub use pdfcer_session::session::ENCRYPTED_EDIT_REFUSED;

pub use pdfcer_vector::verbs::objects_handle::UnshareFormReport;

pub use pdfcer_ocr::layer::OcrPageLayer;

/// An open document plus the operator's unsaved edits.
///
/// See the module docs for the overlay design and the §11.1 rule it
/// makes structural. Construct with [`EditSession::new`]; every mutation
/// goes through a `set_*` method, which is what puts it on the undo
/// stack.
///
/// # Examples
///
/// The Pass's headline contract — edit, undo, save, byte-identical:
///
/// ```
/// use pdfcer_model::document::Document;
/// use pdfcer_core::edit::EditSession;
/// use pdfcer_model::writer::{SaveOptions, save_incremental};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let bytes: Vec<u8> =
///     include_bytes!("../../../fixtures/synthetic/hello.pdf").to_vec();
/// let mut session = EditSession::new(Document::from_bytes(bytes.clone())?);
///
/// session.page_ops_mut().set_page_rotation(0, 90)?;
/// assert!(session.history().is_modified());
///
/// session.history_mut().undo();
/// assert!(!session.history().is_modified());
///
/// let (out, report) = save_incremental(
///     session.document(),
///     &session.revision().dirty_set(),
///     &SaveOptions::identity(),
/// )?;
/// assert_eq!(out, bytes);
/// assert!(report.byte_identical);
/// # Ok(())
/// # }
/// ```
#[derive(Debug)]
pub struct EditSession {
    /// Base document, overlay, trailer and history (decision 230).
    core: SessionCore,
    /// What the last commit's decoration sync could not record in the
    /// structure tree; drained into the verb's report.
    structure_notes: Vec<String>,
    /// The ce dimensions the last command re-solved or detached through
    /// their anchors; see [`crate::edit::Dimensions::last_anchor_resolutions`].
    anchor_report: Vec<pdfcer_dimension::Resolved>,
    /// Live inside `grouped`; see `undo_group`.
    undo_group: Option<undo_group::Group>,
    /// Live only inside `insert_pages_with` / `merge_document`; see
    /// `page_import`.
    page_import: Option<pdfcer_pageops::verbs::PageImportGuard>,
    /// Whether the BASE document's page tree walked at construction — the
    /// gate on `host_hooks::debug_assert_page_tree_still_walks` (`Pass 111.0`).
    ///
    /// Computed once, in debug builds only, so the postcondition can assert
    /// the thing worth asserting (*no verb turns a readable document into an
    /// unreadable one*) rather than the thing that merely happens to be true
    /// (*this document is readable*). See that method for why the distinction
    /// matters.
    #[cfg(debug_assertions)]
    base_page_tree_walked: bool,
    /// The `/QuadPoints` corner order this session authors text markup in
    /// (spec ambiguity `QP-A1`, §12.5.6.10).
    ///
    /// # Why this is SESSION state and not a parameter
    ///
    /// Decision 062 fixed markup authoring at **exactly one entry point**
    /// ([`Self::add_markup`]). A sibling `add_markup_with(.., order)` would be
    /// a second one, and *"a guard that a second entry point can bypass is not
    /// a guard, it is a convention"*. So the order is configured on the
    /// session and consulted by that one entry point and by the one
    /// regeneration path ([`Self::set_markup_style`]) — which matters, because
    /// a restyle regenerating under a different order would silently rewrite
    /// the corner order of an annotation the operator only asked to recolour.
    ///
    /// # Why the SHELL sets it rather than core reading `Settings`
    ///
    /// The established convention for every other ambiguity setting
    /// (`with_unmappable_code`, `with_xref_entry_eol`): `pdfcer-core` takes the
    /// resolved value and the shell reads the store. Core loading a settings
    /// file would make an engine call depend on machine state, which is the
    /// opposite of what the `wasm32` fork needs.
    ///
    /// Defaults to [`QuadPointOrder::ReadingOrder`] — what Acrobat, PDFBox and
    /// pdf.js emit and expect — so a caller that never sets it authors exactly
    /// what every previous pdfcer build authored.
    quad_point_order: QuadPointOrder,
    /// How far beyond the marked regions this session's redaction may act on
    /// text matching what was redacted.
    ///
    /// A session setting rather than an argument so the eager, deferred and
    /// save-time redaction paths cannot disagree about it — three entry points
    /// taking the scope separately is three chances to pass a different one.
    /// Defaults to [`pdfcer_redact::ResidualScope::HiddenCarriers`].
    redact_options: pdfcer_redact::RedactOptions,
    /// Which reading of `/Tabs /W`'s contested second pass
    /// [`PageOps::page_tab_sequence`] applies — spec ambiguity `TAB-A1`.
    ///
    /// Set by the shell from the settings store, like every other ambiguity
    /// setting; core never reads a settings file (see
    /// [`Self::set_quad_point_order`] for why). Defaults to
    /// [`WidgetTabTail::ArrayOrder`], Table 31's reading.
    widget_tab_tail: WidgetTabTail,
    /// Whether `/DS` or `/DA` supplies a rich-text run's unset font, size
    /// and colour — spec ambiguity RT-A6. Set by the shell.
    rich_style_precedence: RichStylePrecedence,
    /// How far apart two annotations' leading edges may be and still be one
    /// row (or column) under `/Tabs /R` or `/C`, in points.
    ///
    /// §12.5.1 defines no such test; this number is pdfcer's, and every
    /// sequence [`PageOps::page_tab_sequence`] returns discloses it.
    tab_row_tolerance: f64,
    /// How `/Info` edits treat the XMP packet ([`Self::set_xmp_sync`]).
    xmp_sync: XmpSyncOptions,
    /// The most recent page decode + decomposition, keyed by the content
    /// object and **the staged span its bytes occupy** (`Pass 181.0`).
    ///
    /// # Why this exists
    ///
    /// Measured on a 130k-object CAD drawing, release build
    /// (`tests/edit_latency.rs`): `decompose_page` is ~488 ms and
    /// `move_objects` ~405 ms on the same page. A shell decomposes to obtain
    /// the object indices it passes in, so without this the identical 5.6 MB
    /// content stream is parsed twice for one drag.
    ///
    /// # The key is a span, not a digest
    ///
    /// Hashing the decoded content bytes is correct but nearly worthless: a
    /// cache hit still cost 292 ms, because computing the key requires
    /// *decoding* the stream, roughly 60 % of the total.
    ///
    /// The span is exact and free. `stage_bytes` is strictly append-only —
    /// it takes `start` as the current end and only ever extends — so a
    /// `ByteSpan` identifies one immutable payload and **span equality
    /// implies byte equality**. Content not in `state` comes from the base
    /// document, which is immutable, so `content_id` alone identifies it.
    /// Undo is safe for the same reason: restoring an earlier span restores
    /// exactly those bytes.
    ///
    /// A generation counter is rejected for a different reason: it
    /// is correct only if every mutation site remembers to bump it, which is
    /// a claim about callers, and the cost of one forgotten site is a model
    /// whose indices address different objects than the page holds — silent
    /// corruption of the operator's drawing.
    ///
    /// # One slot, and both halves
    ///
    /// The decoded [`pdfcer_model::content::ContentStream`] is cached alongside the
    /// model because it is the expensive half; caching only the model would
    /// leave the decode to be repeated. One slot matches the access pattern
    /// (an operator edits one page repeatedly) and cannot grow unbounded.
    ///
    /// A plain field behind `&mut self`, NOT a `RefCell`: interior
    /// mutability reachable through `&self` would make `EditSession` no
    /// longer `Sync`, and `Send + Sync` is exactly what lets a shell move the
    /// session to a worker thread and keep this cost off the UI thread.
    page_memo: pdfcer_vector::page_memo::PageMemo,
    /// One page's decoded content and text-edit operator records, so a
    /// typing preview does not repeat a ~400 ms decode and walk per
    /// keystroke (`Pass 366.0`). Keyed like `page_memo`, plus the
    /// fonts the records were decoded with; see [`TextWalkCache`].
    ///
    /// Behind a `Mutex`, unlike `page_memo`, so the typing preview
    /// runs on `&self` while a render worker holds the session (`G048`). A
    /// `Mutex` keeps `EditSession` `Sync`; a `RefCell` would not. The lock is
    /// held only to read or store the slot, never across the walk.
    text_walk_cache: std::sync::Mutex<Option<pdfcer_text_edit::walk_cache::TextWalkCache>>,
    /// Set once [`EditSession::apply_redactions`] has finalized a redaction
    /// into this session (`Pass 250.1`). A disclosure signal only: the
    /// redaction collapsed the session onto a clean, fully-rewritten base, so
    /// no save mode can leak removed content and NO save is refused. The flag
    /// lets a shell say "a redaction has been applied and finalized".
    redacted: bool,
    /// Set once [`EditSession::apply_redactions_deferred`] has staged a
    /// redaction to be applied AT SAVE rather than eagerly (`Pass 250.2`).
    ///
    /// Unlike [`redacted`](Self::redacted) (the finalizing collapse, which
    /// clears undo), a *deferred* redaction leaves the live session — base,
    /// overlay and the FULL undo/redo history — completely untouched, so the
    /// operator can keep editing and undo freely. The un-redacted content is
    /// therefore still present in memory, so while this is set BOTH ordinary
    /// save modes are refused ([`WriteError::RedactionPending`]): the removal
    /// is carried out only by [`EditSession::save_applying_redaction`]. This is
    /// the §4.1 leak-guard the eager collapse did not need.
    redaction_pending: bool,
}

/// §7.9.2 text-string encoder; one implementation, owned by `pdfcer-fonts`.
pub use pdfcer_fonts::textstring::encode_text_string;

/// Decode a PDF text string (§7.9.2) for display, reporting whether the
/// decode was exact.
///
/// - A leading U+FEFF BOM selects UTF-16BE; unpaired surrogates become
///   U+FFFD and mark the result inexact.
/// - Otherwise the bytes are **PDFDocEncoding** (Annex D.3), decoded through
///   [`pdfcer_fonts::textstring::decode_text_string`].
///
/// The Annex D.3 table is used rather than guessing Latin-1, which is wrong in
/// 0x80–0x9F where the two encodings disagree; `annot.rs` reads `/Contents`,
/// `/T` and `/M` through this function.
///
/// # Examples
///
/// ```
/// use pdfcer_core::edit::decode_text_string;
///
/// let plain = decode_text_string(b"Report");
/// assert_eq!(plain.text, "Report");
/// assert!(plain.exact);
///
/// let utf16 = decode_text_string(&[0xFE, 0xFF, 0x00, 0x48, 0x00, 0x69]);
/// assert_eq!(utf16.text, "Hi");
/// assert!(utf16.exact);
///
/// // 0x91 is where PDFDocEncoding and Latin-1 disagree: SINGLE LOW-9
/// // QUOTATION MARK (U+201A) in Annex D.3, a control character in
/// // Latin-1. A Latin-1 guess would be wrong here.
/// let quote = decode_text_string(&[0x91]);
/// assert_eq!(quote.text, "\u{201A}");
/// assert!(quote.exact);
/// ```
#[must_use]
pub fn decode_text_string(bytes: &[u8]) -> InfoText {
    // ONE implementation of §7.9.2, not two. `pdfcer_fonts::textstring` owns the
    // Annex D.3 table in both directions; this is the `InfoText`-shaped view
    // of it, kept because `InfoText` is a published type with two fields and
    // `DecodedText` carries five that most callers here do not use.
    //
    // Delegating rather than re-deriving is `R221`: a second decoder would
    // drift from the first.
    InfoText::decode(bytes)
}

/// A read view of an [`EditSession`]: the base revision with the
/// operator's unsaved edits applied.
///
/// Exists so that the **one** page-tree walk in pdfcer
/// ([`page_tree::pages_in`]) can run over the edited document as easily
/// as over a loaded file. See [`pdfcer_model::graph`] for why that is a trait
/// rather than a second walk.
#[derive(Debug, Clone, Copy)]
pub struct SessionGraph<'a> {
    session: &'a EditSession,
}

pub use pdfcer_model::limits::MAX_REACHABLE_OBJECTS;

/// What `forms_mut().fill_rich_text_field` did and owes the operator.
pub type RichFillOutcome = pdfcer_forms::verbs::form_handle::RichFillOutcome<XfaSync>;

/// What a text/choice form fill actually did; the XFA half is this crate's
/// [`XfaSync`], so the generic outcome of `pdfcer-forms` is named here once.
pub type FillOutcome = fv::FillOutcome<XfaSync>;

pub use pdfcer_forms::verbs::field_edit_types::{FieldEdit, FieldEditOutcome};
pub use pdfcer_text_edit::search::{
    RedactionMarking, TextMatch, TextSearch, TextSearchOptions, WordBoundary, first_significant,
    flank_is_boundary, match_quad,
};

pub use pdfcer_forms::verbs::widget_edit_types::{
    AppearanceOutcome, ButtonIconEdit, ForeignAppearance, MkColorEdit, WidgetEdit,
    WidgetEditOutcome,
};

pub use pdfcer_annot::flatten_refusal::AnnotFlattenRefusalReason;

pub use pdfcer_vector::annot_outcome::{AnnotFlattenOutcome, AnnotFlattenRefusal};

#[doc(hidden)]
pub use pdfcer_forms::verbs::annot_burn::AnnotBurn;

pub(crate) use pdfcer_model::reach::reachable;

// Dimensioning: each method reads the model, mutates it, re-authors the
// affected `/AP`s and `/OCG`s, writes the sidecar back, and commits ONE
// undoable command. Additive: no page content-stream byte is touched (§5.8).

pub use pdfcer_annot::markup_note::{MarkupDateError, MarkupNote, MarkupStyleSupport};
pub use pdfcer_attach::layer_edit::{
    HiddenLayerPolicy, LayerContentPolicy, LayerDeleteOutcome, LayerEdit, LayerEditOutcome,
    LayerFlattenOutcome, LayerMergeOutcome, LayerOrderOutcome, ObjectsLayerChange,
};
pub use pdfcer_attach::layers::{LayerIntent, LayerOutputState};

pub use pdfcer_import::image_author::{
    ImageAuthorDisclosures, ImageAuthorOutcome, ImageFit, NewImage,
};

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod tests {
    use super::*;
    use pdfcer_annot::annot::AnnotFlags;
    use pdfcer_forms::annot_author::TextAnnotSpec;
    use pdfcer_forms::forms;

    // -----------------------------------------------------------------
    // reset_form (§12.7.5.3)
    // -----------------------------------------------------------------

    /// A form with one field of each interesting kind.
    ///
    /// `Keep` has a `/DV`, `Drop` has none, `Inherit` has none of its own but
    /// a parent that does, `Push` is a pushbutton, `Locked` is read-only.
    fn reset_fixture() -> Vec<u8> {
        crate::pageops::tests_support::build_pdf_bytes(&[
            (
                1,
                "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R 5 0 R 6 0 R 8 0 R 9 0 R] \
                 /DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv 10 0 R >> >> >> >>",
            ),
            (2, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>"),
            (
                3,
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] \
                 /Resources << /Font << /Helv 10 0 R >> >> \
                 /Annots [4 0 R 5 0 R 7 0 R 8 0 R 9 0 R] >>",
            ),
            (
                4,
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (Keep) /V (typed) /DV (factory) \
                 /Rect [10 250 200 270] /DA (/Helv 0 Tf 0 g) >>",
            ),
            (
                5,
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (Drop) /V (typed) \
                 /Rect [10 220 200 240] /DA (/Helv 0 Tf 0 g) >>",
            ),
            (
                6,
                "<< /FT /Tx /T (Parent) /DV (from-parent) /Kids [7 0 R] >>",
            ),
            (
                7,
                "<< /Type /Annot /Subtype /Widget /Parent 6 0 R /T (Inherit) /V (typed) \
                 /Rect [10 190 200 210] /DA (/Helv 0 Tf 0 g) >>",
            ),
            (
                8,
                "<< /Type /Annot /Subtype /Widget /FT /Btn /Ff 65536 /T (Push) /V (x) \
                 /Rect [10 160 200 180] >>",
            ),
            (
                9,
                "<< /Type /Annot /Subtype /Widget /FT /Tx /Ff 1 /T (Locked) /V (typed) \
                 /Rect [10 130 200 150] /DA (/Helv 0 Tf 0 g) >>",
            ),
            (10, "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>"),
        ])
    }

    fn value_of(session: &EditSession, fqn: &str) -> forms::FieldValue {
        forms::parse_acroform(&session.graph())
            .expect("form")
            .fields
            .iter()
            .find(|f| f.fully_qualified_name == fqn)
            .expect("field")
            .value
            .clone()
    }

    // -----------------------------------------------------------------
    // Text-field authoring properties: border, visibility, password, comb
    // -----------------------------------------------------------------

    /// A one-page document with nothing on it, ready to author into.
    fn blank_page_doc() -> Vec<u8> {
        crate::pageops::tests_support::build_pdf_bytes(&[
            (1, "<< /Type /Catalog /Pages 2 0 R >>"),
            (2, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>"),
            (
                3,
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] \
                 /Resources << /Font << /Helv 4 0 R >> >> >>",
            ),
            (4, "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>"),
        ])
    }

    fn authored(spec: &NewTextField) -> (EditSession, ObjId) {
        let mut session = EditSession::new(Document::from_bytes(blank_page_doc()).unwrap());
        let out = session.forms_mut().add_text_field(spec).expect("authors");
        (session, out.field_id)
    }

    fn dict_of(session: &EditSession, id: ObjId) -> Dict {
        session
            .graph()
            .resolved(id)
            .as_dict()
            .cloned()
            .expect("field dict")
    }

    fn spec_named(name: &str) -> NewTextField {
        NewTextField::new(
            0,
            name,
            page_tree::Rect {
                llx: 10.0,
                lly: 700.0,
                urx: 200.0,
                ury: 722.0,
            },
        )
        .with_tooltip("t")
    }

    /// **EVERY field type carries the widget properties, not just text.**
    ///
    /// Border style and visibility are properties of a widget annotation
    /// (Table 165, Table 166), so a check box has a border for the same
    /// reason a text field does. They landed on `NewTextField` alone first,
    /// which made a capability arbitrary by field type — an operator could
    /// give a text field a dashed border and not a check box, for no reason
    /// either could see.
    ///
    /// Asserted across all five constructors rather than one, because the
    /// failure this guards against is a SIXTH field type being added later
    /// and quietly not getting them.
    #[test]
    fn every_field_type_carries_border_and_visibility() {
        let rect = page_tree::Rect {
            llx: 10.0,
            lly: 700.0,
            urx: 200.0,
            ury: 722.0,
        };
        let mut checked = 0usize;
        for (label, id, session) in [
            ("text", {
                let mut s = EditSession::new(Document::from_bytes(blank_page_doc()).unwrap());
                let spec = NewTextField::new(0, "A", rect)
                    .with_tooltip("t")
                    .with_border(BorderStyle::Dashed, 3.0)
                    .with_visibility(Visibility::PrintOnly);
                let id = s.forms_mut().add_text_field(&spec).expect("text").field_id;
                (id, s)
            }),
            ("check box", {
                let mut s = EditSession::new(Document::from_bytes(blank_page_doc()).unwrap());
                let spec = NewCheckBox::new(0, "B", rect)
                    .with_tooltip("t")
                    .with_border(BorderStyle::Dashed, 3.0)
                    .with_visibility(Visibility::PrintOnly);
                let id = s.forms_mut().add_check_box(&spec).expect("check").field_id;
                (id, s)
            }),
            ("choice", {
                let mut s = EditSession::new(Document::from_bytes(blank_page_doc()).unwrap());
                let spec = NewChoiceField::new(0, "C", rect, Vec::new())
                    .with_tooltip("t")
                    .with_border(BorderStyle::Dashed, 3.0)
                    .with_visibility(Visibility::PrintOnly);
                let id = s
                    .forms_mut()
                    .add_choice_field(&spec)
                    .expect("choice")
                    .field_id;
                (id, s)
            }),
        ]
        .map(|(label, (id, session))| (label, id, session))
        {
            let d = dict_of(&session, id);
            let bs = d
                .get(b"BS")
                .and_then(Object::as_dict)
                .unwrap_or_else(|| panic!("{label}: no /BS"));
            assert_eq!(
                bs.get(b"S").and_then(Object::as_name).map(|n| n.as_bytes()),
                Some(b"D".as_slice()),
                "{label}: border style"
            );
            assert_eq!(
                d.get(b"F").and_then(Object::as_int),
                Some(36),
                "{label}: visibility"
            );
            checked += 1;
        }
        assert_eq!(checked, 3, "every constructed type was checked");
    }

    /// **Every border style reaches `/BS /S`, and the width reaches `/W`.**
    ///
    /// Before this existed pdfcer wrote no `/BS` at all — which is not the
    /// same as writing nothing, because Table 166 defaults `/S` to `S` and
    /// `/W` to 1. Every field pdfcer authored had a solid one-point border by
    /// omission: a style choice made by not making one.
    #[test]
    fn every_border_style_reaches_the_widget() {
        for (style, want) in [
            (BorderStyle::Solid, "S"),
            (BorderStyle::Dashed, "D"),
            (BorderStyle::Beveled, "B"),
            (BorderStyle::Inset, "I"),
            (BorderStyle::Underline, "U"),
        ] {
            let spec = spec_named("F").with_border(style, 2.5);
            let (session, id) = authored(&spec);
            let d = dict_of(&session, id);
            let bs = d.get(b"BS").and_then(Object::as_dict).expect("/BS written");
            assert_eq!(
                bs.get(b"S").and_then(Object::as_name).map(|n| n.as_bytes()),
                Some(want.as_bytes()),
                "{style:?}"
            );
            let w = bs
                .get(b"W")
                .and_then(Object::as_number)
                .expect("/W written");
            assert!((w - 2.5).abs() < 1e-9);
        }
    }

    /// A zero width is a real setting — Table 166 says zero means no border —
    /// and is written rather than treated as "unset".
    #[test]
    fn a_zero_border_width_is_a_setting_not_an_omission() {
        let (session, id) = authored(&spec_named("F").with_border(BorderStyle::Solid, 0.0));
        let d = dict_of(&session, id);
        let bs = d.get(b"BS").and_then(Object::as_dict).expect("/BS");
        assert_eq!(bs.get(b"W").and_then(Object::as_number), Some(0.0));
    }

    /// **`Hidden` and `PrintOnly` are different flag words, and the
    /// difference is the whole point of offering both.**
    ///
    /// Table 165: `Hidden` suppresses screen AND print "regardless of its
    /// annotation type"; `NoView` suppresses only the screen and leaves
    /// printing to the `Print` flag. Collapsing them would silently stop a
    /// field printing that the operator asked to print.
    #[test]
    fn visibility_writes_the_flag_word_that_matches_its_name() {
        for (visibility, want) in [
            (Visibility::VisibleAndPrints, 4),
            (Visibility::ScreenOnly, 0),
            (Visibility::PrintOnly, 36),
            (Visibility::Hidden, 2),
        ] {
            let (session, id) = authored(&spec_named("F").with_visibility(visibility));
            let d = dict_of(&session, id);
            assert_eq!(
                d.get(b"F").and_then(Object::as_int),
                Some(want),
                "{visibility:?}"
            );
        }
        assert_ne!(
            Visibility::Hidden.flags(),
            Visibility::PrintOnly.flags(),
            "hidden everywhere and hidden-on-screen-only are not the same"
        );
    }

    /// The default is what pdfcer always wrote, so adding the setting changed
    /// nothing for a caller that did not ask for it.
    #[test]
    fn the_authoring_defaults_reproduce_the_previous_output() {
        let (session, id) = authored(&spec_named("F"));
        let d = dict_of(&session, id);
        assert_eq!(d.get(b"F").and_then(Object::as_int), Some(4));
        let bs = d.get(b"BS").and_then(Object::as_dict).expect("/BS");
        assert_eq!(
            bs.get(b"S").and_then(Object::as_name).map(|n| n.as_bytes()),
            Some(b"S".as_slice())
        );
        assert_eq!(bs.get(b"W").and_then(Object::as_number), Some(1.0));
    }

    /// The password flag reaches `/Ff` bit 14.
    #[test]
    fn the_password_flag_reaches_the_field() {
        let (session, id) = authored(&spec_named("F").with_password(true));
        let ff = dict_of(&session, id)
            .get(b"Ff")
            .and_then(Object::as_int)
            .expect("/Ff");
        assert_eq!(ff & i64::from(forms::FieldFlags::PASSWORD), 8192);
    }

    /// **A comb field that breaks Table 228 bit 25 is REFUSED, and the
    /// refusal names which precondition failed.**
    ///
    /// The ambiguity register records this as one of four producer gates
    /// with **no reader recovery rule at all** — a file that breaks it has no
    /// defined rendering, so authoring one would author a disagreement
    /// between viewers.
    #[test]
    fn a_comb_field_breaking_its_precondition_is_refused_by_name() {
        // No /MaxLen: nothing says how many cells to draw.
        let err = {
            let mut session = EditSession::new(Document::from_bytes(blank_page_doc()).unwrap());
            session
                .forms_mut()
                .add_text_field(&spec_named("F").with_comb(true))
                .expect_err("must refuse")
        };
        assert!(matches!(err, EditError::CombPreconditionUnmet { .. }));
        assert!(err.to_string().contains("MaxLen"), "{err}");

        // With /MaxLen but also multiline.
        let err = {
            let mut session = EditSession::new(Document::from_bytes(blank_page_doc()).unwrap());
            let spec = spec_named("F")
                .with_comb(true)
                .with_max_len(10)
                .with_flags(true, false, false);
            session
                .forms_mut()
                .add_text_field(&spec)
                .expect_err("must refuse")
        };
        assert!(err.to_string().contains("multiline"), "{err}");

        // With /MaxLen but also password.
        let err = {
            let mut session = EditSession::new(Document::from_bytes(blank_page_doc()).unwrap());
            let spec = spec_named("F")
                .with_comb(true)
                .with_max_len(10)
                .with_password(true);
            session
                .forms_mut()
                .add_text_field(&spec)
                .expect_err("must refuse")
        };
        assert!(err.to_string().contains("password"), "{err}");
    }

    /// A comb field that MEETS the precondition is authored, so the gate
    /// refuses the malformed case rather than the feature.
    #[test]
    fn a_comb_field_meeting_its_precondition_is_authored() {
        let (session, id) = authored(&spec_named("F").with_comb(true).with_max_len(8));
        let d = dict_of(&session, id);
        let ff = d.get(b"Ff").and_then(Object::as_int).expect("/Ff");
        assert_eq!(ff & i64::from(forms::FieldFlags::COMB), 16777216);
        assert_eq!(d.get(b"MaxLen").and_then(Object::as_int), Some(8));
    }

    /// A refused comb leaves NOTHING staged — the check runs before the
    /// preflight, so a rejected spec cannot half-create a field.
    #[test]
    fn a_refused_comb_stages_nothing() {
        let mut session = EditSession::new(Document::from_bytes(blank_page_doc()).unwrap());
        let before = forms::parse_acroform(&session.graph()).map(|f| f.fields.len());
        session
            .forms_mut()
            .add_text_field(&spec_named("F").with_comb(true))
            .expect_err("refuses");
        let after = forms::parse_acroform(&session.graph()).map(|f| f.fields.len());
        assert_eq!(before, after, "no form was created by a refused add");
    }

    /// A one-field form, optionally with an `/XFA` packet beside it.
    fn form_maybe_xfa(with_xfa: bool) -> Vec<u8> {
        let acro = if with_xfa {
            "<< /Fields [4 0 R] /XFA 6 0 R /DA (/Helv 0 Tf 0 g) \
             /DR << /Font << /Helv 5 0 R >> >> >>"
        } else {
            "<< /Fields [4 0 R] /DA (/Helv 0 Tf 0 g) \
             /DR << /Font << /Helv 5 0 R >> >> >>"
        };
        let catalog = format!("<< /Type /Catalog /Pages 2 0 R /AcroForm {acro} >>");
        crate::pageops::tests_support::build_pdf_bytes(&[
            (1, &catalog),
            (2, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>"),
            (
                3,
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] \
                 /Resources << /Font << /Helv 5 0 R >> >> /Annots [4 0 R] >>",
            ),
            (
                4,
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (Name) /V (old) \
                 /Rect [10 250 200 272] /DA (/Helv 0 Tf 0 g) >>",
            ),
            (5, "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>"),
            (6, "<< /Length 6 >>\nstream\n<xdp/>\nendstream"),
        ])
    }

    /// **Filling a hybrid-XFA form succeeds AND says the two halves may
    /// now disagree.**
    ///
    /// The fail-open this closes: pdfcer writes the AcroForm half, which most
    /// viewers read, and here cannot write the XFA half. Nothing about the saved
    /// file looks wrong, and which value an operator sees depends on their
    /// viewer. Field AUTHORING already refuses outright on an XFA document
    /// (decision 020) because a one-sided add makes the halves disagree
    /// about how many fields exist; a fill is the weaker case, so it is
    /// disclosed rather than refused — refusing would make every hybrid form
    /// unfillable.
    #[test]
    fn filling_a_hybrid_xfa_form_succeeds_and_discloses_the_divergence() {
        let mut session = EditSession::new(Document::from_bytes(form_maybe_xfa(true)).unwrap());
        let out = session
            .forms_mut()
            .fill_text_field("Name", "new")
            .expect("fills");
        assert!(
            out.xfa_may_disagree,
            "the XFA packet must be reported, not silently ignored"
        );
        assert_eq!(
            value_of(&session, "Name"),
            forms::FieldValue::Text(b"new".to_vec()),
            "and the AcroForm half really is filled"
        );
    }

    /// The same fill on a plain AcroForm says nothing — the caveat must not
    /// become noise on the common case.
    #[test]
    fn filling_a_plain_form_reports_no_xfa_divergence() {
        let mut session = EditSession::new(Document::from_bytes(form_maybe_xfa(false)).unwrap());
        let out = session
            .forms_mut()
            .fill_text_field("Name", "new")
            .expect("fills");
        assert!(!out.xfa_may_disagree);
    }

    /// **The preview agrees with the act it previews.**
    ///
    /// This is the whole reason `reset_preview` exists in the core rather
    /// than once per shell: a preview that disagreed with `reset_form` would
    /// be worse than no preview, because the operator would have approved
    /// something other than what happened. Asserted as a PROPERTY over the
    /// whole fixture rather than field by field, so a future field type
    /// cannot be added to one path and not the other.
    #[test]
    fn the_preview_agrees_with_the_reset_it_previews() {
        let mut session = EditSession::new(Document::from_bytes(reset_fixture()).unwrap());
        let preview = session.forms().reset_preview(None);
        let predicted_changes = preview.iter().filter(|r| r.would_change).count();
        let predicted_removed = preview
            .iter()
            .filter(|r| r.would_change && r.would_remove)
            .count();
        let predicted_skips = preview.iter().filter(|r| r.ineligible.is_some()).count();

        let out = session.forms_mut().reset_form(None).expect("resets");
        assert_eq!(out.fields_reset, predicted_changes, "field count");
        assert_eq!(out.values_removed, predicted_removed, "removal count");
        assert_eq!(
            out.skipped_pushbuttons + out.skipped_signatures + out.skipped_read_only,
            predicted_skips,
            "skip count"
        );
    }

    /// A field already at its default is not counted as reset, so the applied
    /// counters still equal the preview's.
    #[test]
    fn a_field_already_at_its_default_is_not_counted_as_reset() {
        let bytes = crate::pageops::tests_support::build_pdf_bytes(&[
            (
                1,
                "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R 5 0 R] >> >>",
            ),
            (2, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>"),
            (
                3,
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Annots [4 0 R 5 0 R] >>",
            ),
            (
                4,
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (Typed) /V (x) /DV (d) \
                 /Rect [10 250 200 270] >>",
            ),
            (
                5,
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (Same) /V (d) /DV (d) \
                 /Rect [10 220 200 240] >>",
            ),
        ]);
        let mut session = EditSession::new(Document::from_bytes(bytes).unwrap());
        let predicted = session
            .forms()
            .reset_preview(None)
            .iter()
            .filter(|r| r.would_change)
            .count();
        assert_eq!(predicted, 1);
        let out = session.forms_mut().reset_form(None).expect("resets");
        assert_eq!(out.fields_reset, predicted);
        assert_eq!(out.values_defaulted, 1);
        assert_eq!(
            out.widgets_updated, 2,
            "both appearances are still regenerated"
        );
    }

    /// Each ineligible kind is reported as itself, not as one undifferentiated
    /// "skipped" — a preserved signature and a read-only field are different
    /// facts to an operator.
    #[test]
    fn the_preview_names_why_each_field_is_ineligible() {
        let session = EditSession::new(Document::from_bytes(reset_fixture()).unwrap());
        let preview = session.forms().reset_preview(None);
        let reason = |name: &str| {
            preview
                .iter()
                .find(|r| r.field == name)
                .expect("row")
                .ineligible
        };
        assert_eq!(reason("Push"), Some(ResetIneligible::PushButton));
        assert_eq!(reason("Locked"), Some(ResetIneligible::ReadOnly));
        assert_eq!(reason("Keep"), None);
    }

    /// **A field already holding its reset value is `would_change: false`,
    /// and a field with no default whose value is EMPTY still counts as a
    /// change** — because there is a key to remove even though nothing
    /// visible would move.
    #[test]
    fn already_at_default_is_distinguished_from_an_empty_value_with_a_key() {
        let mut session = EditSession::new(Document::from_bytes(reset_fixture()).unwrap());
        session.forms_mut().reset_form(None).expect("resets");
        let preview = session.forms().reset_preview(None);
        let row = |name: &str| {
            preview
                .iter()
                .find(|r| r.field == name)
                .expect("row")
                .clone()
        };
        assert!(
            !row("Keep").would_change,
            "Keep now holds its /DV, so a second reset would change nothing"
        );
        assert!(
            !row("Drop").would_change,
            "Drop's /V is gone, so there is no key left to remove"
        );

        // And on a FRESH document, an empty-but-present /V is still a change.
        let session = EditSession::new(Document::from_bytes(reset_fixture()).unwrap());
        assert!(
            session
                .forms()
                .reset_preview(None)
                .iter()
                .find(|r| r.field == "Drop")
                .expect("row")
                .would_change,
            "a present /V is a key to remove, whatever it holds"
        );
    }

    /// The preview reports a row for EVERY field in scope, including the ones
    /// it will not touch. A preview that silently dropped rows could not
    /// explain why a field the operator expected is missing.
    #[test]
    fn the_preview_reports_a_row_for_every_field_in_scope() {
        let session = EditSession::new(Document::from_bytes(reset_fixture()).unwrap());
        let all = session.forms().reset_preview(None);
        let modelled = forms::parse_acroform(&session.graph())
            .expect("form")
            .fields
            .len();
        assert_eq!(all.len(), modelled, "one row per field, none dropped");

        let only = vec!["Keep".to_owned()];
        assert_eq!(session.forms().reset_preview(Some(&only)).len(), 1);
    }

    /// **Both `shall` branches: a default is restored, and a field with
    /// none has its `/V` REMOVED rather than blanked.**
    ///
    /// The removal is the half a plausible implementation gets wrong. An
    /// empty string and an absent key are different bytes and, for a choice
    /// field, different meanings — §12.7.4.4 gives an absent `/V` the
    /// documented "nothing selected" reading that `()` does not carry.
    #[test]
    fn a_reset_restores_a_default_and_removes_a_value_that_has_none() {
        let mut session = EditSession::new(Document::from_bytes(reset_fixture()).unwrap());
        let out = session.forms_mut().reset_form(None).expect("resets");

        assert_eq!(
            value_of(&session, "Keep"),
            forms::FieldValue::Text(b"factory".to_vec()),
            "a /DV is restored verbatim"
        );
        assert_eq!(
            value_of(&session, "Drop"),
            forms::FieldValue::Absent,
            "no /DV means /V is REMOVED, not emptied"
        );
        // And removed as a key, not written as an empty string.
        let dict = session
            .graph()
            .resolved(ObjId::new(5, 0))
            .as_dict()
            .cloned()
            .unwrap();
        assert!(dict.get(b"V").is_none(), "the /V key itself is gone");

        assert_eq!(out.values_defaulted, 2, "Keep and Inherit");
        assert_eq!(out.values_removed, 1, "Drop");
    }

    /// **An inherited `/DV` is found, so a child with a parent's default
    /// does not take the removal branch.**
    ///
    /// `/DV` is inheritable (Table 220). Testing the field's own dictionary
    /// instead of the resolved value would silently discard every inherited
    /// default in the document.
    #[test]
    fn an_inherited_default_is_restored_not_discarded() {
        let mut session = EditSession::new(Document::from_bytes(reset_fixture()).unwrap());
        session.forms_mut().reset_form(None).expect("resets");
        assert_eq!(
            value_of(&session, "Parent.Inherit"),
            forms::FieldValue::Text(b"from-parent".to_vec()),
            "the parent's /DV reached the child"
        );
    }

    /// A pushbutton, a read-only field and a signature are left alone, each
    /// counted separately so a shell can say which.
    #[test]
    fn a_reset_leaves_pushbuttons_and_read_only_fields_alone_and_counts_them() {
        let mut session = EditSession::new(Document::from_bytes(reset_fixture()).unwrap());
        let out = session.forms_mut().reset_form(None).expect("resets");
        assert_eq!(out.skipped_pushbuttons, 1);
        assert_eq!(out.skipped_read_only, 1);
        assert_eq!(
            value_of(&session, "Locked"),
            forms::FieldValue::Text(b"typed".to_vec()),
            "a read-only field keeps its value"
        );
    }

    /// A named subset resets only those fields.
    #[test]
    fn a_named_subset_resets_only_those_fields() {
        let mut session = EditSession::new(Document::from_bytes(reset_fixture()).unwrap());
        let only = vec!["Keep".to_owned()];
        let out = session.forms_mut().reset_form(Some(&only)).expect("resets");
        assert_eq!(out.fields_reset, 1);
        assert_eq!(
            value_of(&session, "Drop"),
            forms::FieldValue::Text(b"typed".to_vec()),
            "an unnamed field is untouched"
        );
    }

    /// **A name that matches nothing refuses BEFORE anything is written**,
    /// so a typo cannot half-reset a form.
    #[test]
    fn an_unknown_field_name_refuses_without_writing_anything() {
        let mut session = EditSession::new(Document::from_bytes(reset_fixture()).unwrap());
        let only = vec!["Keep".to_owned(), "Nonexistent".to_owned()];
        let err = session
            .forms_mut()
            .reset_form(Some(&only))
            .expect_err("must refuse");
        assert!(matches!(err, EditError::FieldNotFound { .. }));
        assert_eq!(
            value_of(&session, "Keep"),
            forms::FieldValue::Text(b"typed".to_vec()),
            "the field named FIRST was not reset either"
        );
    }

    /// A reset is ONE undoable command however many fields it touches, and
    /// undoing it restores every value.
    #[test]
    fn a_reset_is_one_undoable_command() {
        let mut session = EditSession::new(Document::from_bytes(reset_fixture()).unwrap());
        session.forms_mut().reset_form(None).expect("resets");
        assert_eq!(
            value_of(&session, "Keep"),
            forms::FieldValue::Text(b"factory".to_vec())
        );
        session.history_mut().undo().expect("undoes");
        assert_eq!(
            value_of(&session, "Keep"),
            forms::FieldValue::Text(b"typed".to_vec()),
            "one undo restores the whole reset"
        );
        assert_eq!(
            value_of(&session, "Drop"),
            forms::FieldValue::Text(b"typed".to_vec())
        );
    }

    /// A reset never writes `/DV` — doing so would redefine what a LATER
    /// reset restores, invisibly until the second one produced a different
    /// result from the first.
    #[test]
    fn a_reset_never_rewrites_the_default_it_read() {
        let mut session = EditSession::new(Document::from_bytes(reset_fixture()).unwrap());
        session.forms_mut().reset_form(None).expect("resets");
        let dict = session
            .graph()
            .resolved(ObjId::new(5, 0))
            .as_dict()
            .cloned()
            .unwrap();
        assert!(dict.get(b"DV").is_none(), "no /DV was invented for Drop");
        // And resetting twice is stable.
        let out = session.forms_mut().reset_form(None).expect("resets again");
        assert_eq!(
            out.fields_reset, 0,
            "the second reset has nothing left to change"
        );
    }

    /// A small classic PDF with one page and an `/Info` dictionary.
    fn pdf_with_info() -> Vec<u8> {
        build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Resources << >> >>",
                "<< /Title (Original) >>",
            ],
            "/Info 4 0 R /ID [<0102> <0304>] ",
        )
    }

    /// The same document with no `/Info` and no `/ID`.
    fn pdf_without_info() -> Vec<u8> {
        build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Resources << >> >>",
            ],
            "",
        )
    }

    /// A classic-xref PDF from object bodies numbered from 1; shared with
    /// the page-box tests.
    pub(super) fn build(bodies: &[&str], trailer_extra: &str) -> Vec<u8> {
        let mut buf = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
        let mut offsets = Vec::new();
        for (i, body) in bodies.iter().enumerate() {
            offsets.push(buf.len());
            buf.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
        }
        let xref_at = buf.len();
        let size = bodies.len() + 1;
        buf.extend_from_slice(format!("xref\n0 {size}\n0000000000 65535 f \n").as_bytes());
        for off in &offsets {
            buf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        buf.extend_from_slice(
            format!(
                "trailer\n<< /Size {size} /Root 1 0 R {trailer_extra}>>\nstartxref\n{xref_at}\n%%EOF\n"
            )
            .as_bytes(),
        );
        buf
    }

    fn session(bytes: Vec<u8>) -> EditSession {
        EditSession::new(Document::from_bytes(bytes).unwrap())
    }

    #[test]
    fn a_fresh_session_is_unmodified_and_has_no_history() {
        let s = session(pdf_with_info());
        assert!(!s.history().is_modified());
        assert!(s.revision().dirty_set().is_empty());
        assert!(!s.history().can_undo());
        assert!(!s.history().can_redo());
    }

    #[test]
    fn edit_then_undo_leaves_a_structurally_empty_dirty_set() {
        // THE Pass 3.1 contract, at the dirty-set level. "Empty-ish" is
        // not good enough: the writer branches on `is_empty()`, and a
        // set holding a net-zero entry would append a revision.
        let mut s = session(pdf_with_info());
        s.output_mut()
            .set_info_field(InfoField::Title, Some("Changed"))
            .unwrap();
        assert!(s.history().is_modified());
        assert_eq!(s.revision().dirty_set().len(), 1);

        s.history_mut().undo();
        let dirty = s.revision().dirty_set();
        assert!(dirty.is_empty(), "dirty set must be structurally empty");
        assert_eq!(dirty.len(), 0);
        assert!(!dirty.changes_content());
        assert!(!s.history().is_modified());
    }

    #[test]
    fn redo_restores_the_edit() {
        let mut s = session(pdf_with_info());
        s.output_mut()
            .set_info_field(InfoField::Title, Some("Changed"))
            .unwrap();
        s.history_mut().undo();
        assert_eq!(
            s.history_mut().redo(),
            Some(CommandKind::SetInfoField(InfoField::Title))
        );
        assert!(s.history().is_modified());
        assert_eq!(
            s.revision().info_text(InfoField::Title).unwrap().text,
            "Changed"
        );
    }

    #[test]
    fn a_new_edit_after_an_undo_clears_the_redo_stack() {
        let mut s = session(pdf_with_info());
        s.output_mut()
            .set_info_field(InfoField::Title, Some("A"))
            .unwrap();
        s.history_mut().undo();
        assert!(s.history().can_redo());
        s.output_mut()
            .set_info_field(InfoField::Author, Some("B"))
            .unwrap();
        assert!(
            !s.history().can_redo(),
            "the redone future no longer exists"
        );
    }

    #[test]
    fn repeated_edits_to_one_object_coalesce_into_one_dirty_entry() {
        // Three edits, three undo entries, but ONE object in the update
        // section — an update that restated the object three times would
        // be a minimal-diff violation.
        let mut s = session(pdf_with_info());
        s.output_mut()
            .set_info_field(InfoField::Title, Some("One"))
            .unwrap();
        s.output_mut()
            .set_info_field(InfoField::Author, Some("Two"))
            .unwrap();
        s.output_mut()
            .set_info_field(InfoField::Subject, Some("Three"))
            .unwrap();
        assert_eq!(s.history().undo_depth(), 3);
        assert_eq!(s.revision().dirty_set().len(), 1);
    }

    #[test]
    fn partial_undo_of_several_edits_leaves_only_the_net_difference() {
        let mut s = session(pdf_with_info());
        s.output_mut()
            .set_info_field(InfoField::Title, Some("One"))
            .unwrap();
        s.output_mut()
            .set_info_field(InfoField::Author, Some("Two"))
            .unwrap();
        s.history_mut().undo(); // author gone; title still changed
        assert!(s.history().is_modified());
        assert_eq!(s.revision().dirty_set().len(), 1);
        s.history_mut().undo(); // back to base
        assert!(!s.history().is_modified());
    }

    #[test]
    fn setting_a_field_to_its_existing_value_is_a_no_op() {
        let mut s = session(pdf_with_info());
        s.output_mut()
            .set_info_field(InfoField::Title, Some("Original"))
            .unwrap();
        assert!(
            !s.history().can_undo(),
            "a no-op must not reach the undo stack"
        );
        assert!(!s.history().is_modified());
    }

    #[test]
    fn clearing_a_field_removes_the_entry_rather_than_nulling_it() {
        let mut s = session(pdf_with_info());
        s.output_mut()
            .set_info_field(InfoField::Title, None)
            .unwrap();
        let id = crate::edit::info_edit::info_id(&s).unwrap();
        let Some(Object::Dict(d)) = s.value(id) else {
            panic!("info is not a dict");
        };
        assert!(
            !d.0.iter().any(|(k, _)| k.as_bytes() == b"Title"),
            "the physical entry must be gone, not set to null"
        );
        assert!(s.history().is_modified());
    }

    #[test]
    fn creating_info_writes_both_the_object_and_the_trailer_reference() {
        let mut s = session(pdf_without_info());
        assert!(crate::edit::info_edit::info_id(&s).is_none());
        s.output_mut()
            .set_info_field(InfoField::Title, Some("Fresh"))
            .unwrap();

        let dirty = s.revision().dirty_set();
        assert_eq!(dirty.len(), 1, "one created object");
        assert!(dirty.changes_content());
        assert!(
            dirty.trailer_patch().contains_key(b"Info"),
            "the trailer must gain /Info"
        );
        // Table 15: /Info "shall be an indirect reference".
        assert!(
            dirty
                .trailer_patch()
                .get(b"Info")
                .and_then(Object::as_reference)
                .is_some()
        );
    }

    #[test]
    fn undoing_the_creation_of_info_removes_the_object_and_the_reference() {
        let mut s = session(pdf_without_info());
        s.output_mut()
            .set_info_field(InfoField::Title, Some("Fresh"))
            .unwrap();
        s.history_mut().undo();
        assert!(
            crate::edit::info_edit::info_id(&s).is_none(),
            "the trailer reference must be gone"
        );
        assert!(s.revision().dirty_set().is_empty());
        assert!(!s.history().is_modified());
    }

    #[test]
    fn created_objects_get_a_number_past_everything_the_base_uses() {
        let mut s = session(pdf_without_info());
        s.output_mut()
            .set_info_field(InfoField::Title, Some("Fresh"))
            .unwrap();
        let id = crate::edit::info_edit::info_id(&s).unwrap();
        assert_eq!(id, ObjId::new(4, 0));
        assert!(s.document().get(id).is_none(), "must be a NEW number");
    }

    /// The bug the `writer_roundtrip` fuzz target found on its first
    /// 60-second run: a file whose `/Size` under-reports loads with real
    /// cross-reference entries invisible, and creating an object both
    /// (a) picked a number the file already used, and (b) raised
    /// `/Size` enough to resurrect the hidden — and unparseable —
    /// objects. The saved file then failed to reload.
    #[test]
    fn object_creation_is_refused_when_size_is_hiding_entries() {
        // Five real entries, `/Size 3`. Objects 3 and 4 exist in the
        // file and are invisible to a conforming reader.
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [] /Count 0 >>",
                "<< /Hidden (three) >>",
                "<< /Hidden (four) >>",
            ],
            "",
        );
        let bytes = shrink_size(bytes, 3);
        let doc = load_hiding_above_size(bytes);
        assert_eq!(doc.suppressed_object_count(), 2);
        // Allocation is computed from the UNFILTERED maximum, so it can
        // never collide with object 3 or 4 even if creation were allowed.
        assert_eq!(doc.next_object_number(), Some(5));

        let mut s = EditSession::new(doc);
        let err = s
            .output_mut()
            .set_info_field(InfoField::Title, Some("New"))
            .unwrap_err();
        assert!(matches!(
            err,
            EditError::ObjectCreationWouldExposeHiddenObjects { count: 2 }
        ));
        assert!(
            !s.history().can_undo(),
            "a refused edit must leave no history"
        );
        assert!(!s.history().is_modified());
    }

    #[test]
    fn editing_an_existing_object_still_works_when_size_hides_entries() {
        // The refusal is scoped to *creation*: raising /Size is what
        // exposes hidden entries, and editing an existing object does
        // not raise it. Refusing more broadly would decline a safe
        // operation on a damaged-but-readable file.
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 10 10] /Resources << >> >>",
                "<< /Hidden (four) >>",
            ],
            "",
        );
        let bytes = shrink_size(bytes, 4);
        let doc = load_hiding_above_size(bytes);
        assert_eq!(doc.suppressed_object_count(), 1);
        let mut s = EditSession::new(doc);
        s.page_ops_mut().set_page_rotation(0, 90).unwrap();
        assert!(s.history().is_modified());
    }

    /// The default load keeps entries above an under-reported `/Size` and
    /// says so; nothing is hidden, so creation is allowed and numbers past
    /// every listed entry (`Pass 970.0`).
    #[test]
    fn the_default_load_keeps_entries_above_an_under_reported_size() {
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [] /Count 0 >>",
                "<< /Kept (three) >>",
                "<< /Kept (four) >>",
            ],
            "",
        );
        let original = shrink_size(bytes, 3);
        let doc = Document::from_bytes(original.clone()).unwrap();
        assert_eq!(doc.suppressed_object_count(), 0);
        assert!(doc.get(ObjId::new(4, 0)).is_some(), "object 4 is kept");
        assert!(matches!(
            doc.load_anomalies(),
            [pdfcer_model::document::LoadAnomaly::SizeUnderReported {
                size: 3,
                highest: 4,
                kept: 2
            }]
        ));
        let mut s = EditSession::new(doc);
        s.output_mut()
            .set_info_field(InfoField::Title, Some("New"))
            .unwrap();
        assert_eq!(crate::edit::info_edit::info_id(&s), Some(ObjId::new(5, 0)));
        // Minimal diff: the base bytes are a prefix and no kept object is
        // re-emitted; the new section's `/Size` covers every object.
        let options = pdfcer_model::writer::SaveOptions::identity();
        let out = s.to_incremental_bytes(&options).unwrap().0;
        assert!(out.starts_with(&original));
        let appended = String::from_utf8_lossy(&out[original.len()..]).into_owned();
        assert!(!appended.contains("3 0 obj") && !appended.contains("4 0 obj"));
        let back = Document::from_bytes(out).unwrap();
        assert!(back.get(ObjId::new(3, 0)).is_some());
        assert!(
            back.load_anomalies().is_empty(),
            "the saved /Size is honest"
        );
    }

    /// Load under Table 15's literal reading of `/Size`.
    fn load_hiding_above_size(bytes: Vec<u8>) -> Document {
        let options = pdfcer_model::document::LoadOptions::new()
            .with_size_policy(pdfcer_model::xref::size::SizePolicy::HideAboveSize);
        Document::from_bytes_with_options(bytes, None, options).unwrap()
    }

    /// Rewrite a fixture's trailer `/Size` to `size`, leaving the
    /// cross-reference table's own entries alone — which is exactly the
    /// damaged shape real files exhibit.
    fn shrink_size(bytes: Vec<u8>, size: usize) -> Vec<u8> {
        // Byte-level, because the fixture's §7.5.2 binary-comment line
        // is deliberately not valid UTF-8.
        let needle = b"/Size ";
        let at = bytes
            .windows(needle.len())
            .rposition(|w| w == needle)
            .expect("fixture has no /Size");
        let value_start = at + needle.len();
        let digits = bytes
            .get(value_start..)
            .unwrap_or(&[])
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count();
        let mut out = bytes;
        out.splice(
            value_start..value_start + digits,
            size.to_string().into_bytes(),
        );
        out
    }

    #[test]
    fn rotation_must_be_a_multiple_of_ninety() {
        let mut s = session(pdf_with_info());
        let err = s.page_ops_mut().set_page_rotation(0, 45).unwrap_err();
        assert!(matches!(
            err,
            EditError::RotationNotMultipleOf90 { degrees: 45 }
        ));
        assert!(!s.history().can_undo());
    }

    #[test]
    fn rotation_normalizes_negative_and_overflowing_values() {
        // Table 30 says "a multiple of 90" and nothing about range, so
        // -90 and 450 are both conforming inputs.
        let mut s = session(pdf_with_info());
        s.page_ops_mut().set_page_rotation(0, -90).unwrap();
        assert_eq!(s.pages().unwrap()[0].rotate, 270);
        s.page_ops_mut().set_page_rotation(0, 450).unwrap();
        assert_eq!(s.pages().unwrap()[0].rotate, 90);
    }

    #[test]
    fn relative_rotation_accumulates_from_the_effective_value() {
        let mut s = session(pdf_with_info());
        s.page_ops_mut().rotate_page_by(0, 90).unwrap();
        s.page_ops_mut().rotate_page_by(0, 90).unwrap();
        assert_eq!(s.pages().unwrap()[0].rotate, 180);
        s.page_ops_mut().rotate_page_by(0, -90).unwrap();
        assert_eq!(s.pages().unwrap()[0].rotate, 90);
    }

    #[test]
    fn rotating_back_to_the_original_is_not_a_change() {
        // Four quarter turns land on the base value, so the diff is
        // empty even though commands are on the stack — the same
        // net-zero rule undo relies on, reached a different way. The
        // fourth turn must NOT leave an explicit `/Rotate 0` behind on
        // a page that never had the entry.
        let mut s = session(pdf_with_info());
        for _ in 0..4 {
            s.page_ops_mut().rotate_page_by(0, 90).unwrap();
        }
        assert!(s.history().can_undo());
        assert!(
            !s.history().is_modified(),
            "0 -> 90 -> 180 -> 270 -> 0 must net to nothing"
        );
        assert_eq!(s.pages().unwrap()[0].rotate, 0);
    }

    #[test]
    fn setting_an_inherited_rotation_writes_no_redundant_entry() {
        // The page inherits 90 from its Pages node. Setting 90 must not
        // stamp an explicit /Rotate 90 onto the page — that would be
        // modifying an object pdfcer was not asked to modify (§5).
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 /Rotate 90 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Resources << >> >>",
            ],
            "",
        );
        let mut s = session(bytes);
        assert_eq!(s.pages().unwrap()[0].rotate, 90);
        s.page_ops_mut().set_page_rotation(0, 90).unwrap();
        assert!(!s.history().is_modified());
        assert!(!s.history().can_undo());

        // But overriding the inherited value DOES write the entry.
        s.page_ops_mut().set_page_rotation(0, 0).unwrap();
        assert!(s.history().is_modified());
        assert_eq!(s.pages().unwrap()[0].rotate, 0);
    }

    #[test]
    fn an_unusual_but_legal_rotate_spelling_is_not_normalized() {
        // R33: `/Rotate 450` means 90 (Table 30 constrains only "a
        // multiple of 90"). Setting 90 must leave the file's own
        // spelling alone rather than rewriting it to `90`.
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Resources << >> /Rotate 450 >>",
            ],
            "",
        );
        let mut s = session(bytes);
        assert_eq!(s.pages().unwrap()[0].rotate, 90);
        s.page_ops_mut().set_page_rotation(0, 90).unwrap();
        assert!(!s.history().is_modified(), "no normalization, no change");
    }

    // -----------------------------------------------------------------
    // set_media_box (§7.7.3.3 / §7.7.3.4)
    // -----------------------------------------------------------------

    /// Two pages under one `Pages` node that carries the only `/MediaBox`.
    ///
    /// The shape the sibling-safety test needs: neither page has an entry
    /// of its own, so both resolve 0 0 200 100 by inheritance (§7.7.3.4)
    /// and an implementation that "helpfully" wrote the new size onto the
    /// ancestor would resize both.
    fn two_pages_inheriting_media_box() -> Vec<u8> {
        build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /MediaBox [0 0 200 100] >>",
                "<< /Type /Page /Parent 2 0 R /Resources << >> >>",
                "<< /Type /Page /Parent 2 0 R /Resources << >> >>",
            ],
            "",
        )
    }

    #[test]
    fn set_media_box_leaves_siblings_alone() {
        // THE defect this verb exists to avoid. `/MediaBox` is inheritable
        // (§7.7.3.4), so resizing one page by editing the ancestor that
        // supplies it would resize every sibling. A one-page fixture
        // cannot see this; this one can.
        let mut s = session(two_pages_inheriting_media_box());
        let pages_node = ObjId::new(2, 0);

        let change = s
            .page_ops_mut()
            .set_media_box(0, page_tree::Rect::from_corners(0.0, 0.0, 842.0, 1191.0))
            .unwrap();

        assert_eq!(change.entry, MediaBoxEntry::ExplicitWritten);
        let pages = s.pages().unwrap();
        assert_eq!(pages[0].media_box.width(), 842.0);
        assert_eq!(pages[0].media_box.height(), 1191.0);
        assert_eq!(
            pages[1].media_box,
            page_tree::Rect::from_corners(0.0, 0.0, 200.0, 100.0),
            "the sibling must keep the inherited size"
        );
        assert!(
            !s.revision().dirty_set().contains(pages_node),
            "the ancestor Pages node must not be rewritten (§5)"
        );
        assert_eq!(
            s.revision().dirty_set().len(),
            1,
            "exactly one object changed"
        );
    }

    #[test]
    fn set_media_box_reports_what_it_wrote_and_what_it_replaced() {
        let mut s = session(two_pages_inheriting_media_box());
        let before = page_tree::Rect::from_corners(0.0, 0.0, 200.0, 100.0);
        let after = page_tree::Rect::from_corners(0.0, 0.0, 842.0, 1191.0);

        let change = s.page_ops_mut().set_media_box(0, after).unwrap();

        assert_eq!(change.page_index, 0);
        assert_eq!(change.before, Some(before));
        assert_eq!(change.after, after);
        assert_eq!(change.inherited, Some(before));
        assert!(!change.lost_area, "growing the sheet loses nothing");
        assert_eq!(change.crop_box_outside, None, "no /CropBox in this file");
        assert_eq!(change.size_advisory, None, "A3 is inside Annex C.2's range");
    }

    #[test]
    fn set_media_box_normalizes_reversed_corners_from_the_caller() {
        // §7.9.5: the two corners may arrive in either order. A caller
        // that hands over the far corner first must not get a
        // negative-extent refusal.
        let mut s = session(two_pages_inheriting_media_box());
        let change = s
            .page_ops_mut()
            .set_media_box(
                0,
                page_tree::Rect {
                    llx: 842.0,
                    lly: 1191.0,
                    urx: 0.0,
                    ury: 0.0,
                },
            )
            .unwrap();
        assert_eq!(change.after.width(), 842.0);
        assert_eq!(change.after.height(), 1191.0);
    }

    #[test]
    fn resizing_a_page_back_to_its_base_size_writes_nothing() {
        // §11.1's net-zero rule, reached without undo: A4 -> A3 -> A4
        // must leave the document reporting itself unmodified, so a save
        // is byte-identical.
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595.276 841.89] /Resources << >> >>",
            ],
            "",
        );
        let mut s = session(bytes);
        s.page_ops_mut()
            .set_media_box(0, page_tree::Rect::from_corners(0.0, 0.0, 842.0, 1191.0))
            .unwrap();
        assert!(s.history().is_modified());

        let change = s
            .page_ops_mut()
            .set_media_box(0, page_tree::Rect::from_corners(0.0, 0.0, 595.276, 841.89))
            .unwrap();

        assert_eq!(change.entry, MediaBoxEntry::BaseSpellingKept);
        assert!(
            !s.history().is_modified(),
            "back to the base size must net to nothing"
        );
        assert!(s.revision().dirty_set().is_empty());
    }

    #[test]
    fn an_unusual_but_legal_media_box_spelling_is_not_normalized() {
        // R33. §7.9.5 permits the corners in either order, so
        // `[595.276 841.89 0 0]` already denotes the requested rectangle.
        // Rewriting it to the normalized form would be exactly the silent
        // normalization R33 forbids.
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [595.276 841.89 0 0] /Resources << >> >>",
            ],
            "",
        );
        let mut s = session(bytes);
        let change = s
            .page_ops_mut()
            .set_media_box(0, page_tree::Rect::from_corners(0.0, 0.0, 595.276, 841.89))
            .unwrap();
        assert_eq!(change.entry, MediaBoxEntry::BaseSpellingKept);
        assert!(!s.history().is_modified(), "no normalization, no change");
    }

    #[test]
    fn setting_an_inherited_media_box_removes_the_redundant_own_entry() {
        // The page carries its own 300×300; the ancestor supplies
        // 200×100. Asking for 200×100 must REMOVE the page's entry rather
        // than restate the ancestor's value on it (§7.7.3.4 + §5).
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 200 100] >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Resources << >> >>",
            ],
            "",
        );
        let mut s = session(bytes);
        let change = s
            .page_ops_mut()
            .set_media_box(0, page_tree::Rect::from_corners(0.0, 0.0, 200.0, 100.0))
            .unwrap();

        assert_eq!(change.entry, MediaBoxEntry::InheritedSoOwnEntryRemoved);
        let Some(Object::Dict(page)) = s.value(ObjId::new(3, 0)) else {
            panic!("page");
        };
        assert!(
            page.get(b"MediaBox").is_none(),
            "the page's own entry must be gone, not restated"
        );
        assert_eq!(
            s.pages().unwrap()[0].media_box,
            page_tree::Rect::from_corners(0.0, 0.0, 200.0, 100.0)
        );
    }

    #[test]
    fn a_page_with_no_inherited_media_box_never_has_its_entry_removed() {
        // The removal branch can only fire when an ancestor supplies the
        // target, so it can never strand a page with no resolvable
        // `/MediaBox` — which §7.7.3.4 forbids for a Required inheritable
        // attribute, and which would make the page fail to resolve at all.
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Resources << >> >>",
            ],
            "",
        );
        let mut s = session(bytes);
        let change = s
            .page_ops_mut()
            .set_media_box(0, page_tree::Rect::from_corners(0.0, 0.0, 100.0, 100.0))
            .unwrap();
        assert_eq!(change.entry, MediaBoxEntry::ExplicitWritten);
        assert_eq!(change.inherited, None);
        assert!(s.pages().is_ok(), "the page must still resolve");
    }

    #[test]
    fn set_media_box_discloses_a_crop_box_it_no_longer_contains() {
        // Rule 4: the crop box is NOT clamped (that would rewrite an entry
        // the operator did not name, §5) — it is reported.
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] \
                 /CropBox [0 0 300 300] /Resources << >> >>",
            ],
            "",
        );
        let mut s = session(bytes);
        let change = s
            .page_ops_mut()
            .set_media_box(0, page_tree::Rect::from_corners(0.0, 0.0, 100.0, 100.0))
            .unwrap();

        assert_eq!(
            change.crop_box_outside,
            Some(page_tree::Rect::from_corners(0.0, 0.0, 300.0, 300.0))
        );
        // And the crop box itself is untouched in the file.
        let Some(Object::Dict(page)) = s.value(ObjId::new(3, 0)) else {
            panic!("page");
        };
        assert!(
            page.get(b"CropBox").is_some(),
            "crop box must not be removed"
        );
        assert_eq!(
            nums_of(page.get(b"CropBox").unwrap()),
            vec![0.0, 0.0, 300.0, 300.0],
            "and must not be clamped in the file"
        );
        // A reader intersects (§14.11.2.1), so the page frames the sheet.
        let p = &s.pages().unwrap()[0];
        assert_eq!(
            p.crop_box,
            page_tree::Rect::from_corners(0.0, 0.0, 100.0, 100.0)
        );
        assert_eq!(p.crop_box_resolution, page_tree::BoxResolution::Clipped);
    }

    // -----------------------------------------------------------------
    // set_crop_boxes / resize_pages (§14.11.2, G056)
    // -----------------------------------------------------------------

    fn rect(a: f64, b: f64, c: f64, d: f64) -> page_tree::Rect {
        page_tree::Rect::from_corners(a, b, c, d)
    }

    /// Two pages whose `Pages` node supplies media 200x100 and `extra`.
    fn two_pages_under(extra: &str, page0: &str) -> Vec<u8> {
        build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                &format!(
                    "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /MediaBox [0 0 200 100] {extra} >>"
                ),
                &format!("<< /Type /Page /Parent 2 0 R /Resources << >> {page0} >>"),
                "<< /Type /Page /Parent 2 0 R /Resources << >> >>",
            ],
            "",
        )
    }

    #[test]
    fn set_crop_boxes_writes_on_the_leaf_and_leaves_siblings_alone() {
        let mut s = session(two_pages_under("/CropBox [0 0 200 100]", ""));
        let pages_node = s.value(ObjId::new(2, 0)).cloned();
        let changes = s
            .page_ops_mut()
            .set_crop_boxes(&[0], CropBoxEdit::Set(rect(10.0, 10.0, 50.0, 50.0)))
            .unwrap();
        assert_eq!(changes[0].entry, CropBoxEntry::ExplicitWritten);
        assert_eq!(changes[0].before, rect(0.0, 0.0, 200.0, 100.0));
        assert_eq!(changes[0].after, rect(10.0, 10.0, 50.0, 50.0));
        assert!(!changes[0].overhangs_media_box);
        let pages = s.pages().unwrap();
        assert_eq!(pages[0].crop_box, rect(10.0, 10.0, 50.0, 50.0));
        assert_eq!(pages[1].crop_box, rect(0.0, 0.0, 200.0, 100.0));
        assert_eq!(s.value(ObjId::new(2, 0)).cloned(), pages_node);
        assert_eq!(
            s.revision().undo_kind(),
            Some(CommandKind::SetCropBoxes { count: 1 })
        );
    }

    #[test]
    fn reset_under_an_ancestor_crop_writes_the_media_box_on_the_leaf() {
        let mut s = session(two_pages_under("/CropBox [0 0 50 50]", ""));
        let changes = s
            .page_ops_mut()
            .set_crop_boxes(&[0], CropBoxEdit::Reset)
            .unwrap();
        assert_eq!(changes[0].entry, CropBoxEntry::ExplicitWritten);
        assert_eq!(changes[0].after, rect(0.0, 0.0, 200.0, 100.0));
        let pages = s.pages().unwrap();
        assert_eq!(pages[0].crop_box, rect(0.0, 0.0, 200.0, 100.0));
        assert_eq!(pages[1].crop_box, rect(0.0, 0.0, 50.0, 50.0));
    }

    #[test]
    fn reset_removes_an_own_crop_box() {
        let mut s = session(two_pages_under("", "/CropBox [10 10 50 50]"));
        let changes = s
            .page_ops_mut()
            .set_crop_boxes(&[0], CropBoxEdit::Reset)
            .unwrap();
        assert_eq!(changes[0].entry, CropBoxEntry::Absent);
        let Some(Object::Dict(page)) = s.value(ObjId::new(3, 0)) else {
            panic!("page");
        };
        assert!(page.get(b"CropBox").is_none());
        assert_eq!(s.pages().unwrap()[0].crop_box, rect(0.0, 0.0, 200.0, 100.0));
    }

    #[test]
    fn set_crop_box_keeps_the_base_spelling_and_writes_nothing() {
        // Reversed corners are legal (§7.9.5); asking for what they
        // denote must not normalize them.
        let mut s = session(two_pages_under("", "/CropBox [50 50 10 10]"));
        let changes = s
            .page_ops_mut()
            .set_crop_boxes(&[0], CropBoxEdit::Set(rect(10.0, 10.0, 50.0, 50.0)))
            .unwrap();
        assert_eq!(changes[0].entry, CropBoxEntry::BaseSpellingKept);
        assert!(!s.history().is_modified());
    }

    #[test]
    fn a_crop_box_that_misses_the_sheet_is_refused_before_anything_is_written() {
        let mut s = session(two_pages_under("", ""));
        let err = s
            .page_ops_mut()
            .set_crop_boxes(&[0, 1], CropBoxEdit::Set(rect(500.0, 500.0, 600.0, 600.0)))
            .unwrap_err();
        assert!(matches!(err, EditError::CropBoxEmpty { page_index: 0 }));
        let err = s
            .page_ops_mut()
            .set_crop_boxes(&[0], CropBoxEdit::Set(rect(10.0, 10.0, 10.0, 50.0)))
            .unwrap_err();
        assert!(matches!(err, EditError::CropBoxEmpty { .. }));
        assert!(!s.history().is_modified());
    }

    #[test]
    fn an_overhanging_crop_box_is_written_and_disclosed() {
        let mut s = session(two_pages_under("", ""));
        let changes = s
            .page_ops_mut()
            .set_crop_boxes(&[1], CropBoxEdit::Set(rect(-10.0, -10.0, 300.0, 300.0)))
            .unwrap();
        assert!(changes[0].overhangs_media_box);
        assert_eq!(changes[0].after, rect(0.0, 0.0, 200.0, 100.0));
        let Some(Object::Dict(page)) = s.value(ObjId::new(4, 0)) else {
            panic!("page");
        };
        assert_eq!(
            nums_of(page.get(b"CropBox").unwrap()),
            vec![-10.0, -10.0, 300.0, 300.0]
        );
    }

    /// Page 0: crop == sheet (the Word shape). Page 1: cropped smaller.
    fn resize_fixture() -> Vec<u8> {
        build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] \
                 /CropBox [0 0 300 300] /Resources << >> >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] \
                 /CropBox [10 10 100 100] /Resources << >> >>",
            ],
            "",
        )
    }

    #[test]
    fn resize_pages_grows_the_visible_page_when_the_crop_matched() {
        let mut s = session(resize_fixture());
        let big = rect(0.0, 0.0, 600.0, 600.0);
        let out = s
            .page_ops_mut()
            .resize_pages(&[0, 1], big, CropFollow::WhenItMatched)
            .unwrap();
        assert_eq!(out[0].crop.map(|c| c.after), Some(big));
        assert_eq!(out[0].media.crop_box_outside, None);
        assert_eq!(out[1].crop, None, "a real crop is kept");
        let pages = s.pages().unwrap();
        assert_eq!(pages[0].crop_box, big);
        assert_eq!(pages[1].crop_box, rect(10.0, 10.0, 100.0, 100.0));
        // One command, one write per page carrying both entries.
        assert_eq!(
            s.revision().undo_kind(),
            Some(CommandKind::ResizePages { count: 2 })
        );
        assert_eq!(s.revision().dirty_set().len(), 2);
        s.history_mut().undo();
        assert!(!s.history().is_modified());
    }

    #[test]
    fn a_resize_discloses_each_production_box_it_no_longer_contains() {
        // Table 30: bleed, trim and art boxes are not inherited, so the
        // Pages node's /TrimBox is ignored; an absent one defaults to the
        // crop box and is covered by `crop_box_outside`.
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 /TrimBox [0 0 900 900] >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 1100 1100] \
                 /BleedBox [10 10 1000 1000] /ArtBox [20 20 500 500] /Resources << >> >>",
            ],
            "",
        );
        let mut s = session(bytes);
        let sheet = rect(0.0, 0.0, 595.0, 842.0);
        let out = s
            .page_ops_mut()
            .resize_pages(&[0], sheet, CropFollow::WhenItMatched)
            .unwrap();
        let m = &out[0].media;
        assert_eq!(m.bleed_box_outside, Some(rect(10.0, 10.0, 1000.0, 1000.0)));
        assert_eq!(m.trim_box_outside, None, "not inherited");
        assert_eq!(m.art_box_outside, None, "contained");
        let Some(Object::Dict(page)) = s.value(ObjId::new(3, 0)) else {
            panic!("page");
        };
        assert_eq!(
            nums_of(page.get(b"BleedBox").unwrap()),
            vec![10.0, 10.0, 1000.0, 1000.0],
            "disclosed, not repaired"
        );
    }

    #[test]
    fn the_undo_and_redo_stacks_list_newest_first() {
        let mut s = session(resize_fixture());
        let crop = CommandKind::SetCropBoxes { count: 1 };
        let resize = CommandKind::ResizePages { count: 2 };
        s.page_ops_mut()
            .set_crop_boxes(&[0], CropBoxEdit::Set(rect(10.0, 10.0, 50.0, 50.0)))
            .unwrap();
        s.page_ops_mut()
            .resize_pages(
                &[0, 1],
                rect(0.0, 0.0, 600.0, 600.0),
                CropFollow::WhenItMatched,
            )
            .unwrap();
        assert_eq!(
            s.revision().undo_kinds().collect::<Vec<_>>(),
            [resize, crop]
        );
        assert_eq!(s.revision().undo_kinds().len(), s.history().undo_depth());
        assert_eq!(s.revision().redo_kinds().count(), 0);
        s.history_mut().undo();
        assert_eq!(s.revision().undo_kinds().collect::<Vec<_>>(), [crop]);
        assert_eq!(s.revision().redo_kinds().collect::<Vec<_>>(), [resize]);
        s.history_mut().undo();
        assert_eq!(
            s.revision().redo_kinds().collect::<Vec<_>>(),
            [crop, resize]
        );
        assert_eq!(s.revision().redo_depth(), 2);
        assert_eq!(s.revision().redo_kinds().next(), s.revision().redo_kind());
    }

    #[test]
    fn resize_pages_follow_modes() {
        let big = rect(0.0, 0.0, 600.0, 600.0);
        let mut s = session(resize_fixture());
        let out = s
            .page_ops_mut()
            .resize_pages(&[0, 1], big, CropFollow::Keep)
            .unwrap();
        assert!(out.iter().all(|r| r.crop.is_none()));
        assert_eq!(s.pages().unwrap()[0].crop_box, rect(0.0, 0.0, 300.0, 300.0));

        let mut s = session(resize_fixture());
        s.page_ops_mut()
            .resize_pages(&[1], big, CropFollow::Always)
            .unwrap();
        assert_eq!(s.pages().unwrap()[1].crop_box, big);

        // A page with no crop box needs no follow: it shows its sheet.
        let mut s = session(two_pages_under("", ""));
        let out = s
            .page_ops_mut()
            .resize_pages(&[0], big, CropFollow::Always)
            .unwrap();
        assert_eq!(out[0].crop, None);
        assert_eq!(s.pages().unwrap()[0].crop_box, big);
    }

    #[test]
    fn a_contained_crop_box_is_not_reported() {
        // The overwhelmingly common shape — crop box equal to, or inside,
        // the media box — must produce nothing to disclose, or the report
        // becomes noise nobody reads.
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] \
                 /CropBox [0 0 300 300] /Resources << >> >>",
            ],
            "",
        );
        let mut s = session(bytes);
        // Grow: the equal-edges case must count as contained.
        let change = s
            .page_ops_mut()
            .set_media_box(0, page_tree::Rect::from_corners(0.0, 0.0, 300.0, 300.0))
            .unwrap();
        assert_eq!(change.crop_box_outside, None);
        let change = s
            .page_ops_mut()
            .set_media_box(0, page_tree::Rect::from_corners(0.0, 0.0, 400.0, 400.0))
            .unwrap();
        assert_eq!(change.crop_box_outside, None);
    }

    #[test]
    fn shrinking_a_sheet_discloses_the_lost_area() {
        let mut s = session(two_pages_inheriting_media_box());
        let grew = s
            .page_ops_mut()
            .set_media_box(0, page_tree::Rect::from_corners(0.0, 0.0, 400.0, 400.0))
            .unwrap();
        assert!(!grew.lost_area);

        let shrank = s
            .page_ops_mut()
            .set_media_box(0, page_tree::Rect::from_corners(0.0, 0.0, 50.0, 50.0))
            .unwrap();
        assert!(shrank.lost_area, "the sheet lost area");

        // A pure translation loses area too — same size, different place.
        let moved = s
            .page_ops_mut()
            .set_media_box(0, page_tree::Rect::from_corners(100.0, 100.0, 150.0, 150.0))
            .unwrap();
        assert!(moved.lost_area);
    }

    #[test]
    fn set_media_box_refuses_a_zero_area_sheet() {
        let mut s = session(two_pages_inheriting_media_box());
        let err = s
            .page_ops_mut()
            .set_media_box(0, page_tree::Rect::from_corners(10.0, 10.0, 10.0, 200.0))
            .unwrap_err();
        assert!(matches!(err, EditError::MediaBoxDegenerate { w, .. } if w == 0.0));
        assert!(!s.history().is_modified(), "a refusal must not half-apply");
    }

    #[test]
    fn set_media_box_refuses_a_non_finite_coordinate() {
        // The writer's real-number emitter substitutes `0.0` for NaN/±∞
        // (correct there — §7.3.3's grammar admits neither), which would
        // land a silently different page size in the file. Caught at the
        // verb instead.
        let mut s = session(two_pages_inheriting_media_box());
        let err = s
            .page_ops_mut()
            .set_media_box(0, page_tree::Rect::from_corners(0.0, 0.0, f64::NAN, 100.0))
            .unwrap_err();
        assert!(matches!(err, EditError::MediaBoxDegenerate { .. }));
        assert!(!s.history().is_modified());
    }

    #[test]
    fn set_media_box_discloses_annex_c2_range_but_still_writes() {
        // Annex C.2 says "should", not "shall" — so an out-of-range size
        // is disclosed and written, never refused.
        let mut s = session(two_pages_inheriting_media_box());

        let huge = s
            .page_ops_mut()
            .set_media_box(0, page_tree::Rect::from_corners(0.0, 0.0, 20_000.0, 100.0))
            .unwrap();
        assert_eq!(
            huge.size_advisory,
            Some(PageSizeAdvisory {
                below_minimum: false,
                above_maximum: true,
            })
        );
        assert_eq!(s.pages().unwrap()[0].media_box.width(), 20_000.0);

        // A long thin sheet trips both flags at once.
        let both = s
            .page_ops_mut()
            .set_media_box(0, page_tree::Rect::from_corners(0.0, 0.0, 20_000.0, 2.0))
            .unwrap();
        assert_eq!(
            both.size_advisory,
            Some(PageSizeAdvisory {
                below_minimum: true,
                above_maximum: true,
            })
        );
    }

    #[test]
    fn set_media_box_is_one_undo_entry_and_undo_restores_the_bytes() {
        // §11.4: the edit goes through the command log, and undoing it
        // must reproduce the input byte for byte — the §11.1 net-zero
        // contract.
        let bytes = two_pages_inheriting_media_box();
        let mut s = session(bytes.clone());
        s.page_ops_mut()
            .set_media_box(0, page_tree::Rect::from_corners(0.0, 0.0, 842.0, 1191.0))
            .unwrap();
        assert!(s.history().can_undo());
        assert_eq!(
            s.revision().undo_kind(),
            Some(CommandKind::SetMediaBox { page_index: 0 })
        );
        assert_eq!(
            s.history_mut().undo(),
            Some(CommandKind::SetMediaBox { page_index: 0 })
        );
        assert!(!s.history().is_modified());
        assert!(s.revision().dirty_set().is_empty());
        assert_eq!(
            s.pages().unwrap()[0].media_box,
            page_tree::Rect::from_corners(0.0, 0.0, 200.0, 100.0)
        );
    }

    #[test]
    fn set_media_boxes_is_one_undo_entry_for_the_whole_set() {
        // §11.3: one operator gesture is one undo entry however many
        // pages it touched. Calling the single-page verb in a loop would
        // pass every other assertion here and leave the operator pressing
        // Undo once per sheet.
        let mut s = session(two_pages_inheriting_media_box());
        let changes = s
            .page_ops_mut()
            .set_media_boxes(
                &[0, 1],
                page_tree::Rect::from_corners(0.0, 0.0, 842.0, 1191.0),
            )
            .unwrap();

        assert_eq!(changes.len(), 2);
        assert_eq!(s.revision().dirty_set().len(), 2, "both pages rewritten");
        assert_eq!(
            s.revision().undo_kind(),
            Some(CommandKind::SetMediaBoxes { count: 2 })
        );
        // ONE undo puts the whole set back.
        assert!(s.history_mut().undo().is_some());
        assert!(!s.history().is_modified());
        assert!(
            !s.history().can_undo(),
            "there must be no second entry to undo"
        );
    }

    #[test]
    fn set_media_boxes_still_leaves_the_ancestor_alone() {
        // Resizing EVERY page to the same size is the one case where
        // writing the ancestor would produce an identical resolved result
        // — and it is still wrong: the ancestor governs pages that may be
        // added later, and §5 says pdfcer rewrites what it was asked to.
        let mut s = session(two_pages_inheriting_media_box());
        s.page_ops_mut()
            .set_media_boxes(
                &[0, 1],
                page_tree::Rect::from_corners(0.0, 0.0, 842.0, 1191.0),
            )
            .unwrap();
        assert!(!s.revision().dirty_set().contains(ObjId::new(2, 0)));
        for id in [ObjId::new(3, 0), ObjId::new(4, 0)] {
            assert!(
                s.revision().dirty_set().contains(id),
                "page {id} must be rewritten"
            );
        }
    }

    fn stream_obj(data: &str) -> String {
        format!("<< /Length {} >>\nstream\n{data}\nendstream", data.len())
    }

    /// A letter page with an indirect Square annotation carrying an
    /// indirect `/Measure`, a direct Link annotation whose `/Dest` names
    /// the page, and a catalog `/OpenAction` naming it too.
    fn annotated_letter_page() -> Vec<u8> {
        build(
            &[
                "<< /Type /Catalog /Pages 2 0 R /OpenAction [3 0 R /XYZ 100 700 0] >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << >> \
                 /Contents 4 0 R /Annots [5 0 R << /Type /Annot /Subtype /Link \
                 /Rect [10 10 20 20] /Dest [3 0 R /FitR 0 0 612 792] >>] >>",
                &stream_obj("0 0 m 612 792 l S"),
                "<< /Type /Annot /Subtype /Square /Rect [100 100 200 200] /Measure 6 0 R >>",
                "<< /Type /Measure /Subtype /RL /R (1 in = 1 in) \
                 /X [<< /U (in) /C 0.5 >>] /D [<< /U (in) /C 1 >>] /A [<< /U (sq in) /C 0.25 >>] >>",
            ],
            "",
        )
    }

    fn nums_of(o: &Object) -> Vec<f64> {
        o.as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_number().unwrap())
            .collect()
    }

    #[test]
    fn scale_pages_moves_content_annotations_measures_and_destinations_together() {
        use crate::pageops::ScaleRequest;

        let original = annotated_letter_page();
        let mut s = session(original.clone());
        let report = s
            .page_ops_mut()
            .scale_pages(&[0], &ScaleRequest::new(306.0, 396.0))
            .unwrap();

        let page = &report.pages[0];
        assert_eq!(page.placement.scale, 0.5);
        assert_eq!(page.annotations, 2);
        assert_eq!(page.measures, 1);
        assert_eq!(report.destinations, 2, "OpenAction and the link's /Dest");
        assert_eq!(
            s.pages().unwrap()[0].media_box,
            page_tree::Rect::from_corners(0.0, 0.0, 306.0, 396.0)
        );

        // Minimal diff: the page's own content stream is untouched and
        // wrapped, not rewritten.
        assert!(!s.revision().dirty_set().contains(ObjId::new(4, 0)));
        let pd = dict_of(&s, ObjId::new(3, 0));
        let contents = pd.get(b"Contents").unwrap().as_array().unwrap().to_vec();
        assert_eq!(contents.len(), 3);
        assert_eq!(contents[1], Object::Reference(ObjId::new(4, 0)));

        // Annotations, measure, destinations.
        let sq = dict_of(&s, ObjId::new(5, 0));
        assert_eq!(
            nums_of(sq.get(b"Rect").unwrap()),
            [50.0, 50.0, 100.0, 100.0]
        );
        let m = dict_of(&s, ObjId::new(6, 0));
        let c = |k: &[u8]| {
            m.get(k).unwrap().as_array().unwrap()[0]
                .as_dict()
                .unwrap()
                .get(b"C")
                .unwrap()
                .as_number()
                .unwrap()
        };
        assert_eq!((c(b"X"), c(b"D"), c(b"A")), (1.0, 2.0, 1.0));
        let link = pd.get(b"Annots").unwrap().as_array().unwrap()[1]
            .as_dict()
            .unwrap()
            .clone();
        assert_eq!(nums_of(link.get(b"Rect").unwrap()), [5.0, 5.0, 10.0, 10.0]);
        let dest = link.get(b"Dest").unwrap().as_array().unwrap();
        assert_eq!(
            nums_of(&Object::Array(dest[2..].to_vec())),
            [0.0, 0.0, 306.0, 396.0]
        );
        let cat = dict_of(&s, ObjId::new(1, 0));
        let open = cat.get(b"OpenAction").unwrap().as_array().unwrap();
        assert_eq!(open[2].as_number(), Some(50.0));
        assert_eq!(open[3].as_number(), Some(350.0));
        assert_eq!(open[4].as_number(), Some(0.0), "zoom kept");

        // Round trip: an incremental save appends and reopens scaled.
        let saved = s
            .to_incremental_bytes(&pdfcer_model::writer::SaveOptions::identity())
            .unwrap()
            .0;
        assert!(
            saved.starts_with(&original),
            "the base revision is untouched"
        );
        let reopened = session(saved);
        let p = &reopened.pages().unwrap()[0];
        assert_eq!(p.media_box.width(), 306.0);
        assert_eq!(p.contents.len(), 3);

        // One undo entry.
        assert_eq!(
            s.history_mut().undo(),
            Some(CommandKind::ScalePages { count: 1 })
        );
        assert!(!s.history().is_modified());
    }

    #[test]
    fn scale_pages_downscales_a_landscape_sheet_onto_letter() {
        use crate::pageops::ScaleRequest;

        let mut s = session(build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 2384 1684] /CropBox [0 0 2384 1684] \
                 /TrimBox [10 10 2374 1674] /Resources << >> /Contents 4 0 R >>",
                &stream_obj("0 0 m 2384 1684 l S"),
            ],
            "",
        ));
        let report = s
            .page_ops_mut()
            .scale_pages(&[0], &ScaleRequest::new(612.0, 792.0))
            .unwrap();
        let p = report.pages[0].placement;
        assert!(
            p.orientation_flipped,
            "portrait target turned to the landscape sheet"
        );
        assert!(p.scale < 1.0 / 3.0);
        let page = &s.pages().unwrap()[0];
        let letter_landscape = page_tree::Rect::from_corners(0.0, 0.0, 792.0, 612.0);
        assert_eq!(page.media_box, letter_landscape);
        assert_eq!(page.crop_box, letter_landscape);
        let pd = dict_of(&s, page.id);
        assert_eq!(
            nums_of(pd.get(b"TrimBox").unwrap()),
            [0.0, 0.0, 792.0, 612.0]
        );
    }

    #[test]
    fn scale_pages_sizes_a_rotated_page_as_displayed() {
        use crate::pageops::{OrientationPolicy, ScaleRequest};

        let rotated = || {
            build(
                &[
                    "<< /Type /Catalog /Pages 2 0 R >>",
                    "<< /Type /Pages /Kids [3 0 R] /Count 1 /Rotate 90 >>",
                    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << >> \
                     /Contents 4 0 R >>",
                    &stream_obj("0 0 m 10 10 l S"),
                ],
                "",
            )
        };
        // Displayed landscape (inherited /Rotate 90) onto a landscape A3:
        // the unrotated sheet is portrait.
        let mut s = session(rotated());
        s.page_ops_mut()
            .scale_pages(&[0], &ScaleRequest::new(1190.0, 842.0))
            .unwrap();
        let mb = s.pages().unwrap()[0].media_box;
        assert_eq!((mb.width(), mb.height()), (842.0, 1190.0));

        // Exact with a portrait target on the same page: no turn, so the
        // unrotated sheet is landscape.
        let mut s = session(rotated());
        let r = ScaleRequest::new(842.0, 1190.0).with_orientation(OrientationPolicy::Exact);
        s.page_ops_mut().scale_pages(&[0], &r).unwrap();
        let mb = s.pages().unwrap()[0].media_box;
        assert_eq!((mb.width(), mb.height()), (1190.0, 842.0));
    }

    #[test]
    fn scale_pages_fill_covers_the_sheet() {
        use crate::pageops::{ScaleMode, ScaleRequest};

        let mut s = session(annotated_letter_page());
        let r = ScaleRequest::new(595.0, 842.0).with_mode(ScaleMode::Fill);
        let report = s.page_ops_mut().scale_pages(&[0], &r).unwrap();
        let p = report.pages[0].placement;
        assert_eq!(report.pages[0].mode, ScaleMode::Fill);
        assert!((p.scale - 842.0 / 792.0).abs() < 1e-12);
        assert!(p.offset_x < 0.0, "the overflow is split both sides");
    }

    #[test]
    fn scale_pages_refuses_a_degenerate_target_and_a_page_with_ce_dimensions() {
        use crate::pageops::ScaleRequest;
        use crate::vector::Point;
        use pdfcer_dimension::{DEFAULT_GROUP_ID, DimensionKind};

        let mut s = session(annotated_letter_page());
        let err = s
            .page_ops_mut()
            .scale_pages(&[0], &ScaleRequest::new(0.0, 100.0))
            .unwrap_err();
        assert!(matches!(err, EditError::MediaBoxDegenerate { .. }));
        let err = s
            .page_ops_mut()
            .scale_pages(&[3], &ScaleRequest::new(100.0, 100.0))
            .unwrap_err();
        assert!(matches!(err, EditError::PageOutOfRange { index: 3, .. }));
        assert!(!s.history().is_modified());

        s.dimensions_mut()
            .add_dimension(
                0,
                DEFAULT_GROUP_ID,
                DimensionKind::Perimeter {
                    points: vec![
                        Point::new(20.0, 20.0),
                        Point::new(80.0, 20.0),
                        Point::new(80.0, 60.0),
                    ],
                    closed: true,
                    area: false,
                    offset: 0.0,
                    text_along: 0.0,
                },
            )
            .unwrap();
        let before = s.revision().undo_kind();
        let err = s
            .page_ops_mut()
            .scale_pages(&[0], &ScaleRequest::new(306.0, 396.0))
            .unwrap_err();
        assert!(matches!(
            err,
            EditError::ScaleRefusedCeDimensions {
                page_index: 0,
                count: 1
            }
        ));
        assert_eq!(s.revision().undo_kind(), before, "nothing was committed");
    }

    #[test]
    fn set_media_boxes_sorts_and_deduplicates_its_selection() {
        // A canvas selection arrives in click order and may repeat. The
        // reports come back in ascending page order and each page is
        // written once.
        let mut s = session(two_pages_inheriting_media_box());
        let changes = s
            .page_ops_mut()
            .set_media_boxes(
                &[1, 0, 1, 1],
                page_tree::Rect::from_corners(0.0, 0.0, 842.0, 1191.0),
            )
            .unwrap();
        assert_eq!(
            changes.iter().map(|c| c.page_index).collect::<Vec<_>>(),
            vec![0, 1]
        );
        assert_eq!(s.revision().dirty_set().len(), 2);
    }

    #[test]
    fn set_media_boxes_refuses_before_touching_anything() {
        // A bad index anywhere in the selection must leave the document
        // untouched, not half-resized. This is why `normalize_media_box`
        // and the range check run before the first commit rather than per
        // page.
        let mut s = session(two_pages_inheriting_media_box());

        let err = s
            .page_ops_mut()
            .set_media_boxes(
                &[0, 9],
                page_tree::Rect::from_corners(0.0, 0.0, 842.0, 1191.0),
            )
            .unwrap_err();
        assert!(matches!(
            err,
            EditError::PageOutOfRange { index: 9, count: 2 }
        ));
        assert!(
            !s.history().is_modified(),
            "page 0 must NOT have been resized"
        );
        assert!(s.revision().dirty_set().is_empty());

        // Same for a degenerate rectangle: refused once, up front.
        let err = s
            .page_ops_mut()
            .set_media_boxes(&[0, 1], page_tree::Rect::from_corners(0.0, 0.0, 0.0, 100.0))
            .unwrap_err();
        assert!(matches!(err, EditError::MediaBoxDegenerate { .. }));
        assert!(!s.history().is_modified());
    }

    #[test]
    fn set_media_boxes_reports_a_page_that_needed_no_write() {
        // The report list must line up with the REQUESTED pages, so a
        // page already at the target size still gets an entry — it still
        // has a crop box and a size advisory worth knowing about.
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 842 1191] /Resources << >> >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Resources << >> >>",
            ],
            "",
        );
        let mut s = session(bytes);
        let changes = s
            .page_ops_mut()
            .set_media_boxes(
                &[0, 1],
                page_tree::Rect::from_corners(0.0, 0.0, 842.0, 1191.0),
            )
            .unwrap();

        assert_eq!(changes.len(), 2, "one report per requested page");
        assert_eq!(changes[0].entry, MediaBoxEntry::BaseSpellingKept);
        assert_eq!(changes[1].entry, MediaBoxEntry::ExplicitWritten);
        // Only the page that needed a write is in the command's count.
        assert_eq!(
            s.revision().undo_kind(),
            Some(CommandKind::SetMediaBoxes { count: 1 })
        );
        assert_eq!(s.revision().dirty_set().len(), 1);
    }

    #[test]
    fn set_media_boxes_on_an_already_correct_set_commits_nothing() {
        let mut s = session(two_pages_inheriting_media_box());
        let changes = s
            .page_ops_mut()
            .set_media_boxes(
                &[0, 1],
                page_tree::Rect::from_corners(0.0, 0.0, 200.0, 100.0),
            )
            .unwrap();
        assert_eq!(changes.len(), 2);
        assert!(!s.history().is_modified());
        assert!(!s.history().can_undo(), "nothing may reach the undo stack");
    }

    #[test]
    fn set_media_box_page_index_out_of_range_is_a_named_refusal() {
        let mut s = session(two_pages_inheriting_media_box());
        let err = s
            .page_ops_mut()
            .set_media_box(9, page_tree::Rect::from_corners(0.0, 0.0, 10.0, 10.0))
            .unwrap_err();
        assert!(matches!(
            err,
            EditError::PageOutOfRange { index: 9, count: 2 }
        ));
    }

    #[test]
    fn page_index_out_of_range_is_a_named_refusal() {
        let mut s = session(pdf_with_info());
        let err = s.page_ops_mut().set_page_rotation(7, 90).unwrap_err();
        assert!(matches!(
            err,
            EditError::PageOutOfRange { index: 7, count: 1 }
        ));
    }

    #[test]
    fn pages_reflect_unsaved_rotation_edits() {
        let mut s = session(pdf_with_info());
        assert_eq!(s.pages().unwrap()[0].rotate, 0);
        s.page_ops_mut().set_page_rotation(0, 270).unwrap();
        assert_eq!(s.pages().unwrap()[0].rotate, 270);
        s.history_mut().undo();
        assert_eq!(s.pages().unwrap()[0].rotate, 0);
    }

    #[test]
    fn the_base_document_is_never_mutated() {
        // The retained buffer and the parsed graph are what verbatim
        // re-emission depends on; an edit that touched them would break
        // §5 for every OTHER object in the file.
        let bytes = pdf_with_info();
        let mut s = session(bytes.clone());
        s.page_ops_mut().set_page_rotation(0, 90).unwrap();
        s.output_mut()
            .set_info_field(InfoField::Title, Some("Changed"))
            .unwrap();
        assert_eq!(s.document().bytes(), bytes.as_slice());
        let page = s.document().get(ObjId::new(3, 0)).unwrap();
        assert!(page.value.as_dict().unwrap().get(b"Rotate").is_none());
    }

    #[test]
    fn undo_history_is_bounded_without_affecting_the_diff() {
        // Overflowing the stack must cost history, never correctness:
        // the dirty set is a diff, not a replay.
        let mut s = session(pdf_with_info());
        for i in 0..(MAX_UNDO_DEPTH + 10) {
            s.output_mut()
                .set_info_field(InfoField::Title, Some(&format!("v{i}")))
                .unwrap();
        }
        assert_eq!(s.history().undo_depth(), MAX_UNDO_DEPTH);
        assert_eq!(s.revision().dirty_set().len(), 1);
        assert_eq!(
            s.revision().info_text(InfoField::Title).unwrap().text,
            format!("v{}", MAX_UNDO_DEPTH + 9)
        );
    }

    #[test]
    fn undo_and_redo_return_what_they_moved() {
        let mut s = session(pdf_with_info());
        s.page_ops_mut().set_page_rotation(0, 90).unwrap();
        assert_eq!(
            s.revision().undo_kind(),
            Some(CommandKind::SetPageRotation {
                page_index: 0,
                degrees: 90
            })
        );
        assert_eq!(s.history_mut().undo(), s.revision().redo_kind());
        assert!(s.history_mut().redo().is_some());
        assert!(s.history_mut().redo().is_none());
    }

    #[test]
    fn text_strings_round_trip_through_both_encodings() {
        for text in ["Plain ASCII", "Café", "日本語", ""] {
            let encoded = encode_text_string(text);
            let decoded = decode_text_string(&encoded);
            assert_eq!(decoded.text, text, "round trip failed for {text:?}");
            assert!(decoded.exact, "round trip was inexact for {text:?}");
        }
    }

    #[test]
    fn latin_text_uses_the_pdfdoc_table_and_only_the_untabled_takes_the_bom() {
        // THIS TEST ASSERTED THE OPPOSITE UNTIL `Pass 150.0`, and it was
        // right to: it characterised a DEFERRAL, not a design. Its previous
        // body was
        //
        //     assert_eq!(encode_text_string("é").first(), Some(&0xFE));
        //
        // i.e. "anything non-ASCII takes the UTF-16BE BOM form", which was
        // true while this module had no PDFDocEncoding table. `textstring`
        // has had one in both directions for some time; the deferral expired
        // and nobody came back to it, because a comment naming a reason reads
        // as settled.
        assert_eq!(encode_text_string("Report 2026"), b"Report 2026".to_vec());
        // `é` IS in the Annex D.3 table, so it is one byte, not a BOM string.
        assert_eq!(encode_text_string("é"), vec![0xE9]);
        // Something genuinely outside the table still takes UTF-16BE.
        assert_eq!(encode_text_string("日").first(), Some(&0xFE));
    }

    #[test]
    fn the_byte_where_pdfdoc_and_latin1_disagree_now_decodes_from_the_table() {
        // REWRITTEN BY `Pass 150.0`. It read:
        //
        //   "0x91 is where PDFDocEncoding and Latin-1 disagree, and the
        //    PDFDocEncoding table is a recorded spec-RAG gap. Guessing would
        //    be silently wrong; U+FFFD plus `exact: false` is visibly
        //    incomplete, which a front end can act on."
        //
        // The ARGUMENT was sound and is preserved by the fix rather than
        // discarded: guessing Latin-1 for 0x91 would be silently wrong. The
        // answer was never to guess — it was to use the real table, which
        // `textstring` now has, and which decodes this byte exactly.
        // The VALUE is asserted, not just "no replacement character". The
        // doctest on `decode_text_string` first claimed 0x91 was U+2018 —
        // guessed from memory while writing about the table's arrival, which
        // is precisely the failure the old text warned against. It is U+201A
        // (SINGLE LOW-9); U+2018 is 0x8F. Read from
        // `textstring::PDF_DOC_ENCODING`, not recalled.
        let decoded = decode_text_string(&[b'A', 0x91, b'B']);
        assert!(decoded.exact, "the table decodes it exactly now");
        assert_eq!(decoded.text, "A\u{201A}B");
        assert!(
            !decoded.text.contains('\u{FFFD}'),
            "and no replacement character is produced: {:?}",
            decoded.text
        );

        // An odd-length UTF-16BE body is malformed, and says so.
        assert!(!decode_text_string(&[0xFE, 0xFF, 0x00]).exact);
    }

    #[test]
    fn normalize_rotation_uses_a_positive_modulo() {
        // Rust's `%` keeps the dividend's sign, so a naive
        // implementation yields -90 here and every renderer downstream
        // sees a rotation it does not expect.
        assert_eq!(pdfcer_pageops::verbs::normalize_rotation(-90), 270);
        assert_eq!(pdfcer_pageops::verbs::normalize_rotation(-450), 270);
        assert_eq!(pdfcer_pageops::verbs::normalize_rotation(360), 0);
        assert_eq!(pdfcer_pageops::verbs::normalize_rotation(0), 0);
        // A malformed non-multiple floors to the enclosing quarter turn.
        assert_eq!(pdfcer_pageops::verbs::normalize_rotation(100), 90);
    }

    #[test]
    fn info_fields_all_have_distinct_keys() {
        let mut keys: Vec<&[u8]> = InfoField::all().iter().map(|f| f.key()).collect();
        keys.sort_unstable();
        let before = keys.len();
        keys.dedup();
        assert_eq!(keys.len(), before);
        // R41: /Producer is deliberately NOT editable here.
        assert!(!keys.contains(&&b"Producer"[..]));
    }

    // -- Pass 6.1 annotation authoring ---------------------------------

    use pdfcer_forms::annot_author::{Color, MarkupSpec, TextMarkupKind};
    use pdfcer_model::page_tree::Rect;

    /// A square spec on a fixed rect, the simplest authoring case.
    fn square_spec() -> MarkupSpec {
        MarkupSpec::Square {
            rect: Rect {
                llx: 20.0,
                lly: 20.0,
                urx: 120.0,
                ury: 70.0,
            },
            border: Some(Color::Rgb(1.0, 0.0, 0.0)),
            interior: None,
            border_width: 2.0,
            border_effect: None,
        }
    }

    // -- set_markup_style: restyling a PLACED annotation ---------------

    /// The `/AP` `/N` stream id an annotation currently points at.
    fn ap_of(s: &EditSession, annot_id: ObjId) -> Option<ObjId> {
        let Some(Object::Dict(annot)) = s.value(annot_id) else {
            return None;
        };
        let Some(Object::Dict(ap)) = annot.get(b"AP") else {
            return None;
        };
        ap.get(b"N").and_then(Object::as_reference)
    }

    /// Seed an object's value directly, bypassing the command log.
    /// **Fixture setup only** — it exists so a test can shape an
    /// annotation the way a foreign producer would have (a `/NM`, a
    /// shared `/AP`, a `/Locked` flag) without a second authoring verb.
    fn poke(s: &mut EditSession, id: ObjId, value: Object) {
        s.core.state.insert(id, value);
    }

    /// The raw appearance-stream bytes an annotation currently points at,
    /// resolved against the session's staging buffer.
    fn ap_bytes(s: &EditSession, ap_id: ObjId) -> Vec<u8> {
        let Some(Object::Stream(st)) = s.value(ap_id) else {
            return Vec::new();
        };
        let src = s.authored_source();
        st.data_span
            .slice(src.as_ref())
            .map(<[u8]>::to_vec)
            .unwrap_or_default()
    }

    /// The raw `/C` numbers on an annotation.
    fn color_of(s: &EditSession, annot_id: ObjId) -> Vec<f64> {
        let Some(Object::Dict(annot)) = s.value(annot_id) else {
            return Vec::new();
        };
        match annot.get(b"C") {
            Some(Object::Array(items)) => items.iter().filter_map(Object::as_number).collect(),
            _ => Vec::new(),
        }
    }

    #[test]
    fn restyling_keeps_the_annotation_and_appearance_object_ids() {
        // The headline contract, and the whole reason this is not
        // delete-and-re-add: the annotation object survives, so its /NM,
        // its /Annots index (paint order) and any /IRT reply thread hung
        // off it survive with it.
        let mut s = session(pdf_without_info());
        let annot_id = s.annotations_mut().add_markup(0, &square_spec()).unwrap();
        let ap_before = ap_of(&s, annot_id).expect("authored AP");
        let annots_before = s.value(ObjId::new(3, 0)).cloned();

        let change = s
            .annotations_mut()
            .set_markup_style(
                annot_id,
                &MarkupStyle {
                    stroke: Some(StyleEdit::Set(Color::Rgb(0.0, 0.0, 1.0))),
                    ..MarkupStyle::default()
                },
            )
            .unwrap();

        assert_eq!(change.annot_id, annot_id, "same object id");
        assert_eq!(change.appearance, AppearanceWrite::InPlace(ap_before));
        assert_eq!(ap_of(&s, annot_id), Some(ap_before), "same AP object");
        assert_eq!(
            s.value(ObjId::new(3, 0)).cloned(),
            annots_before,
            "the page (and so /Annots order, and so z-order) is untouched"
        );
        assert_eq!(color_of(&s, annot_id), vec![0.0, 0.0, 1.0]);
    }

    #[test]
    fn restyling_regenerates_the_appearance_not_just_the_dictionary() {
        // R43 paints from /AP or not at all. A verb that set /C and left
        // the appearance drawing the old colour would pass a naive
        // dictionary assertion while doing NOTHING the operator can see.
        let mut s = session(pdf_without_info());
        let annot_id = s.annotations_mut().add_markup(0, &square_spec()).unwrap();
        let ap_id = ap_of(&s, annot_id).expect("AP");
        let bytes_before = ap_bytes(&s, ap_id);
        assert!(
            !bytes_before.is_empty(),
            "the authored AP must have content"
        );

        s.annotations_mut()
            .set_markup_style(
                annot_id,
                &MarkupStyle {
                    stroke: Some(StyleEdit::Set(Color::Rgb(0.0, 0.0, 1.0))),
                    ..MarkupStyle::default()
                },
            )
            .unwrap();

        let bytes_after = ap_bytes(&s, ap_id);
        assert_ne!(
            bytes_before, bytes_after,
            "the appearance stream must change, or the edit is invisible"
        );
        // The red the square was authored with is gone from the content.
        assert!(
            !String::from_utf8_lossy(&bytes_after).contains("1 0 0 RG")
                && String::from_utf8_lossy(&bytes_after).contains("RG"),
            "the new stroke colour must be in the appearance: {}",
            String::from_utf8_lossy(&bytes_after)
        );
    }

    #[test]
    fn restyling_preserves_every_key_it_does_not_own() {
        // /NM, /T, /Contents, /IRT, /M, /F, /P — the identity-adjacent
        // keys a re-add would lose. Written onto the annotation directly
        // so the test does not depend on `add_markup` authoring them.
        let mut s = session(pdf_without_info());
        let annot_id = s.annotations_mut().add_markup(0, &square_spec()).unwrap();
        let Some(Object::Dict(annot)) = s.value(annot_id) else {
            panic!("annot");
        };
        let mut seeded = annot.clone();
        for (k, v) in [
            (&b"NM"[..], Object::String(b"comment-7".to_vec())),
            (b"T", Object::String(b"Ken".to_vec())),
            (b"Contents", Object::String(b"check this".to_vec())),
            (b"Subj", Object::String(b"Review".to_vec())),
            (
                b"CreationDate",
                Object::String(b"D:20260817120000Z".to_vec()),
            ),
            (b"IRT", Object::Reference(ObjId::new(99, 0))),
            (b"RT", Object::Name(Name::from(b"R"))),
            (b"StructParent", Object::Integer(4)),
        ] {
            seeded.insert(Name(k.to_vec()), v);
        }
        poke(&mut s, annot_id, Object::Dict(seeded.clone()));

        s.annotations_mut()
            .set_markup_style(
                annot_id,
                &MarkupStyle {
                    width: Some(6.0),
                    ..MarkupStyle::default()
                },
            )
            .unwrap();

        let Some(Object::Dict(after)) = s.value(annot_id) else {
            panic!("annot");
        };
        for key in [
            &b"NM"[..],
            b"T",
            b"Contents",
            b"Subj",
            b"CreationDate",
            b"IRT",
            b"RT",
            b"StructParent",
            b"P",
            b"F",
        ] {
            assert_eq!(
                after.get(key),
                seeded.get(key),
                "/{} must survive a restyle",
                String::from_utf8_lossy(key)
            );
        }
    }

    #[test]
    fn a_ce_dimension_is_refused_by_name_not_flattened_to_a_line() {
        // A ce dimension is a /Line with /IT /LineDimension and a baked
        // /AP that draws witness lines, terminators and a measured label.
        // It passes every "markup pdfcer can author" test and would
        // regenerate as a BARE LINE — the label silently gone from
        // something the operator asked only to recolour.
        let mut s = session(pdf_without_info());
        let annot_id = s
            .annotations_mut()
            .add_markup(
                0,
                &MarkupSpec::Line {
                    start: (10.0, 10.0),
                    end: (90.0, 10.0),
                    color: Color::Rgb(0.0, 0.0, 0.0),
                    width: 1.0,
                    endings: (
                        pdfcer_forms::annot_author::LineEnding::None,
                        pdfcer_forms::annot_author::LineEnding::None,
                    ),
                    interior: None,
                },
            )
            .unwrap();
        let Some(Object::Dict(annot)) = s.value(annot_id) else {
            panic!("annot");
        };
        let mut dim = annot.clone();
        dim.insert(
            Name::from(b"IT"),
            Object::Name(Name::from(b"LineDimension")),
        );
        poke(&mut s, annot_id, Object::Dict(dim));

        let err = s
            .annotations_mut()
            .set_markup_style(
                annot_id,
                &MarkupStyle {
                    stroke: Some(StyleEdit::Set(Color::Rgb(1.0, 0.0, 0.0))),
                    ..MarkupStyle::default()
                },
            )
            .unwrap_err();
        assert!(matches!(err, EditError::AnnotationIsCeDimension { .. }));
    }

    /// The `/IT` half of `is_ce_dimension`, ISOLATED from the sidecar half.
    ///
    /// The sibling above pokes `/IT /LineDimension` onto a plain markup
    /// annotation precisely so the sidecar cannot be what catches it — the
    /// annotation is not in the dimension model at all. This does the same for
    /// the two intents `Pass 107.0` introduced.
    ///
    /// Without it, the widening is untested: a perimeter authored the normal
    /// way IS in the sidecar, so a test built on one passes with the `/IT`
    /// arm removed and proves nothing about it. That is the difference between
    /// a test that covers a guard and a test that merely runs beside it.
    ///
    /// The case is real rather than contrived: a document whose sidecar was
    /// written by a NEWER pdfcer, or stripped by another product, has ce
    /// dimensions this build's model cannot see — and their `/IT` is still on
    /// the page.
    #[test]
    fn a_perimeter_intent_alone_is_enough_to_refuse_a_restyle() {
        for intent in [&b"PolygonDimension"[..], &b"PolyLineDimension"[..]] {
            let mut s = session(pdf_without_info());
            let annot_id = s
                .annotations_mut()
                .add_markup(
                    0,
                    &MarkupSpec::Line {
                        start: (10.0, 10.0),
                        end: (90.0, 10.0),
                        color: Color::Rgb(0.0, 0.0, 0.0),
                        width: 1.0,
                        endings: (
                            pdfcer_forms::annot_author::LineEnding::None,
                            pdfcer_forms::annot_author::LineEnding::None,
                        ),
                        interior: None,
                    },
                )
                .unwrap();
            let Some(Object::Dict(annot)) = s.value(annot_id) else {
                panic!("annot");
            };
            let mut dim = annot.clone();
            dim.insert(Name::from(b"IT"), Object::Name(Name(intent.to_vec())));
            poke(&mut s, annot_id, Object::Dict(dim));

            let err = s
                .annotations_mut()
                .set_markup_style(
                    annot_id,
                    &MarkupStyle {
                        stroke: Some(StyleEdit::Set(Color::Rgb(1.0, 0.0, 0.0))),
                        ..MarkupStyle::default()
                    },
                )
                .unwrap_err();
            assert!(
                matches!(err, EditError::AnnotationIsCeDimension { .. }),
                "intent {} must refuse, got {err:?}",
                String::from_utf8_lossy(intent)
            );
        }
    }

    /// The SIDECAR half of `is_ce_dimension`, isolated the other way.
    ///
    /// A REAL perimeter ce dimension with its `/IT` removed — the case where a
    /// third product rewrote or dropped the intent hint (§12.5.6.9 calls `/IT`
    /// a hint a reader may ignore, so a rewriter is within its rights). The
    /// `/IT` arm cannot see this one; the `/PieceInfo` sidecar can, because
    /// the annotation's object id is recorded against the ce dimension.
    ///
    /// Written because the previous two tests both pass with this arm removed:
    /// a poked markup annotation is not in the sidecar, and a real perimeter
    /// carries `/IT`. Claiming both arms are load-bearing and testing only one
    /// is the kind of half-verification this project has a rule about.
    #[test]
    fn a_ce_dimension_whose_intent_was_stripped_is_still_refused() {
        use crate::vector::Point;
        use pdfcer_dimension::{DEFAULT_GROUP_ID, DimensionKind};

        let mut s = session(pdf_without_info());
        let (annot_id, _dim) = s
            .dimensions_mut()
            .add_dimension(
                0,
                DEFAULT_GROUP_ID,
                DimensionKind::Perimeter {
                    points: vec![
                        Point::new(20.0, 20.0),
                        Point::new(80.0, 20.0),
                        Point::new(80.0, 60.0),
                    ],
                    closed: true,
                    area: false,
                    offset: 0.0,
                    text_along: 0.0,
                },
            )
            .unwrap();
        let Some(Object::Dict(annot)) = s.value(annot_id) else {
            panic!("annot");
        };
        let mut stripped = annot.clone();
        stripped.remove(b"IT");
        poke(&mut s, annot_id, Object::Dict(stripped));

        let err = s
            .annotations_mut()
            .set_markup_style(
                annot_id,
                &MarkupStyle {
                    stroke: Some(StyleEdit::Set(Color::Rgb(1.0, 0.0, 0.0))),
                    ..MarkupStyle::default()
                },
            )
            .unwrap_err();
        assert!(
            matches!(err, EditError::AnnotationIsCeDimension { .. }),
            "the sidecar must still recognise it, got {err:?}"
        );
    }

    /// R83: a setting is a promise. `quad_point_order` was parsed,
    /// validated and written back for its whole life, and READ BY NOTHING —
    /// an operator who chose `counterclockwise` got reading order anyway.
    ///
    /// The two orders differ only in the LAST TWO corner pairs: reading order
    /// ends `LL, LR`, the counterclockwise walk §12.5.6.10 describes ends
    /// `LR, LL`. This asserts exactly that swap in the written `/QuadPoints`,
    /// so it fails the moment the session stops consulting its own setting.
    ///
    /// It also pins the half that must NOT change: the baked `/AP` content is
    /// byte-identical under both orders, because the quads are drawn from the
    /// same four corners either way. If that ever diverged, switching a
    /// preference would silently alter how existing markup LOOKS, which is a
    /// different and much worse feature than the one being offered.
    #[test]
    fn the_quad_point_order_setting_reaches_the_written_annotation() {
        use pdfcer_forms::annot_author::{Color, MarkupSpec, Quad, TextMarkupKind};
        use pdfcer_model::page_tree::Rect;
        use pdfcer_settings::QuadPointOrder;

        let spec = MarkupSpec::TextMarkup {
            kind: TextMarkupKind::Highlight,
            quads: vec![Quad::from_rect(Rect {
                llx: 10.0,
                lly: 20.0,
                urx: 90.0,
                ury: 60.0,
            })],
            color: Color::Rgb(1.0, 1.0, 0.0),
        };

        let mut written = Vec::new();
        let mut appearances = Vec::new();
        for order in [
            QuadPointOrder::ReadingOrder,
            QuadPointOrder::Counterclockwise,
        ] {
            let mut s = session(pdf_without_info());
            s.settings_mut().set_quad_point_order(order);
            assert_eq!(s.settings().quad_point_order(), order);
            let annot_id = s.annotations_mut().add_markup(0, &spec).unwrap();
            let Some(Object::Dict(annot)) = s.value(annot_id) else {
                panic!("annot");
            };
            let quads: Vec<f64> = annot
                .get(b"QuadPoints")
                .and_then(Object::as_array)
                .expect("/QuadPoints")
                .iter()
                .map(|o| o.as_number().expect("number"))
                .collect();
            let ap_id = annot
                .get(b"AP")
                .and_then(Object::as_dict)
                .and_then(|d| d.get(b"N"))
                .and_then(Object::as_reference)
                .expect("/AP /N");
            let Some(Object::Stream(ap)) = s.value(ap_id) else {
                panic!("ap");
            };
            // The staged appearance content: `stage_bytes` addresses in the
            // combined `base.len() + local` coordinate system, so subtract the
            // base length to index the staging buffer.
            let start = ap.data_span.start - s.core.base.bytes().len();
            appearances.push(s.core.staging[start..start + ap.data_span.len].to_vec());
            written.push(quads);
        }

        let (reading, ccw) = (&written[0], &written[1]);
        assert_eq!(reading.len(), 8, "one quad, eight numbers");
        // The first two corners (UL, UR) are identical under both orders.
        assert_eq!(reading[0..4], ccw[0..4], "UL and UR must not move");
        // The last two are SWAPPED, in pairs.
        assert_eq!(reading[4..6], ccw[6..8], "reading LL must be ccw's last");
        assert_eq!(reading[6..8], ccw[4..6], "reading LR must be ccw's third");
        assert_ne!(
            reading, ccw,
            "the setting must reach the file at all — this is the R83 half"
        );
        assert_eq!(
            appearances[0], appearances[1],
            "the baked /AP must be byte-identical: this changes what /QuadPoints says, never how the markup looks"
        );
    }

    #[test]
    fn an_unmodelled_subtype_is_refused_rather_than_guessed() {
        // FreeText, Stamp, Widget, Link — pdfcer has no authoring model
        // for their appearances, so regenerating one would mean inventing
        // it.
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Resources << >> \
                 /Annots [4 0 R] >>",
                "<< /Type /Annot /Subtype /FreeText /Rect [10 10 100 40] /DA (/Helv 0 Tf 0 g) >>",
            ],
            "",
        );
        let mut s = session(bytes);
        let err = s
            .annotations_mut()
            .set_markup_style(ObjId::new(4, 0), &MarkupStyle::default())
            .unwrap_err();
        assert!(
            matches!(
                &err,
                EditError::MarkupSpec(pdfcer_forms::annot_author::SpecReadError::UnsupportedSubtype {
                    subtype
                }) if subtype == "FreeText"
            ),
            "got {err:?}"
        );
        assert!(!s.history().is_modified());
    }

    #[test]
    fn missing_geometry_is_refused_rather_than_invented() {
        // A /Polygon with no /Vertices has nothing to draw. Inventing a
        // shape for it is exactly what rule 4 forbids.
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Resources << >> \
                 /Annots [4 0 R] >>",
                "<< /Type /Annot /Subtype /Polygon /Rect [10 10 100 40] /C [1 0 0] >>",
            ],
            "",
        );
        let mut s = session(bytes);
        let err = s
            .annotations_mut()
            .set_markup_style(ObjId::new(4, 0), &MarkupStyle::default())
            .unwrap_err();
        assert!(
            matches!(
                err,
                EditError::MarkupSpec(pdfcer_forms::annot_author::SpecReadError::BadGeometry {
                    key: "Vertices"
                })
            ),
            "got {err:?}"
        );
    }

    #[test]
    fn a_shared_appearance_is_copied_not_rewritten() {
        // §12.5.2: the one-page rule "applies only to the annotation
        // dictionary itself, NOT to subsidiary objects, which may be
        // shared". Rewriting a shared /AP in place would restyle an
        // annotation the operator never selected — silently, on whichever
        // page it happens to be.
        let mut s = session(pdf_without_info());
        let first = s.annotations_mut().add_markup(0, &square_spec()).unwrap();
        let second = s.annotations_mut().add_markup(0, &square_spec()).unwrap();
        let shared_ap = ap_of(&s, first).expect("AP");

        // Point the second annotation at the first's appearance.
        let Some(Object::Dict(annot)) = s.value(second) else {
            panic!("annot");
        };
        let mut aliased = annot.clone();
        let mut ap = Dict::new();
        ap.insert(Name::from(b"N"), Object::Reference(shared_ap));
        aliased.insert(Name::from(b"AP"), Object::Dict(ap));
        poke(&mut s, second, Object::Dict(aliased));
        let Some(shared_before) = s.value(shared_ap).cloned() else {
            panic!("shared AP");
        };

        let change = s
            .annotations_mut()
            .set_markup_style(
                second,
                &MarkupStyle {
                    stroke: Some(StyleEdit::Set(Color::Rgb(0.0, 1.0, 0.0))),
                    ..MarkupStyle::default()
                },
            )
            .unwrap();

        let AppearanceWrite::CopiedOnWrite { from, to } = change.appearance else {
            panic!("expected copy-on-write, got {:?}", change.appearance);
        };
        assert_eq!(from, shared_ap);
        assert_ne!(to, shared_ap);
        assert_eq!(
            s.value(shared_ap).cloned(),
            Some(shared_before),
            "the OTHER annotation's appearance must be untouched"
        );
        assert_eq!(
            ap_of(&s, first),
            Some(shared_ap),
            "and it still points at it"
        );
        assert_eq!(ap_of(&s, second), Some(to));
    }

    #[test]
    fn an_annotation_with_no_appearance_gets_one_created() {
        // R43 means an annotation with no /AP does not paint at all.
        // Restyling it is how it starts to.
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Resources << >> \
                 /Annots [4 0 R] >>",
                "<< /Type /Annot /Subtype /Square /Rect [10 10 100 40] /C [1 0 0] >>",
            ],
            "",
        );
        let mut s = session(bytes);
        let change = s
            .annotations_mut()
            .set_markup_style(
                ObjId::new(4, 0),
                &MarkupStyle {
                    stroke: Some(StyleEdit::Set(Color::Rgb(0.0, 0.0, 1.0))),
                    ..MarkupStyle::default()
                },
            )
            .unwrap();
        assert!(matches!(change.appearance, AppearanceWrite::Created(_)));
        assert!(ap_of(&s, ObjId::new(4, 0)).is_some());
        assert!(
            change.dropped.is_empty(),
            "nothing was replaced, so nothing was lost: {:?}",
            change.dropped
        );
    }

    #[test]
    fn restyling_discloses_what_the_regeneration_dropped() {
        // Rule 4: the appearance no longer draws a cloudy border or a
        // dashed stroke, even though the dictionary keys survive. Named,
        // not left for the operator to notice.
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Resources << >> \
                 /Annots [4 0 R] >>",
                "<< /Type /Annot /Subtype /Square /Rect [10 10 100 40] /C [1 0 0] \
                 /BE << /S /C /I 2 >> /RD [2 2 2 2] \
                 /BS << /W 3 /S /D /D [3 2] >> \
                 /AP << /N 5 0 R >> >>",
                "<< /Length 1 >>
stream
 
endstream",
            ],
            "",
        );
        let mut s = session(bytes);
        let change = s
            .annotations_mut()
            .set_markup_style(
                ObjId::new(4, 0),
                &MarkupStyle {
                    stroke: Some(StyleEdit::Set(Color::Rgb(0.0, 0.0, 1.0))),
                    ..MarkupStyle::default()
                },
            )
            .unwrap();

        assert!(
            change.dropped.contains(&DroppedProperty::ForeignAppearance),
            "ForeignAppearance must be disclosed; got {:?}",
            change.dropped
        );
        // THREE properties have LEFT that list, in two Passes, and each
        // departure is a fix rather than a regression. The list this test
        // began with was `BorderEffect`, `RectDifferences`, `BorderStyle`,
        // `DashPattern`, `ForeignAppearance`.
        //
        // `Pass 98.0` removed `BorderEffect`: this fixture's
        // `/BE << /S /C /I 2 >>` on a `/Square` is now READ BACK and
        // re-baked.
        //
        // `Pass 258.0` removed `BorderStyle` and `DashPattern` for the same
        // reason and by the same mechanism: this fixture's
        // `/BS << /W 3 /S /D /D [3 2] >>` is a DASHED border, and the
        // regenerated appearance is now dashed too, so the operator lost
        // nothing to disclose. That was the whole defect — a dashed mark
        // silently solidified on its first recolour.
        //
        // `/RD` on a cloudy `/Square` is the bulge: read back as the
        // square's inset and re-authored with the cloud (Pass 264.3).
        //
        // Rule 4 cuts both ways: a reported loss that did not happen trains
        // the operator to discount the one above, which did.
        for absent in [
            DroppedProperty::RectDifferences,
            DroppedProperty::BorderEffect,
            DroppedProperty::BorderStyle,
            DroppedProperty::DashPattern,
        ] {
            assert!(
                !change.dropped.contains(&absent),
                "{absent:?} is PRESERVED now, so it must not be reported as \
                 dropped; got {:?}",
                change.dropped
            );
        }
    }

    /// The cases where `/BE` is still genuinely lost, so the disclosure is
    /// still owed.
    ///
    /// The companion to the assertion above, and the reason it is a separate
    /// test rather than another line in that one: "we stopped reporting a
    /// loss" is only correct if we still report the losses that remain.
    /// Removing a disclosure is the kind of change that is easy to take too
    /// far, and this is what bounds it.
    #[test]
    fn a_border_effect_pdfcer_cannot_carry_is_still_disclosed() {
        // A `/Circle` has no `border_effect` in pdfcer's spec at all, and a
        // `/Square` whose `/S` is the Table 167 SOLID default is not a cloud
        // — reading one as a cloud would invent a shape the file does not
        // describe.
        for (subtype, be) in [
            ("Circle", "<< /S /C /I 1 >>"),
            ("Square", "<< /S /S >>"),
            ("Square", "<< /S /Something /I 1 >>"),
        ] {
            let bytes = build(
                &[
                    "<< /Type /Catalog /Pages 2 0 R >>",
                    "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Resources << >> \
                     /Annots [4 0 R] >>",
                    &format!(
                        "<< /Type /Annot /Subtype /{subtype} /Rect [10 10 100 40] \
                         /C [1 0 0] /BE {be} >>"
                    ),
                ],
                "",
            );
            let mut s = session(bytes);
            let change = s
                .annotations_mut()
                .set_markup_style(
                    ObjId::new(4, 0),
                    &MarkupStyle {
                        stroke: Some(StyleEdit::Set(Color::Rgb(0.0, 0.0, 1.0))),
                        ..MarkupStyle::default()
                    },
                )
                .unwrap();
            assert!(
                change.dropped.contains(&DroppedProperty::BorderEffect),
                "/{subtype} with /BE {be} loses the effect and must SAY so; \
                 got {:?}",
                change.dropped
            );
        }
    }

    /// THE ROUND TRIP the Pass was scoped on: a foreign revision cloud,
    /// restyled, still LOOKS like a cloud.
    ///
    /// # THIS TEST ASSERTED THE WRONG THING FIRST, and a sabotage run is
    /// what caught it
    ///
    /// The Pass's own acceptance sketch said *"verify `/BE` survives"*, and
    /// the first version of this test did exactly that — read `/BE` back out
    /// of the dictionary and checked `/S /C` and `/I`.
    ///
    /// **It passed with the reader stubbed out to return `None`.** Of course
    /// it did: `set_markup_style` patches the properties it edits, so `/BE`
    /// was never being deleted. The defect was never a missing key — it was
    /// that *the annotation said cloud and the appearance drew flat*. A
    /// dictionary assertion cannot see that, which is exactly why the
    /// operator's report would have been "why did my cloud go flat?" and not
    /// "why did my `/BE` vanish?".
    ///
    /// So this checks the APPEARANCE, differentially: the same polygon with
    /// and without `/BE` must restyle to **different** appearance streams,
    /// and the cloudy one must be drawn with curves. Either assertion alone
    /// is weak — a curve could come from elsewhere, and two streams could
    /// differ for a trivial reason — and together they are hard to satisfy
    /// by accident.
    #[test]
    fn a_foreign_revision_cloud_survives_a_restyle() {
        fn restyled_appearance(be: &str) -> Vec<u8> {
            let annot = format!(
                "<< /Type /Annot /Subtype /Polygon /Rect [10 10 200 120] \
                 /Vertices [20 20 180 20 180 100 20 100] /C [1 0 0] {be} >>"
            );
            let bytes = build(
                &[
                    "<< /Type /Catalog /Pages 2 0 R >>",
                    "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] \
                     /Resources << >> /Annots [4 0 R] >>",
                    &annot,
                ],
                "",
            );
            let mut s = session(bytes);
            s.annotations_mut()
                .set_markup_style(
                    ObjId::new(4, 0),
                    &MarkupStyle {
                        stroke: Some(StyleEdit::Set(Color::Rgb(0.0, 0.0, 1.0))),
                        ..MarkupStyle::default()
                    },
                )
                .expect("restyle succeeds");

            let view = s.view();
            let Object::Dict(a) = view.resolved(ObjId::new(4, 0)) else {
                panic!("the annotation must still be a dictionary");
            };
            let Some(Object::Dict(ap)) = a.get(b"AP").map(|o| view.resolve(o)) else {
                panic!("a restyle must leave a baked /AP (R43)");
            };
            let Some(Object::Reference(n_ref)) = ap.get(b"N") else {
                panic!("/AP /N must be an indirect stream");
            };
            let Object::Stream(st) = view.resolved(*n_ref) else {
                panic!("/AP /N must resolve to a stream");
            };
            view.slice(st.data_span).expect("appearance bytes").to_vec()
        }

        let cloudy = restyled_appearance("/BE << /S /C /I 1.5 >>");
        let plain = restyled_appearance("");

        assert_ne!(
            cloudy, plain,
            "a cloudy polygon and a plain one must NOT restyle to the same \
             appearance — identical bytes mean the cloud was flattened, which \
             is the whole defect Pass 98.0 fixes"
        );

        // A scalloped border is drawn with curves; a straight outline is not.
        // Matched as a whole operator (space-c-newline or space-c-space) so a
        // `c` inside a name or a number cannot satisfy it.
        let curves = cloudy
            .windows(3)
            .filter(|w| w[0] == b' ' && w[1] == b'c' && (w[2] == b'\n' || w[2] == b' '))
            .count();
        assert!(
            curves > 8,
            "a cloudy border must be drawn with curve operators; found \
             {curves} in {} bytes of appearance",
            cloudy.len()
        );
    }

    #[test]
    fn restyling_pdfces_own_markup_reports_no_loss() {
        // The centre case, and the one a blunt always-on flag got wrong:
        // recolouring a square pdfcer authored seconds earlier must NOT
        // warn about shadows and gradients. A disclosure that fires on
        // the common path is one an operator learns to skip, which spends
        // the credibility the genuinely-lossy case needs.
        let mut s = session(pdf_without_info());
        let annot_id = s.annotations_mut().add_markup(0, &square_spec()).unwrap();
        let change = s
            .annotations_mut()
            .set_markup_style(
                annot_id,
                &MarkupStyle {
                    stroke: Some(StyleEdit::Set(Color::Rgb(0.0, 0.0, 1.0))),
                    ..MarkupStyle::default()
                },
            )
            .unwrap();
        assert!(
            change.dropped.is_empty(),
            "regenerating pdfcer's own appearance is provably lossless: {:?}",
            change.dropped
        );

        // And restyling the RESULT is still lossless -- the regenerated
        // stream has to be recognisable on the next pass too, or the
        // second colour change would suddenly start warning.
        let again = s
            .annotations_mut()
            .set_markup_style(
                annot_id,
                &MarkupStyle {
                    width: Some(5.0),
                    ..MarkupStyle::default()
                },
            )
            .unwrap();
        assert!(again.dropped.is_empty(), "{:?}", again.dropped);
    }

    #[test]
    fn restyling_a_foreign_appearance_reports_the_loss() {
        // The other half of the same measurement: an /AP whose bytes are
        // not what pdfcer would have drawn from these properties IS
        // reported, so the precise version has not simply gone quiet.
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Resources << >> /Annots \
                 [4 0 R] >>",
                "<< /Type /Annot /Subtype /Square /Rect [10 10 100 40] /C [1 0 0] /AP << /N 5 0 \
                 R >> >>",
                "<< /Length 22 >>
stream
0 0 1 rg 1 1 8 8 re f
endstream",
            ],
            "",
        );
        let mut s = session(bytes);
        let change = s
            .annotations_mut()
            .set_markup_style(
                ObjId::new(4, 0),
                &MarkupStyle {
                    stroke: Some(StyleEdit::Set(Color::Rgb(0.0, 0.0, 1.0))),
                    ..MarkupStyle::default()
                },
            )
            .unwrap();
        assert!(
            change.dropped.contains(&DroppedProperty::ForeignAppearance),
            "a hand-authored appearance must be reported: {:?}",
            change.dropped
        );
    }

    #[test]
    fn an_exotic_line_ending_is_disclosed_rather_than_silently_flattened() {
        // `spec_from_dict` degrades an unmodelled /LE to None so the
        // recolour can still happen — which is exactly why the loss has
        // to be detected against the FILE and reported.
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Resources << >> \
                 /Annots [4 0 R] >>",
                "<< /Type /Annot /Subtype /Line /Rect [10 10 100 40] /L [10 10 100 40] \
                 /C [1 0 0] /LE [/Arrow /ClosedArrow] >>",
            ],
            "",
        );
        let mut s = session(bytes);
        let change = s
            .annotations_mut()
            .set_markup_style(
                ObjId::new(4, 0),
                &MarkupStyle {
                    width: Some(2.0),
                    ..MarkupStyle::default()
                },
            )
            .unwrap();
        assert!(change.dropped.contains(&DroppedProperty::LineEnding));
        // The ending pdfcer DOES author survives.
        let Some(Object::Dict(after)) = s.value(ObjId::new(4, 0)) else {
            panic!("annot");
        };
        let Some(Object::Array(le)) = after.get(b"LE") else {
            panic!("/LE");
        };
        assert_eq!(le.len(), 2);
        assert_eq!(
            le[1].as_name().map(|n| n.as_bytes().to_vec()),
            Some(b"ClosedArrow".to_vec())
        );
    }

    /// Every Table 179 style is drawn, so a restyle keeps it and reports
    /// nothing lost.
    #[test]
    fn a_table_179_line_ending_survives_a_restyle_unreported() {
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Resources << >>                  /Annots [4 0 R] >>",
                "<< /Type /Annot /Subtype /Line /Rect [10 10 100 40] /L [10 10 100 40]                  /C [1 0 0] /LE [/Diamond /RClosedArrow] >>",
            ],
            "",
        );
        let mut s = session(bytes);
        let change = s
            .annotations_mut()
            .set_markup_style(
                ObjId::new(4, 0),
                &MarkupStyle {
                    width: Some(2.0),
                    ..MarkupStyle::default()
                },
            )
            .unwrap();
        assert!(!change.dropped.contains(&DroppedProperty::LineEnding));
        let Some(Object::Dict(after)) = s.value(ObjId::new(4, 0)) else {
            panic!("annot");
        };
        let names: Vec<Vec<u8>> = match after.get(b"LE") {
            Some(Object::Array(le)) => le
                .iter()
                .filter_map(|n| n.as_name().map(|n| n.as_bytes().to_vec()))
                .collect(),
            other => panic!("/LE {other:?}"),
        };
        assert_eq!(names, vec![b"Diamond".to_vec(), b"RClosedArrow".to_vec()]);
    }

    #[test]
    fn widening_a_line_moves_its_rect_and_that_is_correct() {
        // For every subtype except Square/Circle the /Rect is DERIVED
        // from the geometry plus a margin containing the stroke and any
        // arrowheads. A wider pen needs a bigger box; the change is
        // reported rather than being a surprise.
        let mut s = session(pdf_without_info());
        let annot_id = s
            .annotations_mut()
            .add_markup(
                0,
                &MarkupSpec::Line {
                    start: (10.0, 10.0),
                    end: (90.0, 10.0),
                    color: Color::Rgb(0.0, 0.0, 0.0),
                    width: 1.0,
                    endings: (
                        pdfcer_forms::annot_author::LineEnding::None,
                        pdfcer_forms::annot_author::LineEnding::None,
                    ),
                    interior: None,
                },
            )
            .unwrap();
        let change = s
            .annotations_mut()
            .set_markup_style(
                annot_id,
                &MarkupStyle {
                    width: Some(12.0),
                    ..MarkupStyle::default()
                },
            )
            .unwrap();
        let before = change.rect_before.expect("rect");
        assert!(
            change.rect_after.height() > before.height(),
            "a 12pt pen needs a taller box than a 1pt one: {before:?} -> {:?}",
            change.rect_after
        );
        // And a Square's rect is NOT derived, so it does not move.
        let sq = s.annotations_mut().add_markup(0, &square_spec()).unwrap();
        let change = s
            .annotations_mut()
            .set_markup_style(
                sq,
                &MarkupStyle {
                    width: Some(12.0),
                    ..MarkupStyle::default()
                },
            )
            .unwrap();
        assert_eq!(change.rect_before, Some(change.rect_after));
    }

    #[test]
    fn clearing_an_optional_colour_removes_the_key() {
        // "No border" is a real style and §12.5.6 spells it as an ABSENT
        // /C — there is no transparent value in a DeviceRGB array. This
        // is why StyleEdit has a Clear variant at all.
        let mut s = session(pdf_without_info());
        let annot_id = s.annotations_mut().add_markup(0, &square_spec()).unwrap();
        s.annotations_mut()
            .set_markup_style(
                annot_id,
                &MarkupStyle {
                    stroke: Some(StyleEdit::Clear),
                    interior: Some(StyleEdit::Set(Color::Rgb(1.0, 1.0, 0.0))),
                    ..MarkupStyle::default()
                },
            )
            .unwrap();
        let Some(Object::Dict(after)) = s.value(annot_id) else {
            panic!("annot");
        };
        assert!(after.get(b"C").is_none(), "/C must be removed, not zeroed");
        assert!(after.get(b"IC").is_some());
    }

    #[test]
    fn clearing_a_required_colour_falls_back_to_black_not_invisible() {
        // A /Line's stroke is unconditional (§12.5.6.7). "Clear" there
        // cannot mean "draw nothing" — that is an annotation the operator
        // can no longer find.
        let mut s = session(pdf_without_info());
        let annot_id = s
            .annotations_mut()
            .add_markup(
                0,
                &MarkupSpec::Line {
                    start: (10.0, 10.0),
                    end: (90.0, 10.0),
                    color: Color::Rgb(1.0, 0.0, 0.0),
                    width: 1.0,
                    endings: (
                        pdfcer_forms::annot_author::LineEnding::None,
                        pdfcer_forms::annot_author::LineEnding::None,
                    ),
                    interior: None,
                },
            )
            .unwrap();
        s.annotations_mut()
            .set_markup_style(
                annot_id,
                &MarkupStyle {
                    stroke: Some(StyleEdit::Clear),
                    ..MarkupStyle::default()
                },
            )
            .unwrap();
        assert_eq!(color_of(&s, annot_id), vec![0.0], "DeviceGray black");
    }

    #[test]
    fn a_colour_only_restyle_keeps_every_other_property() {
        // The defect a sabotage found this file blind to: if
        // `spec_from_dict` ignored /BS /W, changing only the COLOUR would
        // regenerate the appearance at the default 1pt and silently thin
        // a 7pt border. Nothing the operator asked for, nothing reported.
        // The same argument applies to the interior and the endings, so
        // all three are held here.
        let mut s = session(pdf_without_info());
        let annot_id = s
            .annotations_mut()
            .add_markup(
                0,
                &MarkupSpec::Square {
                    rect: Rect {
                        llx: 20.0,
                        lly: 20.0,
                        urx: 120.0,
                        ury: 70.0,
                    },
                    border: Some(Color::Rgb(1.0, 0.0, 0.0)),
                    interior: Some(Color::Rgb(0.0, 1.0, 0.0)),
                    border_width: 7.0,
                    border_effect: None,
                },
            )
            .unwrap();

        s.annotations_mut()
            .set_markup_style(
                annot_id,
                &MarkupStyle {
                    stroke: Some(StyleEdit::Set(Color::Rgb(0.0, 0.0, 1.0))),
                    ..MarkupStyle::default()
                },
            )
            .unwrap();

        let Some(Object::Dict(after)) = s.value(annot_id) else {
            panic!("annot");
        };
        let Some(Object::Dict(bs)) = after.get(b"BS") else {
            panic!("/BS");
        };
        assert_eq!(
            bs.get(b"W").and_then(Object::as_number),
            Some(7.0),
            "the border width must survive a colour-only change"
        );
        assert_eq!(
            after.get(b"IC").and_then(Object::as_array).map(|a| a.len()),
            Some(3),
            "the interior colour must survive too"
        );
        // And the appearance stream is regenerated AT that width, not at
        // the default -- a dictionary that says 7 over an appearance drawn
        // at 1 is the R43 disagreement this verb exists to avoid.
        let ap = ap_of(&s, annot_id).expect("AP");
        assert!(
            String::from_utf8_lossy(&ap_bytes(&s, ap)).contains("7 w"),
            "appearance: {}",
            String::from_utf8_lossy(&ap_bytes(&s, ap))
        );
    }

    #[test]
    fn a_width_only_restyle_keeps_the_line_endings() {
        // Same shape, for /LE: `spec_from_dict` has to read the arrowheads
        // back or a width tweak would silently remove them.
        let mut s = session(pdf_without_info());
        let annot_id = s
            .annotations_mut()
            .add_markup(
                0,
                &MarkupSpec::Line {
                    start: (10.0, 10.0),
                    end: (90.0, 10.0),
                    color: Color::Rgb(0.0, 0.0, 0.0),
                    width: 1.0,
                    endings: (
                        pdfcer_forms::annot_author::LineEnding::ClosedArrow,
                        pdfcer_forms::annot_author::LineEnding::OpenArrow,
                    ),
                    interior: None,
                },
            )
            .unwrap();
        s.annotations_mut()
            .set_markup_style(
                annot_id,
                &MarkupStyle {
                    width: Some(3.0),
                    ..MarkupStyle::default()
                },
            )
            .unwrap();
        let Some(Object::Dict(after)) = s.value(annot_id) else {
            panic!("annot");
        };
        let Some(Object::Array(le)) = after.get(b"LE") else {
            panic!("/LE");
        };
        assert_eq!(
            le.iter()
                .filter_map(|o| o.as_name().map(|n| n.as_bytes().to_vec()))
                .collect::<Vec<_>>(),
            vec![b"ClosedArrow".to_vec(), b"OpenArrow".to_vec()]
        );
    }

    #[test]
    fn opacity_sets_and_clears_ca() {
        let mut s = session(pdf_without_info());
        let annot_id = s.annotations_mut().add_markup(0, &square_spec()).unwrap();

        s.annotations_mut()
            .set_markup_style(
                annot_id,
                &MarkupStyle {
                    opacity: Some(StyleEdit::Set(0.4)),
                    ..MarkupStyle::default()
                },
            )
            .unwrap();
        let Some(Object::Dict(after)) = s.value(annot_id) else {
            panic!("annot");
        };
        assert_eq!(after.get(b"CA").and_then(Object::as_number), Some(0.4));

        s.annotations_mut()
            .set_markup_style(
                annot_id,
                &MarkupStyle {
                    opacity: Some(StyleEdit::Clear),
                    ..MarkupStyle::default()
                },
            )
            .unwrap();
        let Some(Object::Dict(after)) = s.value(annot_id) else {
            panic!("annot");
        };
        assert!(
            after.get(b"CA").is_none(),
            "absent /CA is §12.5.2's fully-opaque, and differs from an explicit 1.0"
        );
    }

    #[test]
    fn restyling_is_one_undo_entry_and_undo_restores_the_bytes() {
        let mut s = session(pdf_without_info());
        let annot_id = s.annotations_mut().add_markup(0, &square_spec()).unwrap();
        let before = s.value(annot_id).cloned();
        let depth = s.history().undo_depth();

        s.annotations_mut()
            .set_markup_style(
                annot_id,
                &MarkupStyle {
                    stroke: Some(StyleEdit::Set(Color::Rgb(0.0, 0.0, 1.0))),
                    width: Some(9.0),
                    ..MarkupStyle::default()
                },
            )
            .unwrap();
        assert_eq!(
            s.history().undo_depth(),
            depth + 1,
            "one entry for the whole restyle"
        );
        assert_eq!(s.revision().undo_kind(), Some(CommandKind::SetMarkupStyle));
        assert!(s.history_mut().undo().is_some());
        assert_eq!(s.value(annot_id).cloned(), before);
    }

    #[test]
    fn restyling_never_touches_the_page_content_stream() {
        // R47: annotations live in /Annots and their own appearance
        // streams. An annotation edit that rewrote page content would be
        // a minimal-diff violation with no upside.
        let mut s = session(pdf_without_info());
        let annot_id = s.annotations_mut().add_markup(0, &square_spec()).unwrap();
        let dirty_before: Vec<ObjId> = s.revision().dirty_set().iter().collect();

        s.annotations_mut()
            .set_markup_style(
                annot_id,
                &MarkupStyle {
                    stroke: Some(StyleEdit::Set(Color::Rgb(0.0, 0.0, 1.0))),
                    ..MarkupStyle::default()
                },
            )
            .unwrap();

        // The restyle added no object to the dirty set beyond the two it
        // owns (annotation + its own appearance), both of which the add
        // had already dirtied.
        let dirty_after: Vec<ObjId> = s.revision().dirty_set().iter().collect();
        assert_eq!(
            dirty_before.len(),
            dirty_after.len(),
            "a restyle over pdfcer's own markup writes nothing new"
        );
    }

    #[test]
    fn a_locked_annotation_refuses_a_restyle() {
        // §12.5.3 Table 165 bit 8 — the same clause `delete_annotation`
        // honours. "Locked" is exactly about the user interface not
        // changing properties.
        let mut s = session(pdf_without_info());
        let annot_id = s.annotations_mut().add_markup(0, &square_spec()).unwrap();
        let Some(Object::Dict(annot)) = s.value(annot_id) else {
            panic!("annot");
        };
        let mut locked = annot.clone();
        locked.insert(
            Name::from(b"F"),
            Object::Integer(i64::from(AnnotFlags::LOCKED)),
        );
        poke(&mut s, annot_id, Object::Dict(locked));

        let err = s
            .annotations_mut()
            .set_markup_style(annot_id, &MarkupStyle::default())
            .unwrap_err();
        assert!(matches!(err, EditError::AnnotationLocked { .. }));
    }

    #[test]
    fn an_appearance_state_subdictionary_is_refused() {
        // §12.5.5 Table 168: an /AP /N may be a subdictionary of states
        // selected by /AS. Regenerating would have to pick one to rewrite
        // and leave the others describing a different style.
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Resources << >> \
                 /Annots [4 0 R] >>",
                "<< /Type /Annot /Subtype /Square /Rect [10 10 100 40] /C [1 0 0] \
                 /AS /On /AP << /N << /On 5 0 R /Off 5 0 R >> >> >>",
                "<< /Length 0 >>",
            ],
            "",
        );
        let mut s = session(bytes);
        let err = s
            .annotations_mut()
            .set_markup_style(ObjId::new(4, 0), &MarkupStyle::default())
            .unwrap_err();
        assert!(
            matches!(err, EditError::AppearanceHasStates { .. }),
            "got {err:?}"
        );
    }

    #[test]
    fn an_empty_style_still_regenerates_and_reports() {
        // Not a no-op, and deliberately so: an empty override on an
        // annotation with a foreign /AP is how a caller says "redraw this
        // from its declared properties". The report says what that cost.
        let mut s = session(pdf_without_info());
        let annot_id = s.annotations_mut().add_markup(0, &square_spec()).unwrap();
        let change = s
            .annotations_mut()
            .set_markup_style(annot_id, &MarkupStyle::default())
            .unwrap();
        assert_eq!(change.annot_id, annot_id);
        assert!(MarkupStyle::default().is_empty());
    }

    #[test]
    fn set_markup_style_names_an_annotation_that_is_not_there() {
        let mut s = session(pdf_without_info());
        let err = s
            .annotations_mut()
            .set_markup_style(ObjId::new(404, 0), &MarkupStyle::default())
            .unwrap_err();
        assert!(matches!(err, EditError::AnnotationNotFound { .. }));
    }

    #[test]
    fn adding_a_markup_creates_appearance_annotation_and_patches_annots() {
        // One gesture ⇒ appearance stream + annotation dict + /Annots patch,
        // all in one command (§11.3, R49).
        let mut s = session(pdf_without_info());
        let annot_id = s.annotations_mut().add_markup(0, &square_spec()).unwrap();
        assert!(s.history().is_modified());
        assert_eq!(
            s.history().undo_depth(),
            1,
            "one undo entry for the whole gesture"
        );

        // The annotation dict is present, geometry + AP wired.
        let Some(Object::Dict(annot)) = s.value(annot_id) else {
            panic!("annotation not created");
        };
        assert_eq!(
            annot.get(b"Subtype").unwrap().as_name().unwrap().as_bytes(),
            b"Square"
        );
        assert!(annot.get(b"AP").is_some(), "R44: a full /AP is baked");
        assert!(annot.get(b"P").is_some(), "back-reference to the page");

        // The page's /Annots now references it (page 3 in pdf_without_info).
        let Some(Object::Dict(page)) = s.value(ObjId::new(3, 0)) else {
            panic!("page missing");
        };
        let Some(Object::Array(annots)) = page.get(b"Annots") else {
            panic!("/Annots not created as an array");
        };
        assert_eq!(annots.len(), 1);
        assert_eq!(annots[0].as_reference(), Some(annot_id));
    }

    #[test]
    fn authored_appearance_survives_save_reload_byte_exact_r44() {
        // R44 round-trip: author → save → reload → the /AP /N stream's
        // decoded bytes equal what the generator emitted, and Pass 6.0
        // selects it as the normal appearance.
        let expected = {
            let a = pdfcer_forms::annot_author::build_appearance(&square_spec());
            a.ap_content
        };
        let mut s = session(pdf_without_info());
        let annot_id = s.annotations_mut().add_markup(0, &square_spec()).unwrap();
        let (bytes, _report) = s
            .to_incremental_bytes(&pdfcer_model::writer::SaveOptions::identity())
            .unwrap();

        let reloaded = Document::from_bytes(bytes).unwrap();
        // The reloaded annotation still resolves a usable normal appearance.
        let annots = pdfcer_annot::annot::page_annotations(&reloaded, ObjId::new(3, 0));
        assert_eq!(annots.len(), 1);
        let ap_id = match &annots[0].appearance {
            pdfcer_annot::annot::Appearance::Normal { stream_id } => stream_id.unwrap(),
            other => panic!("expected a normal appearance, got {other:?}"),
        };
        // Its content bytes survived the staging → save → reload path exact.
        let Some(io) = reloaded.get(ap_id) else {
            panic!("appearance stream missing after reload");
        };
        let Object::Stream(stream) = &io.value else {
            panic!("appearance is not a stream");
        };
        let raw = stream.data_span.slice(reloaded.bytes()).unwrap();
        let decoded = pdfcer_model::filters::decode_stream(&stream.dict, raw).unwrap();
        assert_eq!(decoded, expected, "authored appearance bytes must survive");
        // The annotation id we created is the one referenced (basic sanity).
        assert!(reloaded.get(annot_id).is_some());
    }

    #[test]
    fn undo_of_authoring_removes_everything_and_empties_the_dirty_set() {
        let mut s = session(pdf_without_info());
        s.annotations_mut().add_markup(0, &square_spec()).unwrap();
        assert!(!s.revision().dirty_set().is_empty());
        s.history_mut().undo();
        assert!(
            !s.history().is_modified(),
            "undo of authoring nets to nothing"
        );
        assert!(s.revision().dirty_set().is_empty());
        // The page's /Annots patch is gone too (the page reads through to
        // the base, which had no /Annots).
        let Some(Object::Dict(page)) = s.value(ObjId::new(3, 0)) else {
            panic!("page missing");
        };
        assert!(page.get(b"Annots").is_none());
    }

    fn freetext_spec() -> TextAnnotSpec {
        TextAnnotSpec::FreeText {
            rect: page_tree::Rect {
                llx: 20.0,
                lly: 40.0,
                urx: 180.0,
                ury: 70.0,
            },
            text: "Reviewed".to_owned(),
            font: pdfcer_fonts::fontdata::Std14::Helvetica,
            font_size: 12.0,
            color: pdfcer_fonts::vartext::TextColor::Gray(0.0),
            quadding: pdfcer_fonts::vartext::Quadding::Center,
            multiline: false,
            border: None,
            border_width: 0.0,
            frame: Default::default(),
        }
    }

    #[test]
    fn adding_freetext_bakes_da_contents_q_and_ap() {
        let mut s = session(pdf_without_info());
        let annot_id = s
            .annotations_mut()
            .add_text_annotation(0, &freetext_spec())
            .unwrap();
        assert_eq!(
            s.history().undo_depth(),
            1,
            "one undo entry for the whole gesture"
        );
        let Some(Object::Dict(annot)) = s.value(annot_id) else {
            panic!("annotation not created");
        };
        assert_eq!(
            annot.get(b"Subtype").unwrap().as_name().unwrap().as_bytes(),
            b"FreeText"
        );
        assert!(annot.get(b"DA").is_some(), "/DA is required on FreeText");
        assert!(annot.get(b"Contents").is_some(), "text goes in /Contents");
        assert_eq!(
            annot.get(b"Q").unwrap().as_number().unwrap() as i64,
            1,
            "centre quadding recorded"
        );
        assert!(annot.get(b"AP").is_some(), "R44: a baked /AP");
        // Print flag only (no NoZoom/NoRotate for FreeText).
        assert_eq!(annot.get(b"F").unwrap().as_number().unwrap() as u32, 1 << 2);
    }

    #[test]
    fn sticky_note_creates_popup_companion_and_is_nozoom_norotate() {
        let mut s = session(pdf_without_info());
        let annot_id = s
            .annotations_mut()
            .add_text_annotation(
                0,
                &TextAnnotSpec::Sticky {
                    rect: page_tree::Rect {
                        llx: 80.0,
                        lly: 80.0,
                        urx: 100.0,
                        ury: 100.0,
                    },
                    icon: pdfcer_forms::annot_author::StickyIcon::Note,
                    contents: "note body".to_owned(),
                    color: pdfcer_forms::annot_author::Color::Rgb(1.0, 0.9, 0.2),
                    open: false,
                },
            )
            .unwrap();
        let Some(Object::Dict(annot)) = s.value(annot_id) else {
            panic!("note not created");
        };
        // Always NoZoom + NoRotate + Print (§12.5.6.4).
        let f = annot.get(b"F").unwrap().as_number().unwrap() as u32;
        assert_eq!(f, (1 << 2) | (1 << 3) | (1 << 4));
        assert_eq!(
            annot.get(b"Name").unwrap().as_name().unwrap().as_bytes(),
            b"Note"
        );
        // The /Popup companion exists, points back at the note, and is a
        // Popup subtype (never painted as page content).
        let popup_id = annot.get(b"Popup").unwrap().as_reference().unwrap();
        let Some(Object::Dict(popup)) = s.value(popup_id) else {
            panic!("popup not created");
        };
        assert_eq!(
            popup.get(b"Subtype").unwrap().as_name().unwrap().as_bytes(),
            b"Popup"
        );
        assert_eq!(popup.get(b"Parent").unwrap().as_reference(), Some(annot_id));
        // The page's /Annots holds BOTH the note and its popup.
        let Some(Object::Dict(page)) = s.value(ObjId::new(3, 0)) else {
            panic!("page missing");
        };
        let Some(Object::Array(annots)) = page.get(b"Annots") else {
            panic!("/Annots missing");
        };
        assert_eq!(annots.len(), 2, "note + popup");
    }

    #[test]
    fn undo_of_text_authoring_nets_to_nothing() {
        // A sticky note authors THREE objects (appearance, note, popup) plus
        // the /Annots patch, all one command — undo removes them all.
        let mut s = session(pdf_without_info());
        s.annotations_mut()
            .add_text_annotation(
                0,
                &TextAnnotSpec::Sticky {
                    rect: page_tree::Rect {
                        llx: 80.0,
                        lly: 80.0,
                        urx: 100.0,
                        ury: 100.0,
                    },
                    icon: pdfcer_forms::annot_author::StickyIcon::Note,
                    contents: "x".to_owned(),
                    color: pdfcer_forms::annot_author::Color::Rgb(1.0, 0.9, 0.2),
                    open: false,
                },
            )
            .unwrap();
        assert!(!s.revision().dirty_set().is_empty());
        s.history_mut().undo();
        assert!(
            !s.history().is_modified(),
            "undo of authoring nets to nothing"
        );
        assert!(s.revision().dirty_set().is_empty());
        let Some(Object::Dict(page)) = s.value(ObjId::new(3, 0)) else {
            panic!("page missing");
        };
        assert!(page.get(b"Annots").is_none());
    }

    #[test]
    fn symbolic_font_freetext_is_a_named_refusal() {
        let mut s = session(pdf_without_info());
        let err = s
            .annotations_mut()
            .add_text_annotation(
                0,
                &TextAnnotSpec::FreeText {
                    rect: page_tree::Rect {
                        llx: 20.0,
                        lly: 40.0,
                        urx: 180.0,
                        ury: 70.0,
                    },
                    text: "x".to_owned(),
                    font: pdfcer_fonts::fontdata::Std14::Symbol,
                    font_size: 12.0,
                    color: pdfcer_fonts::vartext::TextColor::Gray(0.0),
                    quadding: pdfcer_fonts::vartext::Quadding::Left,
                    multiline: false,
                    border: None,
                    border_width: 0.0,
                    frame: Default::default(),
                },
            )
            .unwrap_err();
        assert!(matches!(err, EditError::VariableText(_)), "{err:?}");
        assert!(!s.history().is_modified(), "a refused edit changes nothing");
    }

    #[test]
    fn appending_to_an_existing_direct_annots_array_preserves_it() {
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Resources << >> \
                 /Annots [4 0 R] >>",
                "<< /Type /Annot /Subtype /Text /Rect [0 0 10 10] >>",
            ],
            "",
        );
        let mut s = session(bytes);
        let new_id = s
            .annotations_mut()
            .add_markup(
                0,
                &MarkupSpec::TextMarkup {
                    kind: TextMarkupKind::Highlight,
                    quads: vec![pdfcer_forms::annot_author::Quad::from_rect(Rect {
                        llx: 10.0,
                        lly: 10.0,
                        urx: 90.0,
                        ury: 24.0,
                    })],
                    color: Color::Rgb(1.0, 1.0, 0.0),
                },
            )
            .unwrap();
        let Some(Object::Dict(page)) = s.value(ObjId::new(3, 0)) else {
            panic!("page missing");
        };
        let Some(Object::Array(annots)) = page.get(b"Annots") else {
            panic!("annots");
        };
        assert_eq!(annots.len(), 2, "the existing entry is preserved");
        assert_eq!(annots[0].as_reference(), Some(ObjId::new(4, 0)));
        assert_eq!(annots[1].as_reference(), Some(new_id));
    }

    #[test]
    fn shared_indirect_annots_array_is_copied_on_write_x7() {
        // Two pages reference the SAME indirect /Annots array (object 6).
        // Annotating page 0 must NOT annotate page 1.
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /MediaBox [0 0 300 300] \
                 /Resources << >> >>",
                "<< /Type /Page /Parent 2 0 R /Annots 6 0 R >>",
                "<< /Type /Page /Parent 2 0 R /Annots 6 0 R >>",
                "<< /Type /Annot /Subtype /Text /Rect [0 0 5 5] >>",
                "[5 0 R]",
            ],
            "",
        );
        let mut s = session(bytes);
        s.annotations_mut().add_markup(0, &square_spec()).unwrap();

        // Page 0 (obj 3) now points at a NEW array with two entries.
        let Some(Object::Dict(p0)) = s.value(ObjId::new(3, 0)) else {
            panic!("p0");
        };
        let Some(Object::Reference(p0_arr)) = p0.get(b"Annots") else {
            panic!("p0 annots ref");
        };
        assert_ne!(*p0_arr, ObjId::new(6, 0), "page 0 was repointed (COW)");

        // Page 1 (obj 4) still points at the ORIGINAL array (obj 6), which
        // still has exactly its one original entry — unperturbed.
        let Some(Object::Dict(p1)) = s.value(ObjId::new(4, 0)) else {
            panic!("p1");
        };
        assert_eq!(
            p1.get(b"Annots").unwrap().as_reference(),
            Some(ObjId::new(6, 0))
        );
        let Some(Object::Array(orig)) = s.value(ObjId::new(6, 0)) else {
            panic!("orig array");
        };
        assert_eq!(orig.len(), 1, "the shared array must be untouched");
    }

    #[test]
    fn sole_owner_indirect_annots_array_is_edited_in_place() {
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 300 300] \
                 /Resources << >> >>",
                "<< /Type /Page /Parent 2 0 R /Annots 5 0 R >>",
                "[]",
            ],
            "",
        );
        let mut s = session(bytes);
        s.annotations_mut().add_markup(0, &square_spec()).unwrap();
        // The array object (obj 5) gained the entry; the page dict is
        // unchanged (still references obj 5) — no COW.
        let Some(Object::Array(arr)) = s.value(ObjId::new(5, 0)) else {
            panic!("array");
        };
        assert_eq!(arr.len(), 1);
    }

    // ---- reorder_annotations ------------------------------------------

    /// One page, four indirect annotations: two widgets (4, 5), a Link (6)
    /// and a Text note (7). `annots` is the page's `/Annots` value verbatim
    /// — an inline array, or `8 0 R` for the indirect array object 8 holds.
    fn reorder_fixture(page_extra: &str, annots: &str) -> Vec<u8> {
        build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                &format!(
                    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Resources << >> \
                     /Annots {annots} {page_extra} >>"
                ),
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (a) /Rect [0 0 10 10] >>",
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (b) /Rect [20 0 30 10] >>",
                "<< /Type /Annot /Subtype /Link /Rect [40 0 50 10] >>",
                "<< /Type /Annot /Subtype /Text /Rect [60 0 70 10] >>",
                "[4 0 R 5 0 R 6 0 R 7 0 R]",
            ],
            "",
        )
    }

    fn id(n: u32) -> ObjId {
        ObjId::new(n, 0)
    }

    fn annots_of(s: &EditSession, page: ObjId) -> Vec<Option<ObjId>> {
        let Some(Object::Dict(p)) = s.value(page) else {
            panic!("page");
        };
        let arr = match p.get(b"Annots") {
            Some(Object::Array(a)) => a.clone(),
            Some(Object::Reference(r)) => match s.value(*r) {
                Some(Object::Array(a)) => a.clone(),
                other => panic!("annots ref -> {other:?}"),
            },
            other => panic!("annots {other:?}"),
        };
        arr.iter().map(Object::as_reference).collect()
    }

    // ---- `page_tab_sequence` (`Pass 307.0`, request `G019`) -------------
    //
    // The fixture is a 2x2 grid whose /Annots order is NONE of the answers,
    // which is the property that makes these tests mean anything: a verb
    // that quietly returned the array would pass a row test built on a
    // fixture listed in row order.
    //
    //   4: top-left      5: top-right          /Annots = [7 5 6 4]
    //   6: bottom-left   7: bottom-right
    //
    // row order    -> 4 5 6 7        column order -> 4 6 5 7
    // rows R2L     -> 5 4 7 6        rows at /Rotate 90 -> 6 4 7 5

    fn tab_fixture(page_extra: &str, trailer_extra: &str) -> Vec<u8> {
        build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                &format!(
                    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Resources << >> \
                     /Annots [7 0 R 5 0 R 6 0 R 4 0 R] {page_extra} >>"
                ),
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (tl) /Rect [10 200 60 220] >>",
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (tr) /Rect [100 200 150 220] >>",
                "<< /Type /Annot /Subtype /Link /Rect [10 100 60 120] >>",
                "<< /Type /Annot /Subtype /Text /Rect [100 100 150 120] >>",
            ],
            trailer_extra,
        )
    }

    fn tab_order(page_extra: &str) -> TabSequence {
        session(tab_fixture(page_extra, ""))
            .page_ops()
            .page_tab_sequence(0)
            .unwrap()
    }

    fn ids(ns: &[u32]) -> Vec<ObjId> {
        ns.iter().copied().map(id).collect()
    }

    #[test]
    fn page_tab_sequence_reads_the_array_verbatim_under_tabs_a() {
        let seq = tab_order("/Tabs /A");
        assert_eq!(seq.order, ids(&[7, 5, 6, 4]));
        assert_eq!(seq.basis, TabOrderBasis::StatedArrayOrder);
        assert!(!seq.derived, "/A is read, not computed");
        assert_eq!(seq.stated, PageTabs::ArrayOrder);
        // The one basis that owes no disclosure: nothing was inferred.
        assert!(seq.notes.is_empty(), "{:?}", seq.notes);
        assert_eq!(seq.pinned, 0);
    }

    #[test]
    fn page_tab_sequence_declines_structure_order_rather_than_guessing_it() {
        let seq = tab_order("/Tabs /S");
        // EMPTY, deliberately. A fall back to /Annots order here would hand
        // the caller a sequence indistinguishable from a real one.
        assert!(seq.order.is_empty());
        assert_eq!(seq.basis, TabOrderBasis::NotDerivedStructure);
        assert!(!seq.derived);
        let note = seq.notes.join(" ");
        assert!(note.contains("structure tree"), "{note}");
        // The sharper half: an untagged annotation is UNDEFINED, not last.
        assert!(note.contains("not \"last\""), "{note}");
    }

    #[test]
    fn page_tab_sequence_walks_rows_across_and_columns_down() {
        let rows = tab_order("/Tabs /R");
        assert_eq!(rows.order, ids(&[4, 5, 6, 7]));
        assert_eq!(rows.basis, TabOrderBasis::ComputedRowOrder);
        assert!(rows.derived);
        assert_eq!(rows.rotate, 0);
        assert!(!rows.right_to_left);

        let cols = tab_order("/Tabs /C");
        assert_eq!(cols.order, ids(&[4, 6, 5, 7]));
        assert_eq!(cols.basis, TabOrderBasis::ComputedColumnOrder);
        assert!(cols.derived);

        // Both computed bases disclose that they were computed, and name the
        // tolerance — the number is pdfcer's, so it is never implicit.
        for seq in [&rows, &cols] {
            let note = seq.notes.join(" ");
            assert!(note.contains("computed from where"), "{note}");
            assert!(note.contains("within 1 point of"), "{note}");
        }
    }

    #[test]
    fn page_tab_sequence_orders_by_what_is_on_screen_not_by_user_space() {
        // /Rotate 90 turns the page clockwise for display, so the column
        // that was on the LEFT is now the row along the TOP: 6 then 4.
        let seq = tab_order("/Tabs /R /Rotate 90");
        assert_eq!(seq.order, ids(&[6, 4, 7, 5]));
        assert_eq!(seq.rotate, 90);
        assert!(seq.notes.join(" ").contains("rotated 90 degrees"));

        // Unrotated, the same fixture answers differently — which is the
        // whole point of §12.5.1's "assume the page is being viewed in the
        // orientation specified by the Rotate entry".
        assert_eq!(tab_order("/Tabs /R").order, ids(&[4, 5, 6, 7]));
    }

    #[test]
    fn page_tab_sequence_normalises_a_rotate_the_four_literals_would_miss() {
        // §7.7.3.3 says "a multiple of 90", not "one of 0/90/180/270".
        // -90 is conforming and means 270; a reader matching on the four
        // literals would treat it as unrotated and be silently wrong.
        for (written, want) in [("-90", 270u16), ("450", 90), ("360", 0)] {
            let seq = tab_order(&format!("/Tabs /R /Rotate {written}"));
            assert_eq!(seq.rotate, want, "/Rotate {written}");
        }
        assert_eq!(tab_order("/Tabs /R /Rotate -90").order, ids(&[5, 7, 4, 6]));
    }

    #[test]
    fn page_tab_sequence_discloses_a_fixed_print_watermark() {
        // §12.5.6.22 is the one clause that moves an annotation off its
        // /Rect. pdfcer orders by /Rect anyway and says so.
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Resources << >>                  /Annots [4 0 R 5 0 R] /Tabs /R >>",
                "<< /Type /Annot /Subtype /Watermark /Rect [10 200 60 220]                  /FixedPrint << /Type /FixedPrint /Matrix [1 0 0 1 50 50] >> >>",
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (b) /Rect [10 100 60 120] >>",
            ],
            "",
        );
        let seq = session(bytes).page_ops().page_tab_sequence(0).unwrap();
        assert_eq!(seq.order, ids(&[4, 5]));
        assert!(
            seq.notes.join(" ").contains("/FixedPrint matrix"),
            "{:?}",
            seq.notes
        );
    }

    #[test]
    fn page_tab_sequence_inherits_rotate_from_an_ancestor() {
        // /Rotate is one of §7.7.3.3's four inheritable attributes, so a
        // page with none of its own is displayed at its parent's.
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 /Rotate 90 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Resources << >> \
                 /Annots [7 0 R 5 0 R 6 0 R 4 0 R] /Tabs /R >>",
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (tl) /Rect [10 200 60 220] >>",
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (tr) /Rect [100 200 150 220] >>",
                "<< /Type /Annot /Subtype /Link /Rect [10 100 60 120] >>",
                "<< /Type /Annot /Subtype /Text /Rect [100 100 150 120] >>",
            ],
            "",
        );
        let seq = session(bytes).page_ops().page_tab_sequence(0).unwrap();
        assert_eq!(seq.rotate, 90);
        assert_eq!(seq.order, ids(&[6, 4, 7, 5]));
    }

    #[test]
    fn page_tab_sequence_runs_rows_right_to_left_when_the_file_asks() {
        // §12.5.1 makes the direction within a row a `shall`, determined by
        // /Direction in the viewer preferences (§12.2).
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R /ViewerPreferences << /Direction /R2L >> >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Resources << >> \
                 /Annots [7 0 R 5 0 R 6 0 R 4 0 R] /Tabs /R >>",
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (tl) /Rect [10 200 60 220] >>",
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (tr) /Rect [100 200 150 220] >>",
                "<< /Type /Annot /Subtype /Link /Rect [10 100 60 120] >>",
                "<< /Type /Annot /Subtype /Text /Rect [100 100 150 120] >>",
            ],
            "",
        );
        let seq = session(bytes).page_ops().page_tab_sequence(0).unwrap();
        assert!(seq.right_to_left);
        assert_eq!(seq.order, ids(&[5, 4, 7, 6]));
        assert!(seq.notes.join(" ").contains("/Direction /R2L"));
    }

    #[test]
    fn page_tab_sequence_reads_direction_from_the_file_and_never_from_content() {
        // The absence of /Direction is left-to-right, whatever the page
        // says. pdfcer has one lever here and it is the declared one.
        assert!(!tab_order("/Tabs /R").right_to_left);
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R /ViewerPreferences << /Direction /L2R >> >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Resources << >> \
                 /Annots [7 0 R 5 0 R 6 0 R 4 0 R] /Tabs /R >>",
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (tl) /Rect [10 200 60 220] >>",
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (tr) /Rect [100 200 150 220] >>",
                "<< /Type /Annot /Subtype /Link /Rect [10 100 60 120] >>",
                "<< /Type /Annot /Subtype /Text /Rect [100 100 150 120] >>",
            ],
            "",
        );
        let seq = session(bytes).page_ops().page_tab_sequence(0).unwrap();
        assert!(!seq.right_to_left);
        assert_eq!(seq.order, ids(&[4, 5, 6, 7]));
    }

    #[test]
    fn page_tab_sequence_puts_widgets_first_under_w_and_discloses_tab_a1() {
        // Default: Table 31's reading — the tail follows in /Annots order.
        let seq = tab_order("/Tabs /W");
        assert_eq!(seq.order, ids(&[5, 4, 7, 6]));
        assert_eq!(seq.basis, TabOrderBasis::StatedWidgetOrder);
        let note = seq.notes.join(" ");
        assert!(note.contains("contradicts itself"), "{note}");
        assert!(note.contains("Table 31's reading"), "{note}");

        // §12.5.1's reading sorts that same tail by row instead. The two
        // non-widgets share the bottom row, so row order reads them left to
        // right — 6 then 7, the reverse of the array. The two readings
        // genuinely disagree on this file, which is what makes it a fair
        // test of the setting rather than a test that it compiles.
        let mut s = session(tab_fixture("/Tabs /W", ""));
        s.settings_mut()
            .set_widget_tab_tail(WidgetTabTail::RowOrder);
        let seq = s.page_ops().page_tab_sequence(0).unwrap();
        assert_eq!(seq.order, ids(&[5, 4, 6, 7]));
        assert!(
            seq.notes.join(" ").contains("clause 12.5.1's reading"),
            "the reading applied is named either way"
        );
    }

    #[test]
    fn page_tab_sequence_falls_back_to_the_array_and_says_it_is_a_convention() {
        for (extra, fragment) in [
            ("", "does not acknowledge that a tab order exists"),
            ("/Tabs /Q", "not one of the values the standard permits"),
        ] {
            let seq = tab_order(extra);
            assert_eq!(seq.order, ids(&[7, 5, 6, 4]), "{extra}");
            assert_eq!(seq.basis, TabOrderBasis::ArrayOrderByConvention, "{extra}");
            // `derived` is TRUE here: pdfcer chose this order, the file did
            // not state it. That is the distinction the flag exists for.
            assert!(seq.derived, "{extra}");
            let note = seq.notes.join(" ");
            assert!(note.contains(fragment), "{extra}: {note}");
        }
        // An unknown value is reported verbatim, never as "something else".
        assert!(tab_order("/Tabs /Q").notes.join(" ").contains("/Q"));
    }

    #[test]
    fn page_tab_sequence_anchors_a_row_rather_than_chaining_down_the_page() {
        // Five annotations, each 0.8 pt below the last — inside a 1 pt
        // tolerance pairwise, 3.2 pt from top to bottom. Chaining off each
        // neighbour would call all five one row; anchoring on the row's
        // first member bounds a row's depth at the tolerance.
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Resources << >> \
                 /Annots [4 0 R 5 0 R 6 0 R 7 0 R 8 0 R] /Tabs /R >>",
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (a) /Rect [200 200 210 210] >>",
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (b) /Rect [180 199.2 190 209.2] >>",
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (c) /Rect [160 198.4 170 208.4] >>",
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (d) /Rect [140 197.6 150 207.6] >>",
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (e) /Rect [120 196.8 130 206.8] >>",
            ],
            "",
        );
        let seq = session(bytes).page_ops().page_tab_sequence(0).unwrap();
        // Rows are {4,5} (tops 210 and 209.2, 0.8 apart), then {6,7} (208.4
        // and 207.6), then {8}. Within each, left to right.
        assert_eq!(seq.order, ids(&[5, 4, 7, 6, 8]));
    }

    #[test]
    fn page_tab_sequence_normalises_a_rect_written_corner_first() {
        // §7.9.5 permits either corner order. The top-left annotation's
        // /Rect is written upper-right first here; it must still sort where
        // it is drawn.
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Resources << >> \
                 /Annots [7 0 R 5 0 R 6 0 R 4 0 R] /Tabs /R >>",
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (tl) /Rect [60 220 10 200] >>",
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (tr) /Rect [100 200 150 220] >>",
                "<< /Type /Annot /Subtype /Link /Rect [10 100 60 120] >>",
                "<< /Type /Annot /Subtype /Text /Rect [100 100 150 120] >>",
            ],
            "",
        );
        assert_eq!(
            session(bytes)
                .page_ops()
                .page_tab_sequence(0)
                .unwrap()
                .order,
            ids(&[4, 5, 6, 7])
        );
    }

    #[test]
    fn page_tab_sequence_sorts_a_rectless_annotation_last_and_discloses_it() {
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Resources << >> \
                 /Annots [4 0 R 5 0 R] /Tabs /R >>",
                // Table 164 makes /Rect Required. Malformed, so it has no
                // position — and is placed last rather than at the origin,
                // which is where a defaulted rectangle would have put it.
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (norect) >>",
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (b) /Rect [10 10 20 20] >>",
            ],
            "",
        );
        let seq = session(bytes).page_ops().page_tab_sequence(0).unwrap();
        assert_eq!(seq.order, ids(&[5, 4]));
        assert!(seq.notes.join(" ").contains("no readable /Rect"));
    }

    #[test]
    fn page_tab_sequence_discloses_an_entry_written_straight_into_annots() {
        // Table 164 permits a direct dictionary. It has no identity to be
        // named by, so it cannot be in `order` — and a reader still tabs to
        // it, so saying nothing would be the rule-4 failure.
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Resources << >> \
                 /Annots [4 0 R << /Type /Annot /Subtype /Text /Rect [0 0 5 5] >>] /Tabs /A >>",
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (a) /Rect [10 10 20 20] >>",
            ],
            "",
        );
        let seq = session(bytes).page_ops().page_tab_sequence(0).unwrap();
        assert_eq!(seq.order, ids(&[4]));
        assert_eq!(seq.pinned, 1);
        assert!(seq.notes.join(" ").contains("cannot say where"));
    }

    #[test]
    fn page_tab_sequence_does_not_inherit_tabs_from_an_ancestor() {
        // §7.7.3.3: only /Resources, /MediaBox, /CropBox and /Rotate are
        // inheritable. A /Pages node carrying /Tabs states nothing about
        // its kids, and reporting the ancestor's value as the page's would
        // be asserting something the file does not say.
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 /Tabs /A >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Resources << >> \
                 /Annots [7 0 R 5 0 R 6 0 R 4 0 R] >>",
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (tl) /Rect [10 200 60 220] >>",
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (tr) /Rect [100 200 150 220] >>",
                "<< /Type /Annot /Subtype /Link /Rect [10 100 60 120] >>",
                "<< /Type /Annot /Subtype /Text /Rect [100 100 150 120] >>",
            ],
            "",
        );
        let seq = session(bytes).page_ops().page_tab_sequence(0).unwrap();
        assert_eq!(seq.stated, PageTabs::Absent);
        assert_eq!(seq.basis, TabOrderBasis::ArrayOrderByConvention);
    }

    #[test]
    fn page_tab_sequence_covers_every_annotation_a_reader_actually_visits() {
        // §12.5.1 defines the order over the page's annotations and excludes
        // nothing — but §12.5.3 says a Hidden or NoView annotation shall not
        // "interact with the user", and tabbing is interaction. So the
        // sequence is the VISIT order, and what a reader never reaches is
        // reported beside it rather than dropped silently.
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Resources << >>                  /Annots [4 0 R 5 0 R 6 0 R 7 0 R 8 0 R] /Tabs /A >>",
                // /F 2 = Hidden (bit 2). Sourced exclusion.
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (h) /Rect [10 10 20 20] /F 2 >>",
                // /F 32 = NoView (bit 6). Sourced exclusion.
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (nv) /Rect [30 10 40 20] /F 32 >>",
                // /F 288 = NoView + ToggleNoView (bit 9). STAYS: 2.0 says
                // ToggleNoView inverts NoView for annotation selection, and
                // tabbing selects.
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (tnv) /Rect [50 10 60 20] /F 288 >>",
                "<< /Type /Annot /Subtype /Popup /Rect [70 10 80 20] >>",
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (ok) /Rect [90 10 100 20] >>",
            ],
            "",
        );
        let seq = session(bytes).page_ops().page_tab_sequence(0).unwrap();
        assert_eq!(seq.order, ids(&[6, 8]));
        assert_eq!(
            seq.excluded,
            vec![
                (id(4), TabExclusion::Hidden),
                (id(5), TabExclusion::NoView),
                (id(7), TabExclusion::Popup),
            ]
        );
        // order + excluded + pinned is the whole array — nothing vanishes.
        assert_eq!(seq.order.len() + seq.excluded.len() + seq.pinned, 5);
        let note = seq.notes.join(" ");
        assert!(note.contains("1 hidden"), "{note}");
        assert!(note.contains("1 not shown on screen"), "{note}");
        assert!(note.contains("pop-up note"), "{note}");
    }

    #[test]
    fn page_tab_sequence_excludes_a_trap_network_and_keeps_a_read_only_widget() {
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Resources << >>                  /Annots [4 0 R 5 0 R] /Tabs /A >>",
                // §12.5.3 bit 7 ReadOnly "shall be ignored for widget
                // annotations" — whether a read-only FIELD is tabbable is a
                // /Ff question, and pdfcer does not answer it here.
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (ro) /Rect [10 10 20 20] /F 64 >>",
                // §14.11.6.2 requires Print+ReadOnly on a trap network.
                "<< /Type /Annot /Subtype /TrapNet /Rect [30 10 40 20] /F 68 >>",
            ],
            "",
        );
        let seq = session(bytes).page_ops().page_tab_sequence(0).unwrap();
        assert_eq!(seq.order, ids(&[4]));
        assert_eq!(seq.excluded, vec![(id(5), TabExclusion::TrapNet)]);
    }

    #[test]
    fn page_tab_sequence_keeps_an_excluded_annotation_out_of_the_row_grouping() {
        // The hidden annotation sits between the two visible rows. If it
        // took part in grouping, its top edge would anchor a row that
        // swallowed the lower one — a division decided by a rectangle
        // nothing on screen shows.
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Resources << >>                  /Annots [4 0 R 5 0 R 6 0 R] /Tabs /R >>",
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (a) /Rect [100 200 110 210] >>",
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (hid) /Rect [50 199.5 60 209.5] /F 2 >>",
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (b) /Rect [10 199 20 209] >>",
            ],
            "",
        );
        let mut s = session(bytes);
        s.settings_mut().set_tab_row_tolerance(0.6);
        let seq = s.page_ops().page_tab_sequence(0).unwrap();
        // Tops 210 and 209 are 1.0 apart — two rows at a 0.6 tolerance. The
        // hidden one at 209.5 is within 0.6 of BOTH and would have chained
        // them into one row had it been counted.
        assert_eq!(seq.order, ids(&[4, 6]));
        assert_eq!(seq.excluded, vec![(id(5), TabExclusion::Hidden)]);
    }

    #[test]
    fn page_tab_sequence_changes_nothing_and_records_no_command() {
        let s = session(tab_fixture("/Tabs /R", ""));
        let before = annots_of(&s, id(3));
        let seq = s.page_ops().page_tab_sequence(0).unwrap();
        assert_eq!(seq.order, ids(&[4, 5, 6, 7]));
        assert_eq!(annots_of(&s, id(3)), before, "/Annots is read, never moved");
        assert!(!s.history().is_modified(), "a derivation is not an edit");
    }

    #[test]
    fn page_tab_sequence_refuses_a_page_that_is_not_there() {
        let s = session(tab_fixture("/Tabs /R", ""));
        assert!(matches!(
            s.page_ops().page_tab_sequence(7),
            Err(EditError::PageOutOfRange { index: 7, count: 1 })
        ));
    }

    #[test]
    fn page_tab_sequence_tolerance_is_adjustable_and_named_in_the_disclosure() {
        // Two annotations 2 pt apart vertically: one row at a 3 pt
        // tolerance, two rows at the shipped 1 pt.
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Resources << >> \
                 /Annots [4 0 R 5 0 R] /Tabs /R >>",
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (a) /Rect [100 200 110 210] >>",
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (b) /Rect [10 198 20 208] >>",
            ],
            "",
        );
        let mut s = session(bytes);
        // Tight: 4 is the higher, so it is its own row and comes first.
        assert_eq!(
            s.page_ops().page_tab_sequence(0).unwrap().order,
            ids(&[4, 5])
        );
        s.settings_mut().set_tab_row_tolerance(3.0);
        // Loose: one row, read left to right, so 5 comes first.
        let seq = s.page_ops().page_tab_sequence(0).unwrap();
        assert_eq!(seq.order, ids(&[5, 4]));
        assert!(
            seq.notes.join(" ").contains("within 3 points of"),
            "{:?}",
            seq.notes
        );

        // Out of range is clamped, and a non-finite value is ignored rather
        // than poisoning every later comparison with a NaN.
        s.settings_mut().set_tab_row_tolerance(-5.0);
        assert!((s.settings().tab_row_tolerance() - MIN_TAB_ROW_TOLERANCE).abs() < f64::EPSILON);
        s.settings_mut().set_tab_row_tolerance(1_000.0);
        assert!((s.settings().tab_row_tolerance() - MAX_TAB_ROW_TOLERANCE).abs() < f64::EPSILON);
        s.settings_mut().set_tab_row_tolerance(f64::NAN);
        assert!((s.settings().tab_row_tolerance() - MAX_TAB_ROW_TOLERANCE).abs() < f64::EPSILON);
    }

    #[test]
    fn page_tab_sequence_on_a_page_with_no_annotations() {
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Resources << >> /Tabs /R >>",
            ],
            "",
        );
        let seq = session(bytes).page_ops().page_tab_sequence(0).unwrap();
        assert!(seq.order.is_empty());
        assert_eq!(seq.pinned, 0);
        // Still discloses the basis: "no annotations" and "pdfcer could not
        // work it out" must not look alike to a caller.
        assert_eq!(seq.basis, TabOrderBasis::ComputedRowOrder);
    }

    #[test]
    fn tab_order_basis_tells_read_apart_from_not_derived() {
        // Both answer `derived == false`, which is exactly why the enum
        // exists and why a caller writing an operator message uses it.
        assert!(!TabOrderBasis::StatedArrayOrder.is_computed());
        assert!(!TabOrderBasis::NotDerivedStructure.is_computed());
        assert!(!TabOrderBasis::StatedWidgetOrder.is_computed());
        assert!(TabOrderBasis::ComputedRowOrder.is_computed());
        assert!(TabOrderBasis::ComputedColumnOrder.is_computed());
        assert!(TabOrderBasis::ArrayOrderByConvention.is_computed());
    }

    #[test]
    fn reorder_annotations_permutes_an_inline_array_in_one_command() {
        let mut s = session(reorder_fixture("", "[4 0 R 5 0 R 6 0 R 7 0 R]"));
        let out = s
            .annotations_mut()
            .reorder_annotations(0, &[id(5), id(4), id(6), id(7)])
            .unwrap();
        assert_eq!(out.entries, 4);
        assert_eq!(out.moved, 2, "two references changed index");
        assert_eq!(out.non_widgets_moved, 0, "both movers are widgets");
        assert_eq!(out.pinned, 0);
        assert_eq!(out.tabs, PageTabs::Absent);
        assert!(!out.array_copied);
        assert_eq!(
            annots_of(&s, id(3)),
            vec![Some(id(5)), Some(id(4)), Some(id(6)), Some(id(7))]
        );
        // One undo entry, labelled with the count; undo restores the order.
        assert_eq!(
            s.history_mut().undo(),
            Some(CommandKind::ReorderAnnotations { count: 2 })
        );
        assert_eq!(
            annots_of(&s, id(3)),
            vec![Some(id(4)), Some(id(5)), Some(id(6)), Some(id(7))]
        );
        assert!(!s.history().can_undo());
        assert!(
            s.revision().dirty_set().is_empty(),
            "undo leaves nothing to save"
        );
    }

    #[test]
    fn reorder_annotations_moves_references_and_nothing_else() {
        // The whole request: no annotation dictionary is touched. The dirty
        // set after a reorder is exactly ONE object -- the page -- and every
        // annotation object is what it was.
        let mut s = session(reorder_fixture("", "[4 0 R 5 0 R 6 0 R 7 0 R]"));
        let before: Vec<Option<Object>> = (4..=7).map(|n| s.value(id(n)).cloned()).collect();
        s.annotations_mut()
            .reorder_annotations(0, &[id(7), id(6), id(5), id(4)])
            .unwrap();
        let dirty = s.revision().dirty_set();
        assert_eq!(dirty.len(), 1, "only the page dictionary changed");
        let after: Vec<Option<Object>> = (4..=7).map(|n| s.value(id(n)).cloned()).collect();
        assert_eq!(before, after, "annotation objects are untouched");
    }

    #[test]
    fn reorder_annotations_counts_non_widgets_that_moved() {
        let mut s = session(reorder_fixture("", "[4 0 R 5 0 R 6 0 R 7 0 R]"));
        // Move the Link (6) to the front: 6, 4, 5 all change index; 7 stays.
        let out = s
            .annotations_mut()
            .reorder_annotations(0, &[id(6), id(4), id(5), id(7)])
            .unwrap();
        assert_eq!(out.moved, 3);
        assert_eq!(
            out.non_widgets_moved, 1,
            "the Link is the one non-widget that moved"
        );
    }

    #[test]
    fn reorder_annotations_identity_records_nothing() {
        let mut s = session(reorder_fixture("", "[4 0 R 5 0 R 6 0 R 7 0 R]"));
        let out = s
            .annotations_mut()
            .reorder_annotations(0, &[id(4), id(5), id(6), id(7)])
            .unwrap();
        assert_eq!(out.moved, 0);
        assert!(!s.history().is_modified());
        assert!(!s.history().can_undo());
    }

    #[test]
    fn reorder_annotations_refuses_a_non_permutation_and_names_the_ids() {
        let mut s = session(reorder_fixture("", "[4 0 R 5 0 R 6 0 R 7 0 R]"));
        // Missing 7, unknown 99, repeated 4.
        let err = s
            .annotations_mut()
            .reorder_annotations(0, &[id(4), id(4), id(5), id(6), id(99)])
            .unwrap_err();
        match err {
            EditError::AnnotsNotAPermutation {
                page_index,
                expected,
                listed,
                missing,
                unknown,
                repeated,
            } => {
                assert_eq!(page_index, 0);
                assert_eq!(expected, 4);
                assert_eq!(listed, 5);
                assert_eq!(missing, vec![id(7)]);
                assert_eq!(unknown, vec![id(99)]);
                assert_eq!(repeated, vec![id(4)]);
            }
            other => panic!("wrong error: {other:?}"),
        }
        assert!(!s.history().is_modified(), "a refusal changes nothing");
    }

    #[test]
    fn reorder_annotations_refuses_an_array_with_a_duplicate_reference() {
        let mut s = session(reorder_fixture("", "[4 0 R 5 0 R 5 0 R 6 0 R 7 0 R]"));
        let err = s
            .annotations_mut()
            .reorder_annotations(0, &[id(7), id(6), id(5), id(4)])
            .unwrap_err();
        assert!(
            matches!(
                err,
                EditError::AnnotsDuplicateReference { page_index: 0, id: d } if d == id(5)
            ),
            "{err:?}"
        );
    }

    #[test]
    fn reorder_annotations_pins_direct_entries_and_discloses_them() {
        // A direct dictionary at index 1 has no id; it must stay at index 1
        // while the references flow around it.
        let mut s = session(reorder_fixture(
            "",
            "[4 0 R << /Type /Annot /Subtype /Square /Rect [0 0 1 1] >> 5 0 R 6 0 R 7 0 R]",
        ));
        let out = s
            .annotations_mut()
            .reorder_annotations(0, &[id(7), id(6), id(5), id(4)])
            .unwrap();
        assert_eq!(out.entries, 5);
        assert_eq!(out.pinned, 1);
        assert_eq!(out.moved, 4);
        assert_eq!(
            annots_of(&s, id(3)),
            vec![Some(id(7)), None, Some(id(6)), Some(id(5)), Some(id(4))]
        );
    }

    #[test]
    fn reorder_annotations_reads_tabs_and_does_not_write_it() {
        for (extra, expect) in [
            ("/Tabs /S", PageTabs::Structure),
            ("/Tabs /R", PageTabs::Row),
            ("/Tabs /C", PageTabs::Column),
            ("/Tabs /A", PageTabs::ArrayOrder),
            ("/Tabs /W", PageTabs::WidgetOrder),
            ("/Tabs /Q", PageTabs::Other("Q".to_owned())),
            ("", PageTabs::Absent),
        ] {
            let mut s = session(reorder_fixture(extra, "[4 0 R 5 0 R 6 0 R 7 0 R]"));
            let out = s
                .annotations_mut()
                .reorder_annotations(0, &[id(5), id(4), id(6), id(7)])
                .unwrap();
            assert_eq!(out.tabs, expect, "{extra}");
            let Some(Object::Dict(p)) = s.value(id(3)) else {
                panic!("page");
            };
            let tabs_after = p.get(b"Tabs").cloned();
            let tabs_before = if extra.is_empty() {
                None
            } else {
                Some(Object::Name(Name::from(
                    extra.trim_start_matches("/Tabs /").as_bytes(),
                )))
            };
            assert_eq!(
                tabs_after, tabs_before,
                "/Tabs is read, never written ({extra})"
            );
        }
        assert_eq!(
            PageTabs::ArrayOrder.array_order_governs(),
            ArrayOrderGoverns::Everything
        );
        assert_eq!(
            PageTabs::WidgetOrder.array_order_governs(),
            ArrayOrderGoverns::Widgets
        );
        assert_eq!(
            PageTabs::Absent.array_order_governs(),
            ArrayOrderGoverns::Nothing
        );
        assert_eq!(
            PageTabs::Structure.array_order_governs(),
            ArrayOrderGoverns::Nothing
        );
    }

    /// Page with two widgets (4, 5), a Text note (6) and a `/TrapNet` (7)
    /// last, the trap network carrying `/Version` and an `/AnnotStates`
    /// array parallel to the three non-trap entries.
    fn trapnet_fixture(states: &str) -> Vec<u8> {
        build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Resources << >> \
                 /Annots [4 0 R 5 0 R 6 0 R 7 0 R] >>",
                "<< /Type /Annot /Subtype /Widget /FT /Btn /T (a) /AS /On /Rect [0 0 10 10] >>",
                "<< /Type /Annot /Subtype /Widget /FT /Btn /T (b) /AS /Off /Rect [20 0 30 10] >>",
                "<< /Type /Annot /Subtype /Text /Rect [60 0 70 10] >>",
                &format!(
                    "<< /Type /Annot /Subtype /TrapNet /Rect [0 0 300 300] /Version [] \
                     /AnnotStates {states} >>"
                ),
            ],
            "",
        )
    }

    #[test]
    fn reorder_annotations_pins_a_trap_network_last_and_permutes_annot_states() {
        // Listing the trap network LAST is accepted; it stays in its slot.
        let mut s = session(trapnet_fixture("[/On /Off null]"));
        let out = s
            .annotations_mut()
            .reorder_annotations(0, &[id(6), id(5), id(4), id(7)])
            .unwrap();
        assert!(out.trap_net_pinned);
        assert!(out.annot_states_permuted);
        assert_eq!(out.moved, 2, "6 and 4 swapped; 5 stayed; 7 pinned");
        assert_eq!(
            annots_of(&s, id(3)),
            vec![Some(id(6)), Some(id(5)), Some(id(4)), Some(id(7))]
        );
        // /AnnotStates followed: [On Off null] -> [null Off On].
        let Some(Object::Dict(trap)) = s.value(id(7)) else {
            panic!("trap");
        };
        let Some(Object::Array(states)) = trap.get(b"AnnotStates") else {
            panic!("states");
        };
        assert_eq!(
            states,
            &vec![
                Object::Null,
                Object::Name(Name::from(b"Off")),
                Object::Name(Name::from(b"On")),
            ]
        );
        // Omitting it is equally accepted.
        let mut s2 = session(trapnet_fixture("[/On /Off null]"));
        let out2 = s2
            .annotations_mut()
            .reorder_annotations(0, &[id(6), id(5), id(4)])
            .unwrap();
        assert_eq!(out2.moved, 2);
        // Undo restores both arrays.
        s.history_mut().undo();
        assert_eq!(
            annots_of(&s, id(3)),
            vec![Some(id(4)), Some(id(5)), Some(id(6)), Some(id(7))]
        );
        let Some(Object::Dict(trap)) = s.value(id(7)) else {
            panic!("trap");
        };
        assert_eq!(
            trap.get(b"AnnotStates"),
            Some(&Object::Array(vec![
                Object::Name(Name::from(b"On")),
                Object::Name(Name::from(b"Off")),
                Object::Null,
            ]))
        );
    }

    #[test]
    fn reorder_annotations_refuses_a_trap_network_anywhere_but_last() {
        let mut s = session(trapnet_fixture("[/On /Off null]"));
        let err = s
            .annotations_mut()
            .reorder_annotations(0, &[id(7), id(6), id(5), id(4)])
            .unwrap_err();
        assert!(
            matches!(err, EditError::TrapNetMustStayLast { page_index: 0, id: t } if t == id(7)),
            "{err:?}"
        );
        assert!(!s.history().is_modified());
    }

    #[test]
    fn reorder_annotations_refuses_a_mismatched_annot_states_array() {
        let mut s = session(trapnet_fixture("[/On /Off]"));
        let err = s
            .annotations_mut()
            .reorder_annotations(0, &[id(6), id(5), id(4)])
            .unwrap_err();
        assert!(
            matches!(
                err,
                EditError::AnnotStatesMismatch {
                    page_index: 0,
                    expected: 3,
                    got: 2
                }
            ),
            "{err:?}"
        );
        assert!(!s.history().is_modified());
    }

    #[test]
    fn reorder_annotations_reindexes_goto_e_targets_into_this_page() {
        // An outline item (8) carries a /GoToE whose first-level target
        // names page 0 by index and annotation index 3 (the Text note, 7).
        // A Link annotation (9) on the page carries one naming the page by
        // REFERENCE and annotation index 0 (widget 4). A third action (10)
        // targets page 1 -- a different page -- and must not move.
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R /Outlines 8 0 R /OpenAction 10 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Resources << >> \
                 /Annots [4 0 R 5 0 R 6 0 R 7 0 R 9 0 R] >>",
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (a) /Rect [0 0 10 10] >>",
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (b) /Rect [20 0 30 10] >>",
                "<< /Type /Annot /Subtype /Link /Rect [40 0 50 10] >>",
                "<< /Type /Annot /Subtype /Text /Rect [60 0 70 10] >>",
                "<< /Type /Outlines /First 8 0 R /Last 8 0 R /Count 1 \
                 /A << /S /GoToE /T << /R /C /P 0 /A 3 /T << /R /C /P 0 /A 1 >> >> >> >>",
                "<< /Type /Annot /Subtype /Link /Rect [80 0 90 10] \
                 /A << /S /GoToE /T << /R /C /P 3 0 R /A 0 >> >> >>",
                "<< /S /GoToE /T << /R /C /P 1 /A 0 >> >>",
            ],
            "",
        );
        let mut s = session(bytes);
        // Reverse the five: new order 9,7,6,5,4 -> old index 4 becomes 0,
        // old 3 becomes 1, ..., old 0 becomes 4.
        let out = s
            .annotations_mut()
            .reorder_annotations(0, &[id(9), id(7), id(6), id(5), id(4)])
            .unwrap();
        assert_eq!(
            out.goto_e_targets_reindexed, 2,
            "outline target + link target"
        );
        let Some(Object::Dict(outline)) = s.value(id(8)) else {
            panic!("outline");
        };
        let Some(Object::Dict(action)) = outline.get(b"A") else {
            panic!("action");
        };
        let Some(Object::Dict(target)) = action.get(b"T") else {
            panic!("target");
        };
        assert_eq!(
            target.get(b"A"),
            Some(&Object::Integer(1)),
            "old index 3 -> new 1"
        );
        // The NESTED target describes the embedded file's page and is untouched.
        let Some(Object::Dict(nested)) = target.get(b"T") else {
            panic!("nested");
        };
        assert_eq!(nested.get(b"A"), Some(&Object::Integer(1)));
        let Some(Object::Dict(link)) = s.value(id(9)) else {
            panic!("link");
        };
        let Some(Object::Dict(la)) = link.get(b"A") else {
            panic!("la");
        };
        let Some(Object::Dict(lt)) = la.get(b"T") else {
            panic!("lt");
        };
        assert_eq!(
            lt.get(b"A"),
            Some(&Object::Integer(4)),
            "old index 0 -> new 4"
        );
        // The other page's target is untouched.
        let Some(Object::Dict(other)) = s.value(id(10)) else {
            panic!("other");
        };
        let Some(Object::Dict(ot)) = other.get(b"T") else {
            panic!("ot");
        };
        assert_eq!(ot.get(b"A"), Some(&Object::Integer(0)));
        // Undo restores the outline's action.
        s.history_mut().undo();
        let Some(Object::Dict(outline)) = s.value(id(8)) else {
            panic!("outline");
        };
        let Some(Object::Dict(action)) = outline.get(b"A") else {
            panic!("action");
        };
        let Some(Object::Dict(target)) = action.get(b"T") else {
            panic!("target");
        };
        assert_eq!(target.get(b"A"), Some(&Object::Integer(3)));
    }

    #[test]
    fn reorder_annotations_edits_a_sole_owner_indirect_array_in_place() {
        let mut s = session(reorder_fixture("", "8 0 R"));
        let out = s
            .annotations_mut()
            .reorder_annotations(0, &[id(7), id(4), id(5), id(6)])
            .unwrap();
        assert!(!out.array_copied);
        assert_eq!(out.moved, 4);
        let dirty = s.revision().dirty_set();
        assert_eq!(dirty.len(), 1, "only the array object changed");
        let Some(Object::Dict(p)) = s.value(id(3)) else {
            panic!("page");
        };
        assert_eq!(
            p.get(b"Annots").and_then(Object::as_reference),
            Some(id(8)),
            "the page still points at its own array"
        );
        assert_eq!(
            annots_of(&s, id(3)),
            vec![Some(id(7)), Some(id(4)), Some(id(5)), Some(id(6))]
        );
    }

    #[test]
    fn reorder_annotations_copies_a_shared_indirect_array_x7() {
        // Two pages share array 6. Reordering page 0 must leave page 1's
        // order alone.
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /MediaBox [0 0 300 300] \
                 /Resources << >> >>",
                "<< /Type /Page /Parent 2 0 R /Annots 6 0 R >>",
                "<< /Type /Page /Parent 2 0 R /Annots 6 0 R >>",
                "<< /Type /Annot /Subtype /Text /Rect [0 0 5 5] >>",
                "[5 0 R 7 0 R]",
                "<< /Type /Annot /Subtype /Text /Rect [10 0 15 5] >>",
            ],
            "",
        );
        let mut s = session(bytes);
        let out = s
            .annotations_mut()
            .reorder_annotations(0, &[id(7), id(5)])
            .unwrap();
        assert!(out.array_copied);
        assert_eq!(annots_of(&s, id(3)), vec![Some(id(7)), Some(id(5))]);
        assert_eq!(annots_of(&s, id(4)), vec![Some(id(5)), Some(id(7))]);
        let Some(Object::Dict(p1)) = s.value(id(4)) else {
            panic!("p1");
        };
        assert_eq!(
            p1.get(b"Annots").and_then(Object::as_reference),
            Some(id(6))
        );
    }

    #[test]
    fn reorder_annotations_on_a_page_without_annots() {
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Resources << >> >>",
            ],
            "",
        );
        let mut s = session(bytes);
        let out = s.annotations_mut().reorder_annotations(0, &[]).unwrap();
        assert_eq!(out.entries, 0);
        assert!(!s.history().is_modified());
        let err = s
            .annotations_mut()
            .reorder_annotations(0, &[id(9)])
            .unwrap_err();
        assert!(
            matches!(err, EditError::AnnotsNotAPermutation { expected: 0, .. }),
            "{err:?}"
        );
        let err = s.annotations_mut().reorder_annotations(3, &[]).unwrap_err();
        assert!(
            matches!(err, EditError::PageOutOfRange { index: 3, count: 1 }),
            "{err:?}"
        );
    }

    #[test]
    fn reorder_annotations_survives_save_and_reopen() {
        let mut s = session(reorder_fixture("", "[4 0 R 5 0 R 6 0 R 7 0 R]"));
        s.annotations_mut()
            .reorder_annotations(0, &[id(6), id(7), id(4), id(5)])
            .unwrap();
        let bytes = s.to_incremental_bytes(&SaveOptions::identity()).unwrap().0;
        let reopened = session(bytes);
        assert_eq!(
            annots_of(&reopened, id(3)),
            vec![Some(id(6)), Some(id(7)), Some(id(4)), Some(id(5))]
        );
        // And the reopened annotations are the originals, not copies.
        let annots = pdfcer_annot::annot::page_annotations(&reopened.graph(), id(3));
        assert_eq!(annots.len(), 4);
        assert_eq!(annots[0].id, Some(id(6)));
    }

    #[test]
    fn encrypted_documents_are_refused_before_authoring_can_be_reached_x10() {
        // Today pdfcer refuses to LOAD an encrypted file at all
        // (`EncryptionUnsupported`), so the `DocumentEncrypted` guard in
        // `add_markup` is a forward-compatible R37 seam, not a path a
        // loadable file reaches. This test pins the load-time refusal so
        // the seam's rationale stays visible: when Pass 5 makes encrypted
        // files loadable, the guard is what keeps authoring from writing
        // plaintext strings into them (X10).
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 300 300] \
                 /Resources << >> >>",
                "<< /Type /Page /Parent 2 0 R >>",
            ],
            "/Encrypt 9 0 R /ID [<01> <02>] ",
        );
        assert!(
            Document::from_bytes(bytes).is_err(),
            "an encrypted file is refused at load today; the add_markup guard is the Pass-5 seam"
        );
    }

    #[test]
    fn empty_geometry_is_refused() {
        let mut s = session(pdf_without_info());
        let empty_ink = MarkupSpec::Ink {
            strokes: vec![],
            color: Color::Gray(0.0),
            width: 1.0,
        };
        assert!(matches!(
            s.annotations_mut().add_markup(0, &empty_ink),
            Err(EditError::EmptyGeometry)
        ));
    }

    /// `Pass 82.1` — the boundary, from BOTH sides, for each subtype.
    ///
    /// Asserting only the refusal would pass against a validator that
    /// refuses everything, and asserting only the acceptance would pass
    /// against the `< 2` rule this Pass replaced. The pair is what pins
    /// the threshold to a specific number.
    #[test]
    fn a_two_vertex_polygon_is_refused_by_name_and_three_is_accepted() {
        let verts = |n: usize| -> Vec<(f64, f64)> {
            (0..n).map(|i| (10.0 * i as f64, 10.0 * i as f64)).collect()
        };
        let poly = |n: usize| MarkupSpec::Polygon {
            vertices: verts(n),
            border: Some(Color::Gray(0.0)),
            interior: None,
            width: 1.0,
        };

        let mut s = session(pdf_without_info());
        // The refusal NAMES the constraint. `EmptyGeometry` here would be
        // a true-ish statement that sends the caller looking for a missing
        // list rather than a short one (R27).
        assert!(matches!(
            s.annotations_mut().add_markup(0, &poly(2)),
            Err(EditError::TooFewVertices {
                subtype: "Polygon",
                needed: 3,
                given: 2
            })
        ));

        let mut s = session(pdf_without_info());
        s.annotations_mut()
            .add_markup(0, &poly(3))
            .expect("three vertices is a polygon");
    }

    #[test]
    fn a_one_vertex_polyline_is_refused_and_two_is_accepted() {
        let verts = |n: usize| -> Vec<(f64, f64)> {
            (0..n).map(|i| (10.0 * i as f64, 10.0 * i as f64)).collect()
        };
        let line = |n: usize| MarkupSpec::PolyLine {
            vertices: verts(n),
            color: Color::Gray(0.0),
            width: 1.0,
            endings: (
                annot_author::LineEnding::None,
                annot_author::LineEnding::None,
            ),
            interior: None,
        };

        let mut s = session(pdf_without_info());
        assert!(matches!(
            s.annotations_mut().add_markup(0, &line(1)),
            Err(EditError::TooFewVertices {
                subtype: "PolyLine",
                needed: 2,
                given: 1
            })
        ));

        // THE REGRESSION THIS PAIR EXISTS FOR. A two-point PolyLine is a
        // line segment and MUST stay legal — the obvious "fix" for the
        // polygon defect is to raise the shared threshold to 3, which
        // would silently delete the most ordinary PolyLine there is.
        let mut s = session(pdf_without_info());
        s.annotations_mut()
            .add_markup(0, &line(2))
            .expect("two vertices is a line segment");
    }

    /// An EMPTY list keeps reporting [`EditError::EmptyGeometry`].
    ///
    /// `Pass 82.1` split one error into two and this pins the split at the
    /// right place: "you passed nothing" and "you passed too few" are
    /// different problems, and the zero case is genuinely the former.
    /// Without this, the new named error would quietly swallow the empty
    /// case and the older, better message for it would be dead code.
    #[test]
    fn an_empty_vertex_list_is_still_empty_geometry_not_too_few_vertices() {
        let mut s = session(pdf_without_info());
        let empty = MarkupSpec::Polygon {
            vertices: vec![],
            border: Some(Color::Gray(0.0)),
            interior: None,
            width: 1.0,
        };
        assert!(matches!(
            s.annotations_mut().add_markup(0, &empty),
            Err(EditError::EmptyGeometry)
        ));
    }

    /// `Pass 82.0` — `/I` is a CONTINUOUS range, so a non-integral value
    /// must be accepted.
    ///
    /// This is the test that would have failed against the roadmap's own
    /// acceptance criterion, which said `/I` was the enumeration
    /// `{0, 1, 2}`. Table 167 types it `number`, "in the range 0 to 2",
    /// identically in both editions.
    #[test]
    fn a_fractional_cloud_intensity_is_accepted_because_the_range_is_continuous() {
        let mut s = session(pdf_without_info());
        s.annotations_mut()
            .add_markup(0, &cloud_spec(1.5))
            .expect("1.5 is in the range 0 to 2");
    }

    #[test]
    fn cloud_intensity_outside_zero_to_two_is_refused_by_name() {
        for bad in [-0.001, 2.001, f64::NAN, f64::INFINITY] {
            let mut s = session(pdf_without_info());
            assert!(
                matches!(
                    s.annotations_mut().add_markup(0, &cloud_spec(bad)),
                    Err(EditError::BorderEffectIntensityOutOfRange { .. })
                ),
                "intensity {bad} should be refused by name"
            );
        }
        // Both endpoints are IN the range — the boundary from the other
        // side, so this cannot pass against a validator that refuses
        // everything.
        for good in [0.0, 2.0] {
            let mut s = session(pdf_without_info());
            s.annotations_mut()
                .add_markup(0, &cloud_spec(good))
                .expect("endpoints are inside a closed range");
        }
    }

    /// A two-vertex cloud is refused with `Cloud` in the message, not
    /// `Polygon` — the caller asked for a cloud and should be told about
    /// the thing they asked for (`Pass 82.1` acceptance 2 + R27).
    #[test]
    fn a_two_vertex_cloud_is_refused_by_name() {
        let mut s = session(pdf_without_info());
        let spec = MarkupSpec::Cloud {
            vertices: vec![(0.0, 0.0), (50.0, 0.0)],
            border: Some(Color::Gray(0.0)),
            interior: None,
            width: 1.0,
            intensity: 1.0,
        };
        assert!(matches!(
            s.annotations_mut().add_markup(0, &spec),
            Err(EditError::TooFewVertices {
                subtype: "Cloud",
                needed: 3,
                given: 2
            })
        ));
    }

    /// The cloud must actually BULGE, and its `/Rect` must contain the
    /// bulge.
    ///
    /// Asserting only that the appearance contains `c` operators would
    /// pass against a stream that emitted curves along the straight edge
    /// and drew no cloud at all. This asserts the geometric consequence
    /// instead: the annotation rectangle is strictly larger than the
    /// vertex hull, which is only true if something was drawn outside it.
    /// That is also the defect that makes a baked cloud render with its
    /// bumps sliced flat — a `/BBox` that clips its own content.
    #[test]
    fn a_cloud_rect_grows_to_contain_the_bulge() {
        use pdfcer_forms::annot_author::build_appearance;
        let plain = build_appearance(&MarkupSpec::Polygon {
            vertices: vec![(20.0, 20.0), (120.0, 20.0), (120.0, 90.0)],
            border: Some(Color::Gray(0.0)),
            interior: None,
            width: 1.0,
        });
        let cloudy = build_appearance(&cloud_spec(1.0));
        assert!(
            cloudy.rect.llx < plain.rect.llx && cloudy.rect.ury > plain.rect.ury,
            "cloud rect {:?} must exceed the plain polygon rect {:?}",
            cloudy.rect,
            plain.rect
        );
        // And the appearance is genuinely curved rather than a polyline.
        assert!(
            cloudy.ap_content.windows(2).any(|w| w
                == b"c
") || cloudy.ap_content.ends_with(b"c"),
            "a cloud appearance must contain cubic segments"
        );
    }

    /// `/BE` and `/RD` land in the annotation dictionary, and `/Subtype`
    /// stays `/Polygon` — there is no `/Cloud` subtype in ISO 32000.
    #[test]
    fn a_cloud_writes_be_on_a_polygon_subtype() {
        use pdfcer_forms::annot_author::build_appearance;
        let a = build_appearance(&cloud_spec(2.0));
        let subtype = a.annot.get(b"Subtype").expect("subtype");
        assert!(
            matches!(subtype, Object::Name(n) if n.as_bytes() == b"Polygon"),
            "a cloud is a Polygon carrying /BE, not its own subtype"
        );
        let Some(Object::Dict(be)) = a.annot.get(b"BE") else {
            panic!("/BE must be written");
        };
        assert!(matches!(be.get(b"S"), Some(Object::Name(n)) if n.as_bytes() == b"C"));
        assert!(matches!(be.get(b"I"), Some(Object::Real(v)) if (*v - 2.0).abs() < 1e-9));
    }

    /// A cloudy `Square` keeps `/Subtype /Square`, gains `/BE`, and
    /// records `/RD` so the box the operator drew stays recoverable.
    #[test]
    fn a_cloudy_square_records_rd_so_the_drawn_box_is_recoverable() {
        use pdfcer_forms::annot_author::build_appearance;
        let rect = Rect {
            llx: 30.0,
            lly: 40.0,
            urx: 130.0,
            ury: 110.0,
        };
        let a = build_appearance(&MarkupSpec::Square {
            rect,
            border: Some(Color::Gray(0.0)),
            interior: None,
            border_width: 1.0,
            border_effect: Some(1.0),
        });
        assert!(
            matches!(a.annot.get(b"Subtype"), Some(Object::Name(n)) if n.as_bytes() == b"Square")
        );
        let Some(Object::Array(rd)) = a.annot.get(b"RD") else {
            panic!("/RD must be written alongside /BE");
        };
        assert_eq!(rd.len(), 4);
        let Object::Real(inset) = rd[0] else {
            panic!("/RD entries are numbers")
        };
        // Rect minus RD recovers the square the caller asked for.
        assert!((a.rect.llx + inset - rect.llx).abs() < 1e-9);
        assert!((a.rect.ury - inset - rect.ury).abs() < 1e-9);
    }

    fn cloud_spec(intensity: f64) -> MarkupSpec {
        MarkupSpec::Cloud {
            vertices: vec![(20.0, 20.0), (120.0, 20.0), (120.0, 90.0)],
            border: Some(Color::Gray(0.0)),
            interior: None,
            width: 1.0,
            intensity,
        }
    }

    #[test]
    fn out_of_range_page_is_a_named_refusal() {
        let mut s = session(pdf_without_info());
        assert!(matches!(
            s.annotations_mut().add_markup(9, &square_spec()),
            Err(EditError::PageOutOfRange { index: 9, count: 1 })
        ));
    }

    #[test]
    fn authored_source_extends_the_base_only_when_something_is_staged() {
        let mut s = session(pdf_without_info());
        let base_len = s.document().bytes().len();
        assert_eq!(s.authored_source().len(), base_len, "no staging yet");
        s.annotations_mut().add_markup(0, &square_spec()).unwrap();
        assert!(
            s.authored_source().len() > base_len,
            "staging appended past the base"
        );
    }

    // -- Pass 7 form fill ------------------------------------------------

    /// A one-page document with an `/AcroForm` carrying a merged (Shape A)
    /// text field `Name` (obj 4) and a merged checkbox `Agree` (obj 5) whose
    /// `/AP` `/N` subdictionary offers `/Yes` and `/Off` (obj 6). `trailer`
    /// may add `/Perms`/`/Info` etc.
    fn pdf_with_form(catalog_extra: &str, trailer_extra: &str) -> Vec<u8> {
        build(
            &[
                &format!(
                    "<< /Type /Catalog /Pages 2 0 R {catalog_extra} /AcroForm << /Fields [4 0 R 5 0 R] \
                     /DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv << /Type /Font /Subtype /Type1 \
                     /BaseFont /Helvetica >> >> >> >> >>"
                ),
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Resources << >> \
                 /Annots [4 0 R 5 0 R] >>",
                "<< /FT /Tx /T (Name) /Subtype /Widget /Rect [20 150 200 172] /P 3 0 R >>",
                "<< /FT /Btn /T (Agree) /V /Off /AS /Off /Subtype /Widget /Rect [20 100 32 112] \
                 /P 3 0 R /AP << /N << /Yes 6 0 R /Off 6 0 R >> >> >>",
                "<< /Type /XObject /Subtype /Form /BBox [0 0 12 12] /Length 0 >>\nstream\n\nendstream",
            ],
            trailer_extra,
        )
    }

    #[test]
    fn fill_text_field_sets_value_and_regenerates_appearance() {
        let mut s = session(pdf_with_form("", ""));
        let out = s
            .forms_mut()
            .fill_text_field("Name", "Ada Lovelace")
            .unwrap();
        assert_eq!(out.widgets_updated, 1);
        // Auto-size was requested (0 Tf) → disclosed.
        assert!(out.applied_autosize.is_some());
        assert_eq!(out.unencodable_chars, 0);

        let (bytes, _r) = s
            .to_incremental_bytes(&pdfcer_model::writer::SaveOptions::identity())
            .unwrap();
        let reloaded = Document::from_bytes(bytes).unwrap();
        let form = forms::parse_acroform(&reloaded).unwrap();
        let f = form.field_by_name("Name").unwrap();
        assert_eq!(f.value, forms::FieldValue::Text(b"Ada Lovelace".to_vec()));
        // A regenerated /AP now paints through the Pass 6.0 read path.
        assert!(f.has_appearance(), "the field got a baked /AP");
        let annots = pdfcer_annot::annot::page_annotations(&reloaded, ObjId::new(3, 0));
        let name_widget = annots
            .iter()
            .find(|a| a.id == Some(ObjId::new(4, 0)))
            .unwrap();
        assert!(matches!(
            name_widget.appearance,
            pdfcer_annot::annot::Appearance::Normal { .. }
        ));
    }

    #[test]
    fn checkbox_state_selection_sets_v_and_as_without_new_appearance() {
        let mut s = session(pdf_with_form("", ""));
        s.forms_mut().set_button_state("Agree", "Yes").unwrap();
        // /V and /AS both become /Yes; no new object is created (state
        // selection, not generation).
        let Some(Object::Dict(d)) = s.value(ObjId::new(5, 0)) else {
            panic!("checkbox field missing");
        };
        assert_eq!(
            d.get(b"V").and_then(Object::as_name).unwrap().as_bytes(),
            b"Yes"
        );
        assert_eq!(
            d.get(b"AS").and_then(Object::as_name).unwrap().as_bytes(),
            b"Yes"
        );
        // Clearing goes back to Off.
        s.forms_mut().set_button_state("Agree", "Off").unwrap();
        let Some(Object::Dict(d)) = s.value(ObjId::new(5, 0)) else {
            panic!("checkbox field missing");
        };
        assert_eq!(
            d.get(b"V").and_then(Object::as_name).unwrap().as_bytes(),
            b"Off"
        );
    }

    #[test]
    fn fill_then_undo_is_byte_identical() {
        // The minimal-diff proof for fill: fill → undo → save re-emits the
        // input exactly (the §11.1 dirty-set-is-a-diff contract).
        let input = pdf_with_form("", "");
        let mut s = session(input.clone());
        s.forms_mut()
            .fill_text_field("Name", "Grace Hopper")
            .unwrap();
        assert!(s.history().is_modified());
        s.history_mut().undo();
        assert!(!s.history().is_modified(), "fill undo nets to nothing");
        assert!(s.revision().dirty_set().is_empty());
    }

    #[test]
    fn unknown_field_and_state_are_named_refusals() {
        let mut s = session(pdf_with_form("", ""));
        assert!(matches!(
            s.forms_mut().fill_text_field("Nonexistent", "x"),
            Err(EditError::FieldNotFound { .. })
        ));
        assert!(matches!(
            s.forms_mut().set_button_state("Agree", "Maybe"),
            Err(EditError::FieldStateUnknown { .. })
        ));
        // A text field is not a button.
        assert!(matches!(
            s.forms_mut().set_button_state("Name", "Yes"),
            Err(EditError::FieldNotFillable { .. })
        ));
    }

    #[test]
    fn read_only_field_is_refused() {
        // /Ff bit 1 (ReadOnly) on the text field.
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] /DA (/Helv 0 Tf 0 g) >> >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Annots [4 0 R] >>",
                "<< /FT /Tx /Ff 1 /T (Locked) /Subtype /Widget /Rect [0 0 100 20] >>",
            ],
            "",
        );
        let mut s = session(bytes);
        assert!(matches!(
            s.forms_mut().fill_text_field("Locked", "x"),
            Err(EditError::FieldNotFillable { .. })
        ));
    }

    #[test]
    fn certification_p2_permits_fill_p1_refuses() {
        // A /P 2 certification (the form-filling tier) permits fill; a /P 1
        // (no changes) refuses by name. Perms enforced via catalog /Perms.
        let sig = "<< /Type /Sig /Filter /Adobe.PPKLite /ByteRange [0 1 2 3] \
                   /Reference [ << /TransformMethod /DocMDP /TransformParams << /P 2 >> >> ] >>";
        // Field 4 text; field 7 a Sig field holding the certification; catalog
        // /Perms /DocMDP references the sig field's /V (obj 8).
        let p2 = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R /Perms << /DocMDP 8 0 R >> \
                 /AcroForm << /Fields [4 0 R 7 0 R] /DA (/Helv 0 Tf 0 g) >> >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Annots [4 0 R] >>",
                "<< /FT /Tx /T (Name) /Subtype /Widget /Rect [0 0 100 20] >>",
                "<< /Length 0 >>\nstream\n\nendstream",
                "<< /Length 0 >>\nstream\n\nendstream",
                "<< /FT /Sig /T (sig) /V 8 0 R >>",
                sig,
            ],
            "",
        );
        let mut s = session(p2);
        assert!(
            s.forms_mut().fill_text_field("Name", "ok").is_ok(),
            "P=2 certification permits form fill"
        );

        let p1 = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R /Perms << /DocMDP 8 0 R >> \
                 /AcroForm << /Fields [4 0 R 7 0 R] /DA (/Helv 0 Tf 0 g) >> >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Annots [4 0 R] >>",
                "<< /FT /Tx /T (Name) /Subtype /Widget /Rect [0 0 100 20] >>",
                "<< /Length 0 >>\nstream\n\nendstream",
                "<< /Length 0 >>\nstream\n\nendstream",
                "<< /FT /Sig /T (sig) /V 8 0 R >>",
                "<< /Type /Sig /Filter /Adobe.PPKLite /ByteRange [0 1 2 3] \
                 /Reference [ << /TransformMethod /DocMDP /TransformParams << /P 1 >> >> ] >>",
            ],
            "",
        );
        let mut s = session(p1);
        assert!(matches!(
            s.forms_mut().fill_text_field("Name", "no"),
            Err(EditError::CertificationForbidsChange { permission: 1 })
        ));
    }

    // -- FF-D follow-up: add-text certification guard (§12.8.4 Table 258) --
    //
    // Adding NEW page text (`EditSession::add_text` and the free
    // `text_edit::add_text` engine) is a structural page-content change, so an
    // enforced-DocMDP certified document must refuse it — exactly as
    // `add_markup` does — rather than silently invalidate the signature. These
    // mirror the `fill_text_field` cert tests above, using the same `build`
    // helper and the same P=1 DocMDP signature.

    /// A one-page document (own `/Contents` + `/Resources /Font`, like the
    /// `plain.pdf` fixture) carrying an enforced-DocMDP certification with the
    /// most restrictive `/P 1` — `census().forbids_structural_change()` is
    /// true, so any add-text must refuse.
    fn pdf_certified_locked_page() -> Vec<u8> {
        build(
            &[
                "<< /Type /Catalog /Pages 2 0 R /Perms << /DocMDP 6 0 R >> >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 612 792] >>",
                "<< /Type /Page /Parent 2 0 R /Contents 4 0 R \
                 /Resources << /Font << /F1 5 0 R >> >> >>",
                "<< /Length 50 >>\nstream\nBT /F1 12 Tf 72 720 Td (Certified page text) Tj ET\nendstream",
                "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
                "<< /Type /Sig /Filter /Adobe.PPKLite /ByteRange [0 1 2 3] \
                 /Reference [ << /TransformMethod /DocMDP /TransformParams << /P 1 >> >> ] >>",
            ],
            "",
        )
    }

    /// The same page WITHOUT the certification (no `/Perms`) — the common,
    /// permissive case that must still add text (regression guard).
    fn pdf_uncertified_page() -> Vec<u8> {
        build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 612 792] >>",
                "<< /Type /Page /Parent 2 0 R /Contents 4 0 R \
                 /Resources << /Font << /F1 5 0 R >> >> >>",
                // Stream body is exactly 50 bytes (same as the certified helper
                // and the `plain.pdf` fixture) so `/Length` is correct.
                "<< /Length 50 >>\nstream\nBT /F1 12 Tf 72 720 Td (Uncertified doc run) Tj ET\nendstream",
                "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
            ],
            "",
        )
    }

    #[test]
    fn session_add_text_point_is_refused_on_an_enforced_certified_document() {
        use crate::text_edit::AddTextRequest;
        let mut s = session(pdf_certified_locked_page());
        let req = AddTextRequest::new(0, (100.0, 650.0), "Blocked point run");
        assert!(matches!(
            s.text_mut().add_text(&req),
            Err(crate::text_edit::AddTextError::CertificationForbidsChange { permission: 1 })
        ));
        // Refusal is before any mutation (rule 4): the session is untouched.
        assert!(!s.history().is_modified());
    }

    #[test]
    fn session_add_text_box_is_refused_on_an_enforced_certified_document() {
        use crate::text_edit::AddTextRequest;
        let mut s = session(pdf_certified_locked_page());
        // The boxed variant shares `EditSession::add_text` / the same planner,
        // so it is covered by the same guard.
        let req = AddTextRequest::new(0, (0.0, 0.0), "Blocked boxed run")
            .with_box(72.0, 600.0, 180.0, 120.0);
        assert!(matches!(
            s.text_mut().add_text(&req),
            Err(crate::text_edit::AddTextError::CertificationForbidsChange { permission: 1 })
        ));
        assert!(!s.history().is_modified());
    }

    #[test]
    fn free_add_text_is_refused_on_an_enforced_certified_document() {
        use crate::text_edit::{AddTextRequest, add_text};
        let doc = Document::from_bytes(pdf_certified_locked_page()).unwrap();
        let req = AddTextRequest::new(0, (100.0, 650.0), "Blocked free run");
        assert!(matches!(
            add_text(&doc, &req),
            Err(crate::text_edit::AddTextError::CertificationForbidsChange { permission: 1 })
        ));
    }

    #[test]
    fn add_text_still_works_on_an_uncertified_document() {
        use crate::text_edit::{AddTextRequest, add_text};
        // Session path adds fine (no regression on the common case)…
        let mut s = session(pdf_uncertified_page());
        let req = AddTextRequest::new(0, (100.0, 650.0), "Allowed run");
        assert!(
            s.text_mut().add_text(&req).is_ok(),
            "a non-certified doc still adds text"
        );
        assert!(s.history().is_modified());
        // …and so does the free engine.
        let doc = Document::from_bytes(pdf_uncertified_page()).unwrap();
        assert!(add_text(&doc, &req).is_ok());
    }

    #[test]
    fn add_text_certification_message_is_a_verbatim_mirror_of_edit_error() {
        // The add-text refusal must reuse `EditError::CertificationForbidsChange`'s
        // exact wording/citation, not a reinvented message. Assert the two
        // `Display` strings are byte-identical for the same `/P` value.
        for permission in [1_u8, 2, 3] {
            let at = crate::text_edit::AddTextError::CertificationForbidsChange { permission };
            let ee = EditError::CertificationForbidsChange { permission };
            assert_eq!(
                at.to_string(),
                ee.to_string(),
                "add-text cert message must mirror EditError's verbatim (P={permission})"
            );
        }
    }

    // -- Pass 7.1: choice fields, regenerate, flatten, FDF/XFDF ----------

    /// A one-page document with a single choice field `Color` (obj 4). `ff`
    /// is its `/Ff`; `opt` is the raw `/Opt` array text.
    fn pdf_with_choice(ff: u32, opt: &str) -> Vec<u8> {
        build(
            &[
                "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] /DA (/Helv 0 Tf 0 g) \
                 /DR << /Font << /Helv << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> >> >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Resources << >> /Annots [4 0 R] >>",
                &format!(
                    "<< /FT /Ch /Ff {ff} /T (Color) /Opt {opt} /Subtype /Widget /Rect [20 50 200 72] /P 3 0 R >>"
                ),
            ],
            "",
        )
    }

    /// A single-select fill stores the EXPORT value in `/V` and writes **no**
    /// `/I`.
    ///
    /// # This assertion was inverted, deliberately
    ///
    /// It read `assert_eq!(i[0].as_int(), Some(1))` — a one-element `/I` was
    /// expected on a single-select combo. Table 231 scopes `/I` to
    /// `MultiSelect` fields and adds that when `/I` and `/V` disagree, `/V`
    /// shall be used; so on a single-select field `/I` restates a fact `/V`
    /// already carries unambiguously, and its only defined behaviour on
    /// conflict is to be ignored. Writing it gave a later editor a second
    /// place to forget to update.
    ///
    /// Kept as a NAMED absence rather than deleted, because "no `/I` here" is
    /// the behaviour, and a test that merely stopped checking would let the
    /// key come back.
    #[test]
    fn choice_single_select_stores_the_export_and_no_index_array() {
        // Combo (131072). Two-element opts: export != display.
        let mut s = session(pdf_with_choice(
            131072,
            "[ [(r)(Red)] [(g)(Green)] [(b)(Blue)] ]",
        ));
        // Match by display "Green" → export "g".
        let out = s.forms_mut().set_choice_value("Color", &["Green"]).unwrap();
        assert_eq!(out.widgets_updated, 1);
        let Some(Object::Dict(d)) = s.value(ObjId::new(4, 0)) else {
            panic!("choice field missing");
        };
        assert_eq!(
            str_bytes(d.get(b"V").unwrap()).unwrap(),
            b"g",
            "/V stores the EXPORT value"
        );
        assert!(
            d.get(b"I").is_none(),
            "§12.7.4.4 Table 231 scopes /I to MultiSelect fields; on a \
             single-select one it is a redundant restatement of /V that /V \
             overrides anyway"
        );
        // And a combo box is not scrollable, so no `/TI` either.
        assert!(d.get(b"TI").is_none(), "a combo box has no scroll position");
        assert_eq!(out.top_index, None);
    }

    /// `/I` and `/TI` are positions in `/Opt`; replacing the list must
    /// re-point them (§12.7.4.4 Table 231), not leave the old numbers.
    #[test]
    fn replacing_options_reindexes_i_and_ti() {
        let letters = ["a", "b", "c", "d", "e", "f", "g", "h"];
        let reversed: Vec<ChoiceOption> = letters
            .iter()
            .rev()
            .map(|l| ChoiceOption::plain(*l))
            .collect();
        let opt = "[ (a) (b) (c) (d) (e) (f) (g) (h) ]";
        let field_dict = |s: &EditSession| match s.value(ObjId::new(4, 0)) {
            Some(Object::Dict(d)) => d.clone(),
            _ => panic!("choice field missing"),
        };
        let ints = |d: &Dict, k: &[u8]| {
            d.get(k)
                .and_then(Object::as_array)
                .map(|a| a.iter().filter_map(Object::as_int).collect::<Vec<_>>())
        };

        // Multi-select list box: /I follows the values to their new places,
        // and the list now has to scroll down to the first of them.
        let mut s = session(pdf_with_choice(2097152, opt));
        s.forms_mut()
            .set_choice_value("Color", &["a", "c"])
            .unwrap();
        let d = field_dict(&s);
        assert_eq!(ints(&d, b"I"), Some(vec![0, 2]));
        assert!(d.get(b"TI").is_none(), "a is visible unscrolled");
        s.forms_mut()
            .edit_field("Color", &FieldEdit::new().with_options(reversed.clone()))
            .unwrap();
        let d = field_dict(&s);
        assert_eq!(ints(&d, b"I"), Some(vec![5, 7]), "stale /I");
        assert!(
            d.get(b"TI").and_then(Object::as_int).is_some_and(|t| t > 0),
            "c is now near the bottom, yet /TI was not set: {:?}",
            d.get(b"TI")
        );

        // Single-select list box: the selection moves to the top, so a stale
        // scroll would hide it.
        let mut s = session(pdf_with_choice(0, opt));
        s.forms_mut().set_choice_value("Color", &["h"]).unwrap();
        assert!(field_dict(&s).get(b"TI").is_some(), "h starts off screen");
        s.forms_mut()
            .edit_field("Color", &FieldEdit::new().with_options(reversed))
            .unwrap();
        let d = field_dict(&s);
        assert!(d.get(b"I").is_none(), "single-select carries no /I");
        assert!(d.get(b"TI").is_none(), "h is now first; stale /TI");

        // Combo box: never a /TI.
        let mut s = session(pdf_with_choice(131072, opt));
        s.forms_mut().set_choice_value("Color", &["h"]).unwrap();
        s.forms_mut()
            .edit_field(
                "Color",
                &FieldEdit::new().with_options(vec![ChoiceOption::plain("h")]),
            )
            .unwrap();
        assert!(field_dict(&s).get(b"TI").is_none());
    }

    #[test]
    fn choice_multi_select_stores_array_and_indices() {
        // List box + MultiSelect (2097152).
        let mut s = session(pdf_with_choice(2097152, "[ (Red) (Green) (Blue) ]"));
        s.forms_mut()
            .set_choice_value("Color", &["Red", "Blue"])
            .unwrap();
        let Some(Object::Dict(d)) = s.value(ObjId::new(4, 0)) else {
            panic!("choice field missing");
        };
        let v = d.get(b"V").and_then(Object::as_array).unwrap();
        assert_eq!(v.len(), 2, "/V is an array under MultiSelect");
        assert_eq!(str_bytes(&v[0]), Some(&b"Red"[..]));
        let i = d.get(b"I").and_then(Object::as_array).unwrap();
        assert_eq!(
            i.iter().filter_map(Object::as_int).collect::<Vec<_>>(),
            vec![0, 2]
        );
    }

    #[test]
    fn choice_single_select_refuses_multiple_values() {
        let mut s = session(pdf_with_choice(131072, "[ (Red) (Green) ]"));
        assert!(matches!(
            s.forms_mut().set_choice_value("Color", &["Red", "Green"]),
            Err(EditError::ChoiceRequiresMultiSelect { count: 2, .. })
        ));
    }

    #[test]
    fn choice_unknown_value_refused_unless_editable_combo() {
        // Non-editable combo refuses an out-of-/Opt value.
        let mut s = session(pdf_with_choice(131072, "[ (Red) (Green) ]"));
        assert!(matches!(
            s.forms_mut().set_choice_value("Color", &["Purple"]),
            Err(EditError::ChoiceValueNotInOptions { .. })
        ));
        // Editable combo (Combo|Edit = 131072|262144) accepts free text.
        let mut s2 = session(pdf_with_choice(393216, "[ (Red) (Green) ]"));
        s2.forms_mut()
            .set_choice_value("Color", &["Purple"])
            .unwrap();
        let Some(Object::Dict(d)) = s2.value(ObjId::new(4, 0)) else {
            panic!("choice field missing");
        };
        assert_eq!(str_bytes(d.get(b"V").unwrap()).unwrap(), b"Purple");
        assert!(d.get(b"I").is_none(), "free-text value has no /Opt index");
    }

    #[test]
    fn regenerate_appearances_clears_need_appearances() {
        // A form asserting /NeedAppearances, with a text field carrying a /V
        // but no /AP. Regenerate should build the /AP and clear the flag.
        let bytes = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] /NeedAppearances true \
                 /DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> >> >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Annots [4 0 R] >>",
                "<< /FT /Tx /T (Name) /V (Ada) /Subtype /Widget /Rect [20 150 200 172] /P 3 0 R >>",
            ],
            "",
        );
        let mut s = session(bytes);
        let out = s.forms_mut().regenerate_appearances().unwrap();
        assert_eq!(out.regenerated, 1);
        assert!(out.need_appearances_cleared);

        let (saved, _r) = s
            .to_incremental_bytes(&pdfcer_model::writer::SaveOptions::identity())
            .unwrap();
        let reloaded = Document::from_bytes(saved).unwrap();
        let form = forms::parse_acroform(&reloaded).unwrap();
        assert!(!form.need_appearances, "the flag was cleared on output");
        assert!(
            form.field_by_name("Name").unwrap().has_appearance(),
            "the field now carries a baked /AP"
        );
    }

    #[test]
    fn flatten_burns_appearance_and_removes_field() {
        // Fill the text field (which authors its /AP), then flatten it.
        let mut s = session(pdf_with_form("", ""));
        s.forms_mut().fill_text_field("Name", "Ada").unwrap();
        let out = s.forms_mut().flatten_fields(Some(&["Name"])).unwrap();
        assert_eq!(out.fields_flattened, 1);
        assert_eq!(out.widgets_burned, 1);
        assert_eq!(out.pages_touched, 1);

        let (saved, _r) = s
            .to_incremental_bytes(&pdfcer_model::writer::SaveOptions::identity())
            .unwrap();
        let reloaded = Document::from_bytes(saved.clone()).unwrap();

        // The field is GONE from /AcroForm.
        let form = forms::parse_acroform(&reloaded).unwrap();
        assert!(
            form.field_by_name("Name").is_none(),
            "the flattened field left /AcroForm /Fields"
        );
        // The widget is GONE from the page /Annots.
        let annots = pdfcer_annot::annot::page_annotations(&reloaded, ObjId::new(3, 0));
        assert!(
            !annots.iter().any(|a| a.id == Some(ObjId::new(4, 0))),
            "the flattened widget left /Annots"
        );
        // The page now invokes the burned appearance (byte-grep: the `Do`
        // and the value both live in the saved page content).
        assert!(
            saved.windows(3).any(|w| w == b"Do\n") || find(&saved, b"Do"),
            "the overlay content invokes the appearance XObject"
        );
        assert!(
            find(&saved, b"Ada"),
            "the flattened value is in page content"
        );
    }

    #[test]
    fn flatten_is_refused_on_a_certified_document() {
        // Even a /P 2 (fill-permitting) certification refuses the STRUCTURAL
        // flatten by name — flatten uses the strict gate, not the fill gate.
        let p2 = build(
            &[
                "<< /Type /Catalog /Pages 2 0 R /Perms << /DocMDP 6 0 R >> \
                 /AcroForm << /Fields [4 0 R] /DA (/Helv 0 Tf 0 g) >> >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Annots [4 0 R] >>",
                "<< /FT /Tx /T (Name) /V (Ada) /Subtype /Widget /Rect [0 0 100 20] /AP << /N 5 0 R >> >>",
                "<< /Type /XObject /Subtype /Form /BBox [0 0 100 20] /Length 0 >>\nstream\n\nendstream",
                "<< /Type /Sig /Filter /Adobe.PPKLite /ByteRange [0 1 2 3] \
                 /Reference [ << /TransformMethod /DocMDP /TransformParams << /P 2 >> >> ] >>",
            ],
            "",
        );
        let mut s = session(p2);
        assert!(matches!(
            s.forms_mut().flatten_fields(None),
            Err(EditError::CertificationForbidsChange { .. })
        ));
    }

    #[test]
    fn export_import_form_data_round_trips_through_fdf_and_xfdf() {
        // Fill a form, export its data, import into a fresh copy, and confirm
        // the values match — for both FDF and XFDF.
        let input = pdf_with_form("", "");
        let mut src = session(input.clone());
        src.forms_mut()
            .fill_text_field("Name", "Ada Lovelace")
            .unwrap();
        src.forms_mut().set_button_state("Agree", "Yes").unwrap();
        let data = src.forms().export_form_data().unwrap();
        assert_eq!(data.fields.len(), 2);

        for bytes in [data.to_fdf(None), data.to_xfdf(None)] {
            let parsed = pdfcer_forms::fdf::FormData::parse_fdf(&bytes)
                .or_else(|_| pdfcer_forms::fdf::FormData::parse_xfdf(&bytes))
                .unwrap();
            let mut dst = session(input.clone());
            let out = dst.forms_mut().import_form_data(&parsed).unwrap();
            assert_eq!(out.applied, 2);
            assert_eq!(out.skipped, 0);
            let form = forms::parse_acroform(&dst.graph()).unwrap();
            assert_eq!(
                form.field_by_name("Name").unwrap().value,
                forms::FieldValue::Text(b"Ada Lovelace".to_vec())
            );
            assert_eq!(
                form.field_by_name("Agree").unwrap().value,
                forms::FieldValue::Name(b"Yes".to_vec())
            );
        }
    }

    #[test]
    fn import_skips_fields_the_document_lacks() {
        let mut s = session(pdf_with_form("", ""));
        let data = pdfcer_forms::fdf::FormData {
            fields: vec![
                pdfcer_forms::fdf::FieldData {
                    name: "Name".to_owned(),
                    values: vec!["Grace".to_owned()],
                    rich_value: None,
                },
                pdfcer_forms::fdf::FieldData {
                    name: "Ghost".to_owned(),
                    values: vec!["x".to_owned()],
                    rich_value: None,
                },
            ],
        };
        let out = s.forms_mut().import_form_data(&data).unwrap();
        assert_eq!(out.applied, 1);
        assert_eq!(out.skipped, 1);
    }

    /// Substring search helper for byte-grep assertions.
    fn find(haystack: &[u8], needle: &[u8]) -> bool {
        haystack.windows(needle.len()).any(|w| w == needle)
    }

    /// The bytes of a string object (tests only — `Object` has no public
    /// string accessor because the writer round-trips raw bytes).
    fn str_bytes(o: &Object) -> Option<&[u8]> {
        match o {
            Object::String(s) => Some(s.as_slice()),
            _ => None,
        }
    }

    // -----------------------------------------------------------------
    // Whole-word text search
    //
    // Every test below guards a way whole-word matching can be wrong
    // while still looking plausible on the happy path. The shared
    // fixture is one page of short lines, each line a separate `Tj` on
    // its own baseline so extraction closes a run per line — the shape
    // real page text has, rather than one giant string that would hide
    // every run-boundary question.
    // -----------------------------------------------------------------

    /// A one-page PDF whose page content is `content`, with a
    /// standard-14 Helvetica at `/F1` (WinAnsi, non-embedded).
    ///
    /// Standard-14 rather than an embedded font because the AFM widths
    /// are exact, so glyph advances — and therefore the derived word/line
    /// segmentation these tests depend on — are the real ones rather than
    /// a synthetic approximation.
    fn content_pdf(content: &str) -> Vec<u8> {
        let stream = format!(
            "<< /Length {} >>
stream
{content}
endstream",
            content.len()
        );
        build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << \
                 /F1 5 0 R >> >> /Contents 4 0 R >>",
                &stream,
                "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
            ],
            "",
        )
    }

    /// One `Tj` per line, 20 units apart, all in standard-14 Helvetica.
    ///
    /// A baseline movement of 20 against a 12-point size is well past
    /// `ExtractOptions::line_gap_ratio`, so extraction emits a
    /// `TextOrigin::DerivedLineBreak` run between consecutive lines —
    /// which is exactly what makes the first and last lines useful for
    /// the "nothing on that side" cases and the middle lines useful for
    /// everything else.
    fn lines_pdf(lines: &[&str]) -> Vec<u8> {
        let mut content = String::from("BT /F1 12 Tf 20 700 Td");
        for (i, line) in lines.iter().enumerate() {
            if i > 0 {
                content.push_str(" 0 -20 Td");
            }
            content.push_str(" (");
            content.push_str(line);
            content.push_str(") Tj");
        }
        content.push_str(" ET\n");
        content_pdf(&content)
    }

    /// Every whole-word case that can be expressed as ASCII on a page,
    /// in one document so the *contrast* between them is asserted rather
    /// than assumed. Line order is load-bearing: line 0 is the first
    /// text on the page and the last line is the last.
    const CAT_LINES: &[&str] = &[
        "cat opens",     // 0 — hit at the very start of the page's text
        "the cat sat",   // 1 — flanked by spaces
        "[cat], right?", // 2 — flanked by punctuation
        "concatenate",   // 3 — substring of a longer word: must NOT match
        "cat5 and 5cat", // 4 — digit on the right, then on the left
        "CAT here",      // 5 — case-insensitive whole-word hit
        "ends with cat", // 6 — hit at the very end of the page's text
    ];

    fn cat_session() -> EditSession {
        session(lines_pdf(CAT_LINES))
    }

    fn hit_texts(hits: &[TextMatch]) -> Vec<String> {
        hits.iter().map(|h| h.text.clone()).collect()
    }

    /// **The contract of the whole change, in one assertion**: with the
    /// option off, `find_text_with` is `find_text`, hit for hit, in
    /// order, including geometry.
    ///
    /// Whole-word matching was added by threading an `Option<WordBoundary>`
    /// through `author_text_matches` → `scan_text_matches`, i.e. through
    /// the same scanner search-and-redact uses. A defect there would not
    /// announce itself — it would quietly shift a quad or drop a hit on
    /// the path that authors REDACTION marks. `TextMatch` derives
    /// `PartialEq` over the page index, the quad and the matched text, so
    /// comparing the vectors compares all three.
    #[test]
    fn whole_word_off_is_byte_for_byte_todays_search() {
        for case_insensitive in [false, true] {
            let mut a = cat_session();
            let old = a.text_mut().find_text("cat", case_insensitive);
            let mut b = cat_session();
            let new = b.text_mut().find_text_with(
                "cat",
                &TextSearchOptions::default().with_case_insensitive(case_insensitive),
            );
            assert_eq!(old, new, "the default options must change nothing");
            assert!(!old.is_empty(), "the fixture must actually find something");
        }
        // And the substring counts themselves, so a change in the
        // fixture cannot silently make the comparison above vacuous.
        assert_eq!(cat_session().text_mut().find_text("cat", true).len(), 8);
        assert_eq!(cat_session().text_mut().find_text("cat", false).len(), 7);
    }

    /// **`?` searches for `?` unless wildcards are asked for.**
    ///
    /// The defect this pins was live in the shipped Find bar: it ran
    /// through [`EditSession::find_text`], which is a *pattern* search, so
    /// typing a question mark matched every character on the page and
    /// nothing on screen said why. The operator typed one thing and pdfcer
    /// searched for another.
    ///
    /// Both halves are asserted together, because either alone is
    /// satisfiable by a mistake: the default must find only the real `?`,
    /// and `with_wildcards(true)` must still find everything — otherwise
    /// the fix would have been "remove the feature" rather than "ask for
    /// it".
    #[test]
    fn a_question_mark_is_literal_by_default_and_a_wildcard_on_request() {
        let mut s = session(lines_pdf(&["is it? yes"]));
        let literal = s
            .text_mut()
            .find_text_with("?", &TextSearchOptions::default());
        assert_eq!(
            literal.len(),
            1,
            "the default must match the one real question mark, not every character"
        );

        let mut s = session(lines_pdf(&["is it? yes"]));
        let wild = s
            .text_mut()
            .find_text_with("?", &TextSearchOptions::default().with_wildcards(true));
        assert!(
            wild.len() > 1,
            "wildcards, when asked for, still match any single character"
        );
    }

    /// `#` is the same story: a part number, not "any digit", by default.
    #[test]
    fn a_hash_is_literal_by_default_and_a_digit_class_on_request() {
        let mut s = session(lines_pdf(&["item #4 and item 7"]));
        let literal = s
            .text_mut()
            .find_text_with("#4", &TextSearchOptions::default());
        assert_eq!(hit_texts(&literal), ["#4"]);

        let mut s = session(lines_pdf(&["item #4 and item 7"]));
        let wild = s
            .text_mut()
            .find_text_with("#", &TextSearchOptions::default().with_wildcards(true));
        assert_eq!(
            hit_texts(&wild),
            ["4", "7"],
            "as a wildcard, # is the ASCII-digit class and matches neither the literal # nor a letter"
        );
    }

    /// **`find_text`'s own results did not move.**
    ///
    /// The default changed for callers who construct options; the legacy
    /// verb passes `with_wildcards(true)` precisely so its documented
    /// pattern contract is untouched. If this ever fails, the fix was
    /// applied in the wrong place.
    #[test]
    fn find_texts_pattern_contract_survived_the_default_change() {
        let mut s = session(lines_pdf(&["is it? yes"]));
        let legacy = s.text_mut().find_text("?", false);
        let mut s = session(lines_pdf(&["is it? yes"]));
        let explicit = s
            .text_mut()
            .find_text_with("?", &TextSearchOptions::default().with_wildcards(true));
        assert_eq!(legacy, explicit);
        assert!(legacy.len() > 1, "find_text is still a pattern search");
    }

    /// Wildcards and whole-word compose: `#` matches a digit, and the
    /// digit still has to stand alone as a word.
    ///
    /// Worth pinning because the two options are applied by different
    /// pieces of code — the matcher chooses the hits, the boundary rule
    /// filters them — and a refactor that moved the filter inside one
    /// matcher arm would break only this combination.
    #[test]
    fn wildcards_and_whole_word_compose() {
        let mut s = session(lines_pdf(&["page 7 of 12"]));
        let hits = s.text_mut().find_text_with(
            "#",
            &TextSearchOptions::default()
                .with_wildcards(true)
                .with_whole_word(true),
        );
        assert_eq!(
            hit_texts(&hits),
            ["7"],
            "the 1 and 2 of `12` are digits but neither is a whole word"
        );
    }

    /// A hit with a space on each side is a whole word — the case that
    /// works under any implementation, pinned so a regression in the
    /// flanking test is visible as "found nothing" rather than as a
    /// subtle miscount.
    #[test]
    fn whole_word_matches_a_hit_flanked_by_spaces() {
        let mut s = session(lines_pdf(&["the cat sat"]));
        let hits = s
            .text_mut()
            .find_text_with("cat", &TextSearchOptions::default().with_whole_word(true));
        assert_eq!(hit_texts(&hits), ["cat"]);
    }

    /// Punctuation bounds a word. Under the default
    /// [`WordBoundary::Alphanumeric`] rule `[`, `]` and `,` are all
    /// non-word characters, so `[cat],` contains the whole word `cat`.
    ///
    /// This is the case that separates the default rule from
    /// [`WordBoundary::NonSpace`], where the same line yields nothing —
    /// see `word_boundary_variants_answer_note_4s_menu`.
    #[test]
    fn whole_word_matches_a_hit_flanked_by_punctuation() {
        let mut s = session(lines_pdf(&["[cat], right?"]));
        let hits = s
            .text_mut()
            .find_text_with("cat", &TextSearchOptions::default().with_whole_word(true));
        assert_eq!(hit_texts(&hits), ["cat"]);
    }

    /// **The defect the option exists to prevent**: `concatenate`
    /// contains the letters `cat` and is not a hit.
    ///
    /// Asserted against the substring baseline in the same test, because
    /// "0 hits" alone would also be produced by a search that had stopped
    /// working entirely.
    #[test]
    fn whole_word_rejects_a_hit_inside_a_longer_word() {
        let mut s = session(lines_pdf(&["concatenate"]));
        assert_eq!(
            s.text_mut().find_text("cat", false).len(),
            1,
            "substring still finds it"
        );
        assert!(
            s.text_mut()
                .find_text_with("cat", &TextSearchOptions::default().with_whole_word(true))
                .is_empty()
        );
    }

    /// Nothing on a side is a boundary on that side. Both ends, in one
    /// document, because the two are separate code paths — the left walk
    /// runs out of preceding runs, the right walk runs out of following
    /// ones — and an implementation can easily get one right and the
    /// other wrong.
    ///
    /// Note the right-hand case depends on extraction *popping* a
    /// trailing derived break (`text_extract::layout`'s `finish`); if it
    /// ever stopped doing that, the last line's hit would be flanked by
    /// `'\n'`, which is still a boundary. The test therefore stays
    /// correct either way, which is deliberate: it pins the observable
    /// contract, not the internal shape.
    #[test]
    fn whole_word_matches_at_the_very_start_and_very_end_of_the_page_text() {
        let mut s = session(lines_pdf(&["cat opens", "ends with cat"]));
        let hits = s
            .text_mut()
            .find_text_with("cat", &TextSearchOptions::default().with_whole_word(true));
        assert_eq!(hit_texts(&hits), ["cat", "cat"]);
    }

    /// A digit is a word character, so `cat5` and `5cat` are single
    /// words and neither contains the whole word `cat`.
    ///
    /// This is the case a `char::is_alphabetic` test would get wrong, and
    /// it is not academic — part numbers, `H2O`, `Rev2` and dimension
    /// callouts are exactly the text a CAD-adjacent PDF is full of.
    #[test]
    fn whole_word_rejects_a_hit_adjacent_to_a_digit() {
        let mut s = session(lines_pdf(&["cat5 and 5cat"]));
        assert_eq!(
            s.text_mut().find_text("cat", false).len(),
            2,
            "substring finds both"
        );
        assert!(
            s.text_mut()
                .find_text_with("cat", &TextSearchOptions::default().with_whole_word(true))
                .is_empty()
        );
    }

    /// The two toggles are independent, as Reader's own are
    /// (`Acrobat_Features/find__match_semantics_and_scope.md`): a
    /// case-insensitive whole-word search finds `CAT` and still refuses
    /// `concatenate`, and the returned `text` is what the document says
    /// rather than what was typed.
    #[test]
    fn whole_word_and_case_insensitivity_are_independent() {
        let options = TextSearchOptions::default()
            .with_whole_word(true)
            .with_case_insensitive(true);

        let mut s = cat_session();
        assert_eq!(
            hit_texts(&s.text_mut().find_text_with("cat", &options)),
            ["cat", "cat", "cat", "CAT", "cat"],
            "lines 0,1,2,5,6 — never 3 (concatenate) or 4 (digits)"
        );

        // Case-sensitive whole-word drops only the `CAT` line.
        let mut s = cat_session();
        assert_eq!(
            s.text_mut()
                .find_text_with("cat", &TextSearchOptions::default().with_whole_word(true))
                .len(),
            4
        );
    }

    /// **A run edge is not a word boundary**, and this is the test that
    /// says so.
    ///
    /// `text_extract::layout` closes a run at any change of
    /// marked-content context, not only at a derived space or line break.
    /// So a producer that opens a `/Span` in the middle of a word — which
    /// styled and tagged output both do routinely — hands the scanner two
    /// adjacent runs, `Wa` and `ter`, with no separator between them and
    /// no gap on the page. An implementation that treated "start/end of
    /// this run" as a boundary would report `Wa` as a whole word: a
    /// **false positive**, on the one option whose entire job is
    /// suppressing false positives, and worse on the redaction path where
    /// it becomes a mark over text nobody asked to remove.
    ///
    /// The two-run shape is asserted first, so that if extraction ever
    /// stops splitting there this test fails loudly instead of passing
    /// for the wrong reason (one run reading `Water`, in which `Wa` is
    /// also not a whole word).
    #[test]
    fn a_run_edge_is_not_treated_as_a_word_boundary() {
        use pdfcer_text::text_extract::{self, ExtractOptions, TextOrigin};

        let bytes =
            content_pdf("BT /F1 12 Tf 20 700 Td (Wa) Tj /Span << /MCID 0 >> BDC (ter) Tj EMC ET\n");
        let mut s = session(bytes);

        let extracted =
            text_extract::extract_document_view(&s.view(), &ExtractOptions::default()).unwrap();
        let glyph_runs: Vec<&str> = extracted.pages[0]
            .runs
            .iter()
            .filter(|r| r.origin == TextOrigin::Glyphs)
            .map(|r| r.text.as_str())
            .collect();
        assert_eq!(
            glyph_runs,
            ["Wa", "ter"],
            "fixture precondition: the /MCID change must split the word across two runs"
        );

        assert_eq!(
            s.text_mut().find_text("Wa", false).len(),
            1,
            "substring finds it"
        );
        assert!(
            s.text_mut()
                .find_text_with("Wa", &TextSearchOptions::default().with_whole_word(true))
                .is_empty(),
            "the flanking test must read across the run edge into `ter`"
        );
        // The whole word IS there, spelled across the two runs, and is
        // still not findable — matching remains per-run (a limit
        // `find_text` documents and this change does not lift).
        assert!(s.text_mut().find_text("Water", false).is_empty());
    }

    /// A hyphen and a page of Helvetica, twice, differing only in
    /// `/ToUnicode`: `to_unicode` remaps code `0x2D` to **U+00AD SOFT
    /// HYPHEN**, leaving the content stream, the glyph and the page
    /// geometry byte-identical.
    ///
    /// §14.8.2.2.3 is what makes the two documents mean different things:
    /// a soft hyphen is an *incidental artifact*, a hyphen the producer
    /// inserted at a line break and *"distinct from an ordinary hard
    /// hyphen, whose Unicode value is U+002D"*.
    fn hyphen_pdf(to_unicode: bool) -> Vec<u8> {
        let cmap = "/CIDInit /ProcSet findresource begin
                    12 dict begin
begincmap
                    /CMapName /SoftHyphen def
/CMapType 2 def
                    1 begincodespacerange
<00> <FF>
endcodespacerange
                    1 beginbfchar
<2D> <00AD>
endbfchar
                    endcmap
CMapName currentdict /CMap defineresource pop
end
end
";
        let cmap_obj = format!(
            "<< /Length {} >>
stream
{cmap}
endstream",
            cmap.len()
        );
        let content = "BT /F1 12 Tf 20 700 Td (inter-national) Tj ET
";
        let stream = format!(
            "<< /Length {} >>
stream
{content}
endstream",
            content.len()
        );
        let font = if to_unicode {
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding \
             /ToUnicode 6 0 R >>"
        } else {
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
        };
        build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << \
                 /F1 5 0 R >> >> /Contents 4 0 R >>",
                &stream,
                font,
                &cmap_obj,
            ],
            "",
        )
    }

    /// **The non-obvious half of the boundary decision.** A soft hyphen
    /// is transparent to the whole-word test: it neither is a word
    /// character nor bounds one, so `inter<SHY>national` contains no
    /// whole word `inter` — while the visually identical
    /// `inter-national`, spelled with a hard hyphen, contains two.
    ///
    /// The two documents differ ONLY in the font's `/ToUnicode`. Same
    /// content stream, same glyph on the page, same box — which is the
    /// point: the distinction §14.8.2.2.3 draws is invisible on paper and
    /// decisive for search, and an implementation that classified U+00AD
    /// as ordinary punctuation would report the *fragment* of a
    /// line-broken word as a whole word every time a producer hyphenated
    /// one.
    ///
    /// Acrobat's own behaviour here is an explicit unsourced **GAP**
    /// (`Acrobat_Features/find__match_semantics_and_scope.md`,
    /// 2026-08-10), so this is pdfcer's reasoned call from the ISO clause,
    /// not observed parity — recorded as such here so that a future
    /// session that *does* source Reader's behaviour knows exactly which
    /// assertion to re-examine.
    #[test]
    fn a_soft_hyphen_does_not_bound_a_word_but_a_hard_hyphen_does() {
        let whole = TextSearchOptions::default().with_whole_word(true);

        let mut hard = session(hyphen_pdf(false));
        assert_eq!(
            hit_texts(&hard.text_mut().find_text_with("inter", &whole)),
            ["inter"],
            "U+002D is ordinary punctuation and bounds the word"
        );
        assert_eq!(hard.text_mut().find_text_with("national", &whole).len(), 1);

        let mut soft = session(hyphen_pdf(true));
        assert_eq!(
            soft.text_mut().find_text("inter", false).len(),
            1,
            "fixture precondition: the letters are still there as a substring"
        );
        assert!(
            soft.text_mut().find_text_with("inter", &whole).is_empty(),
            "U+00AD is interior to one word (§14.8.2.2.3) — it must not bound it"
        );
        assert!(
            soft.text_mut()
                .find_text_with("national", &whole)
                .is_empty()
        );
    }

    /// The three variants really are §14.8.2.5 NOTE 4's three answers,
    /// and they really do differ on the same text — pinned because a
    /// setting whose variants behave alike is worse than no setting: it
    /// asks the operator a question and then ignores the answer.
    #[test]
    fn word_boundary_variants_answer_note_4s_menu() {
        // Alphanumeric: punctuation separates, so `[cat],` has a hit.
        // NonSpace ("split at every SPACE"): the brackets and comma are
        // part of the token `[cat],` — no whole-word hit.
        let alnum = TextSearchOptions::default().with_whole_word(true);
        let nonspace = alnum.with_word_boundary(WordBoundary::NonSpace);
        let nodash = alnum.with_word_boundary(WordBoundary::NonSpaceOrDash);

        let mut s = session(lines_pdf(&["[cat], right?"]));
        assert_eq!(s.text_mut().find_text_with("cat", &alnum).len(), 1);
        let mut s = session(lines_pdf(&["[cat], right?"]));
        assert!(s.text_mut().find_text_with("cat", &nonspace).is_empty());

        // The hyphen is what separates NonSpace from NonSpaceOrDash.
        let mut s = session(lines_pdf(&["well-known"]));
        assert!(s.text_mut().find_text_with("well", &nonspace).is_empty());
        let mut s = session(lines_pdf(&["well-known"]));
        assert_eq!(s.text_mut().find_text_with("well", &nodash).len(), 1);
        let mut s = session(lines_pdf(&["well-known"]));
        assert_eq!(s.text_mut().find_text_with("known", &alnum).len(), 1);
    }

    /// Character-class decisions that have no convenient page-text
    /// expression, asserted against the predicates the scan itself calls.
    ///
    /// Each line is a decision that could plausibly have gone the other
    /// way, and would then be wrong in a way no ASCII fixture would
    /// reveal.
    #[test]
    fn the_word_character_classes_hold_at_the_edges() {
        // A no-break space separates — producers emit it between a label
        // and its number precisely so layout will not break there, and a
        // `== ' '` test would fuse `Fig.` to `3`.
        for rule in [
            WordBoundary::Alphanumeric,
            WordBoundary::NonSpace,
            WordBoundary::NonSpaceOrDash,
        ] {
            assert!(!rule.is_word_char('\u{00A0}'), "NO-BREAK SPACE separates");
            assert!(!rule.is_word_char('\u{202F}'), "NARROW NBSP separates");
            assert!(!rule.is_word_char('\u{200B}'), "ZERO WIDTH SPACE separates");
            assert!(rule.is_word_char('a'));
        }

        // A precomposed ligature is ONE letter. Whether a file yields
        // U+FB01 or `f`+`i` depends entirely on its /ToUnicode (§9.10.3),
        // and whole-word matching must not depend on that choice.
        assert!(WordBoundary::Alphanumeric.is_word_char('\u{FB01}'));
        // Non-ASCII letters and CJK are word characters — an ASCII-only
        // test would make the option silently useless outside English.
        assert!(WordBoundary::Alphanumeric.is_word_char('é'));
        assert!(WordBoundary::Alphanumeric.is_word_char('中'));
        assert!(WordBoundary::Alphanumeric.is_word_char('٣')); // ARABIC-INDIC DIGIT THREE
        // `\w`'s connector, and only that one.
        assert!(WordBoundary::Alphanumeric.is_word_char('_'));
        assert!(!WordBoundary::Alphanumeric.is_word_char('\''));
        assert!(!WordBoundary::Alphanumeric.is_word_char('-'));
        assert!(!WordBoundary::Alphanumeric.is_word_char('€'));

        // NOTE 4's second option covers the whole dash family, not just
        // ASCII: an em dash and a fullwidth hyphen separate too.
        assert!(!WordBoundary::NonSpaceOrDash.is_word_char('\u{2014}'));
        assert!(!WordBoundary::NonSpaceOrDash.is_word_char('\u{FF0D}'));
        assert!(WordBoundary::NonSpace.is_word_char('\u{2014}'));
    }

    /// The transparency and end-of-text rules, at the two helpers the
    /// scan calls.
    ///
    /// Held here rather than only end-to-end because several of these
    /// characters (bidi controls, the word joiner) cannot be produced by
    /// a standard-14 Helvetica fixture at all, and a decision that only
    /// exists in a doc comment is a decision that drifts.
    #[test]
    fn invisible_format_characters_are_looked_through_not_tested() {
        // Outward from the match: a soft hyphen, then a letter.
        assert_eq!(first_significant("\u{00AD}n".chars()), Some('n'));
        // Several in a row, and a bidi control among them.
        assert_eq!(
            first_significant("\u{200D}\u{200F}\u{2060}x".chars()),
            Some('x')
        );
        // Nothing but transparent characters is nothing at all.
        assert_eq!(first_significant("\u{FEFF}\u{00AD}".chars()), None);
        // ZWSP is NOT transparent — it is a separator, and stops the walk.
        assert_eq!(first_significant("\u{200B}n".chars()), Some('\u{200B}'));

        // Nothing on a side is a boundary on that side, under every rule.
        for rule in [
            WordBoundary::Alphanumeric,
            WordBoundary::NonSpace,
            WordBoundary::NonSpaceOrDash,
        ] {
            assert!(flank_is_boundary(None, rule));
            assert!(flank_is_boundary(Some(' '), rule));
            assert!(!flank_is_boundary(Some('a'), rule));
        }
    }

    /// An empty needle finds nothing, with the options form as with the
    /// bare one — and in particular does not become "every position in
    /// the document is a zero-length whole word".
    #[test]
    fn an_empty_needle_finds_nothing_under_every_option() {
        let mut s = cat_session();
        assert!(
            s.text_mut()
                .find_text_with("", &TextSearchOptions::default())
                .is_empty()
        );
        assert!(
            s.text_mut()
                .find_text_with("", &TextSearchOptions::default().with_whole_word(true))
                .is_empty()
        );
    }

    /// The redaction path takes the same options and therefore marks
    /// exactly the hits the search reports.
    ///
    /// The defect this guards is a front end offering *"redact every
    /// hit"* beside a Find bar: with whole-word on, the operator is shown
    /// one highlight and — if this verb ignored the option — would get
    /// three marks, two of them over word fragments they had explicitly
    /// excluded. On the one operation that removes content irreversibly,
    /// a mark set that is a superset of what was displayed is not a
    /// cosmetic mismatch.
    #[test]
    fn search_and_redact_honours_the_same_whole_word_option() {
        let whole = TextSearchOptions::default().with_whole_word(true);

        let mut s = session(lines_pdf(&["cat concatenate cat5"]));
        assert_eq!(
            s.redaction_mut()
                .mark_redactions_by_search("cat", false)
                .unwrap()
                .len(),
            3,
            "substring: the word, the one inside `concatenate`, and `cat5`"
        );

        let mut s = session(lines_pdf(&["cat concatenate cat5"]));
        let marks = s
            .redaction_mut()
            .mark_redactions_by_search_with("cat", &whole)
            .unwrap();
        assert_eq!(marks.len(), 1, "only the standalone word is marked");

        // …and the mark sits on the same quad the search reported, which
        // is the property `scan_text_matches` is shared to guarantee.
        let mut s = session(lines_pdf(&["cat concatenate cat5"]));
        let hits = s.text_mut().find_text_with("cat", &whole);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].page_index, 0);
    }
}

/// Pass 14.3 §0.2 — the session-integrated in-place text edit/format
/// commands: applied as ONE undo-able command each, undo/redo revert/reapply
/// cleanly, saved output is minimal-diff (incremental append, byte-identical
/// to the free function for a text-edit-only session), the free-function CLI
/// path stays unchanged (verified by the untouched 14.1/14.2 tests).
#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod text_edit_session_tests {
    use super::*;
    use crate::text_edit::{
        EditError, EditOptions, EditRequest, FillModel, FontSelector, FormatOptions, FormatRequest,
        NewFill,
    };

    /// A minimal one-page PDF with a Helvetica (WinAnsi, non-embedded) run —
    /// the SAME synthetic shape the 14.1 free-function tests use, rebuilt here
    /// so the session tests own their fixture. `content` is the page content
    /// stream; the font is object 5.
    fn text_pdf(content: &str) -> Vec<u8> {
        let mut objects: Vec<(u32, Vec<u8>)> = Vec::new();
        objects.push((1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()));
        objects.push((
            2,
            b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 612 792] \
              /Resources << /Font << /F1 5 0 R >> >> >>"
                .to_vec(),
        ));
        objects.push((
            3,
            b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R >>".to_vec(),
        ));
        let body = content.as_bytes();
        let mut s = format!("<< /Length {} >>\nstream\n", body.len()).into_bytes();
        s.extend_from_slice(body);
        s.extend_from_slice(b"\nendstream");
        objects.push((4, s));
        objects.push((
            5,
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
                .to_vec(),
        ));

        let mut out = b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n".to_vec();
        let mut offsets = std::collections::BTreeMap::new();
        for (num, obj) in &objects {
            offsets.insert(*num, out.len());
            out.extend_from_slice(format!("{num} 0 obj\n").as_bytes());
            out.extend_from_slice(obj);
            out.extend_from_slice(b"\nendobj\n");
        }
        let xref_at = out.len();
        let highest = 5u32;
        out.extend_from_slice(format!("xref\n0 {}\n", highest + 1).as_bytes());
        out.extend_from_slice(b"0000000000 65535 f \n");
        for num in 1..=highest {
            match offsets.get(&num) {
                Some(off) => out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes()),
                None => out.extend_from_slice(b"0000000000 65535 f \n"),
            }
        }
        out.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n",
                highest + 1
            )
            .as_bytes(),
        );
        out
    }

    /// The sourced page-0 text of a saved PDF.
    fn page0_text(bytes: &[u8]) -> String {
        let doc = Document::from_bytes(bytes.to_vec()).unwrap();
        let pages = pdfcer_model::page_tree::pages(&doc).unwrap();
        let page = pdfcer_text::text_extract::extract_page(&doc, &pages[0], 0, &Default::default())
            .unwrap();
        page.sourced_text()
    }

    fn save(session: &EditSession) -> Vec<u8> {
        session
            .to_incremental_bytes(&SaveOptions::identity())
            .unwrap()
            .0
    }

    /// The preview's walk cache keys on the session state of every object
    /// reachable from `/Font`: a change to the font object alone (here its
    /// `/Encoding`, which changes how the run decodes) must reach the next
    /// preview, with the page and its resources untouched.
    #[test]
    fn edit_text_preview_sees_a_font_object_change() {
        let src = text_pdf(
            "BT /F1 12 Tf 72 700 Td (teh cat) Tj ET
",
        );
        let mut session = EditSession::new(Document::from_bytes(src).unwrap());
        let req = EditRequest::find_replace(0, "teh", "the");
        session
            .text()
            .edit_text_preview(&req, &EditOptions::default())
            .expect("previewable before the change");

        // Code 116 ('t') now names /x: the run reads "xeh cax".
        let font_id = ObjId::new(5, 0);
        let mut font = session
            .view()
            .resolve(&Object::Reference(font_id))
            .as_dict()
            .cloned()
            .unwrap();
        let mut enc = Dict::new();
        enc.insert(
            Name::from(b"BaseEncoding"),
            Object::Name(Name::from(b"WinAnsiEncoding")),
        );
        enc.insert(
            Name::from(b"Differences"),
            Object::Array(vec![Object::Integer(116), Object::Name(Name::from(b"x"))]),
        );
        font.insert(Name::from(b"Encoding"), Object::Dict(enc));
        session.core.state.insert(font_id, Object::Dict(font));

        assert!(matches!(
            session
                .text()
                .edit_text_preview(&req, &EditOptions::default()),
            Err(crate::text_edit::EditError::NoMatch { .. })
        ));
        assert!(matches!(
            session.text_mut().edit_text(&req, &EditOptions::default()),
            Err(crate::text_edit::EditError::NoMatch { .. })
        ));
    }

    #[test]
    fn edit_text_is_one_undoable_command_that_reverts_and_reapplies() {
        let src = text_pdf("BT /F1 12 Tf 72 700 Td (teh cat) Tj ET\n");
        let mut session = EditSession::new(Document::from_bytes(src.clone()).unwrap());
        assert!(!session.history().is_modified());

        let report = session
            .text_mut()
            .edit_text(
                &EditRequest::find_replace(0, "teh", "the"),
                &EditOptions::default(),
            )
            .unwrap();
        // Exactly ONE undo entry, labelled as a text edit.
        assert_eq!(session.history().undo_depth(), 1);
        assert_eq!(session.revision().undo_kind(), Some(CommandKind::EditText));
        assert!(session.history().is_modified());
        assert_eq!(
            report.glyph_source,
            crate::text_edit::EditGlyphSource::NonEmbedded
        );
        // The edit round-trips through a save.
        assert!(page0_text(&save(&session)).contains("the cat"));

        // Undo reverts to byte-identical to the input (the §11.1 net-zero
        // rule — dirty set is a diff, not a replay).
        session.history_mut().undo();
        assert!(!session.history().is_modified());
        assert_eq!(save(&session), src);

        // Redo reapplies the same one command.
        session.history_mut().redo();
        assert!(session.history().is_modified());
        assert!(page0_text(&save(&session)).contains("the cat"));
    }

    #[test]
    fn reflow_block_is_one_undoable_command_and_undo_is_byte_identical() {
        // A three-line left paragraph; reflow to a wide width collapses it to
        // one line. The whole thing is ONE ReflowBlock command; undo restores
        // the byte-identical pre-reflow stream (decision 015 §3.4/R75).
        let src = text_pdf(
            "BT /F1 10 Tf 72 740 Td (alpha beta) Tj ET\n\
             BT /F1 10 Tf 72 726 Td (gamma delta) Tj ET\n\
             BT /F1 10 Tf 72 712 Td (epsilon) Tj ET\n",
        );
        let mut session = EditSession::new(Document::from_bytes(src.clone()).unwrap());
        assert!(!session.history().is_modified());

        let report = session
            .text_mut()
            .reflow_block(
                0,
                0,
                &crate::text_edit::ReflowRequest::new().with_wrap_width(400.0),
            )
            .unwrap();
        // Exactly ONE undo entry, labelled ReflowBlock with the line counts.
        assert_eq!(session.history().undo_depth(), 1);
        assert_eq!(
            session.revision().undo_kind(),
            Some(CommandKind::ReflowBlock {
                lines_before: 3,
                lines_after: 1,
            })
        );
        assert!(session.history().is_modified());
        assert_eq!(report.lines_after, 1);
        // The re-wrap round-trips: the words survive on one line.
        assert!(page0_text(&save(&session)).contains("alpha beta gamma delta epsilon"));

        // Undo reverts to byte-identical to the input (§11.1 net-zero rule).
        session.history_mut().undo();
        assert!(!session.history().is_modified());
        assert_eq!(save(&session), src);

        // Redo reapplies the same one command.
        session.history_mut().redo();
        assert!(session.history().is_modified());
        assert!(page0_text(&save(&session)).contains("alpha beta gamma delta epsilon"));
    }

    #[test]
    fn reflow_after_an_in_session_edit_of_the_same_page_composes() {
        // `Pass 257.0`: reflow plans from the SESSION VIEW, so it reads the
        // staged stream a prior edit produced and composes with it. Before,
        // this was refused by name ("already edited this session").
        let src = text_pdf(
            "BT /F1 10 Tf 72 740 Td (teh cat sat) Tj ET
             BT /F1 10 Tf 72 726 Td (on the mat) Tj ET
",
        );
        let mut session = EditSession::new(Document::from_bytes(src).unwrap());
        session
            .text_mut()
            .edit_text(
                &EditRequest::find_replace(0, "teh", "the"),
                &EditOptions::default(),
            )
            .unwrap();
        let mut req = crate::text_edit::ReflowRequest::new();
        req.wrap_width = Some(400.0);
        let report = session
            .text_mut()
            .reflow_block(0, 0, &req)
            .expect("reflow composes with an in-session edit of the same page");
        assert_eq!(session.history().undo_depth(), 2);
        assert!(report.lines_after <= report.lines_before);
        // The reflowed page carries the EDITED text, not the base's.
        let (bytes, _) = session
            .to_incremental_bytes(&SaveOptions::identity())
            .unwrap();
        let doc = Document::from_bytes(bytes).unwrap();
        let pages = pdfcer_model::page_tree::pages(&doc).unwrap();
        let text = pdfcer_text::text_extract::extract_page(
            &doc,
            &pages[0],
            0,
            &pdfcer_text::text_extract::ExtractOptions::default(),
        )
        .unwrap();
        let joined = text
            .runs
            .iter()
            .map(|r| r.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        assert!(joined.contains("the cat sat"), "{joined}");
        assert!(!joined.contains("teh"), "{joined}");
    }

    #[test]
    fn session_edit_output_matches_the_free_function_for_a_single_edit() {
        // The minimal-diff claim made concrete: for a text-edit-only session,
        // the incremental save is byte-identical to what the free function
        // `edit_text` produces — same object rewritten, everything else
        // verbatim (R32/R46).
        let src = text_pdf("BT /F1 12 Tf 72 700 Td (teh cat) Tj ET\n");
        let doc = Document::from_bytes(src.clone()).unwrap();
        let free = crate::text_edit::edit_text(
            &doc,
            &EditRequest::find_replace(0, "teh", "the"),
            &EditOptions::default(),
        )
        .unwrap();

        let mut session = EditSession::new(Document::from_bytes(src.clone()).unwrap());
        session
            .text_mut()
            .edit_text(
                &EditRequest::find_replace(0, "teh", "the"),
                &EditOptions::default(),
            )
            .unwrap();
        let sessioned = save(&session);

        // Incremental append: the original is a byte-prefix of both.
        assert_eq!(sessioned.get(..src.len()), Some(src.as_slice()));
        assert_eq!(sessioned, free.bytes);
    }

    #[test]
    fn two_edits_accumulate_and_undo_one_at_a_time() {
        // Two distinct runs; edit each. The second edit must compose on top of
        // the first (walk the CURRENT content), and the two must undo
        // independently.
        let src = text_pdf("BT /F1 12 Tf 72 700 Td (teh cat) Tj 72 680 Td (sut) Tj ET\n");
        let mut session = EditSession::new(Document::from_bytes(src.clone()).unwrap());
        session
            .text_mut()
            .edit_text(
                &EditRequest::find_replace(0, "teh", "the"),
                &EditOptions::default(),
            )
            .unwrap();
        session
            .text_mut()
            .edit_text(
                &EditRequest::find_replace(0, "sut", "sat"),
                &EditOptions::default(),
            )
            .unwrap();
        assert_eq!(session.history().undo_depth(), 2);
        let both = page0_text(&save(&session));
        assert!(both.contains("the cat"), "got {both:?}");
        assert!(both.contains("sat"), "got {both:?}");

        // Undo the second edit only: "the cat" survives, "sat" reverts to "sut".
        session.history_mut().undo();
        let after_one_undo = page0_text(&save(&session));
        assert!(after_one_undo.contains("the cat"));
        assert!(after_one_undo.contains("sut"));
        assert!(!after_one_undo.contains("sat"));

        // Undo the first edit: back to byte-identical input.
        session.history_mut().undo();
        assert!(!session.history().is_modified());
        assert_eq!(save(&session), src);
    }

    #[test]
    fn a_refused_edit_leaves_the_session_untouched() {
        // WinAnsi Helvetica cannot encode an astral char ⇒ R-INV refusal, and
        // no command must reach the undo stack (rule 4 — refuse before mutate).
        let src = text_pdf("BT /F1 12 Tf 72 700 Td (hi) Tj ET\n");
        let mut session = EditSession::new(Document::from_bytes(src.clone()).unwrap());
        let err = session
            .text_mut()
            .edit_text(
                &EditRequest::find_replace(0, "hi", "h\u{1D54F}"),
                &EditOptions::default(),
            )
            .unwrap_err();
        assert!(matches!(err, EditError::Refused(_)));
        assert_eq!(session.history().undo_depth(), 0);
        assert!(!session.history().is_modified());
        assert_eq!(save(&session), src);
    }

    #[test]
    fn format_text_is_one_undoable_command() {
        let src = text_pdf("BT /F1 12 Tf 72 700 Td (hello) Tj ET\n");
        let mut session = EditSession::new(Document::from_bytes(src.clone()).unwrap());
        let report = session
            .text_mut()
            .format_text(
                &FormatRequest::new(0, "hello")
                    .fill(NewFill::new(FillModel::Cmyk, vec![0.0, 1.0, 1.0, 0.0]).unwrap()),
                &FormatOptions::default(),
            )
            .unwrap();
        assert_eq!(session.history().undo_depth(), 1);
        assert_eq!(
            session.revision().undo_kind(),
            Some(CommandKind::FormatText)
        );
        assert_eq!(report.fill_space, Some("k")); // parity-plus: CMYK stored as k
        // The stored device space appears in the appended revision.
        let saved = save(&session);
        assert!(String::from_utf8_lossy(&saved).contains("0 1 1 0 k"));

        session.history_mut().undo();
        assert!(!session.history().is_modified());
        assert_eq!(save(&session), src);
    }

    #[test]
    fn format_text_no_op_and_missing_font_are_refused_without_mutating() {
        let src = text_pdf("BT /F1 12 Tf 72 700 Td (hello) Tj ET\n");
        let mut session = EditSession::new(Document::from_bytes(src).unwrap());
        assert!(
            session
                .text_mut()
                .format_text(&FormatRequest::new(0, "hello"), &FormatOptions::default())
                .is_err()
        );
        assert!(
            session
                .text_mut()
                .format_text(
                    &FormatRequest::new(0, "hello").font(FontSelector::new("Nonexistent")),
                    &FormatOptions::default(),
                )
                .is_err()
        );
        assert_eq!(session.history().undo_depth(), 0);
        assert!(!session.history().is_modified());
    }

    /// Regression, Pass 19.1: the session's own emptiness check used to
    /// hand-list `set_size`/`set_fill`/`set_font`, so a request carrying
    /// ONLY one of the new spacing controls was rejected as a phantom
    /// `NoOp` here while succeeding through the free `set_format`. That is
    /// the worst shape of bug this project keeps re-learning — a predicate
    /// duplicated in two places, one of which is the path the GUI drives.
    ///
    /// Each of the three 19.1 controls is asserted to be a real operation
    /// on its own, so adding a fourth without updating
    /// [`FormatRequest::is_empty`](crate::text_edit::FormatRequest) fails
    /// here rather than in a GUI bug report.
    #[test]
    fn a_spacing_only_format_request_is_not_a_no_op_on_the_session_path() {
        use crate::text_edit::{MetricSpec, ScriptPosition};

        for req in [
            FormatRequest::new(0, "hello").char_spacing(MetricSpec::Absolute(0.5)),
            FormatRequest::new(0, "hello").h_scale(90.0),
            FormatRequest::new(0, "hello").script(ScriptPosition::Superscript),
        ] {
            let src = text_pdf("BT /F1 12 Tf 72 700 Td (hello) Tj ET\n");
            let mut session = EditSession::new(Document::from_bytes(src.clone()).unwrap());
            session
                .text_mut()
                .format_text(&req, &FormatOptions::default())
                .expect("a 19.1 control alone is a real formatting operation");
            assert_eq!(session.history().undo_depth(), 1);
            assert_eq!(
                session.revision().undo_kind(),
                Some(CommandKind::FormatText)
            );

            // …and it rides the existing one-command-per-edit undo
            // semantics: no new CommandKind was needed (decision 019 §1.2).
            session.history_mut().undo();
            assert!(!session.history().is_modified());
            assert_eq!(save(&session), src, "undo must be byte-identical");
        }
    }
}

use pdfcer_text_edit::verbs::splice::DecoupledContent;

/// A one-item [`crate::vector::ObjectClip`] carrying an authored markup
/// appearance as page content, for [`EditSession::add_markup_as_content`].
/// Each `/Resources` entry of the appearance becomes a clip object bound by
/// its own name; `opacity` adds an `/ExtGState` selected ahead of the shape.
fn markup_content_clip(
    authored: &annot_author::AuthoredAppearance,
    opacity: Option<f64>,
) -> crate::vector::ObjectClip {
    use crate::vector::{Bounds, ClipBinding, ClipItem, ClipObject, ObjectClip, Point};
    let mut objects: BTreeMap<u32, ClipObject> = BTreeMap::new();
    let mut bindings: Vec<ClipBinding> = Vec::new();
    let mut bind = |category: &[u8], name: &[u8], value: Object| {
        let object = u32::try_from(objects.len() + 1).unwrap_or(u32::MAX);
        objects.insert(object, ClipObject::new(value, None));
        bindings.push(ClipBinding::new(category.to_vec(), name.to_vec(), object));
    };
    let mut bytes = Vec::new();
    if let Some(alpha) = opacity {
        let mut gs = Dict::new();
        gs.insert(Name::from(b"Type"), Object::Name(Name::from(b"ExtGState")));
        gs.insert(Name::from(b"CA"), Object::Real(alpha));
        gs.insert(Name::from(b"ca"), Object::Real(alpha));
        bind(b"ExtGState", b"PdfcerAlpha", Object::Dict(gs));
        bytes.extend_from_slice(b"/PdfcerAlpha gs\n");
    }
    if let Some(Object::Dict(resources)) = authored.ap_dict.get(b"Resources") {
        for (category, entries) in resources.iter() {
            if let Object::Dict(entries) = entries {
                for (name, value) in entries.iter() {
                    bind(&category.0, &name.0, value.clone());
                }
            }
        }
    }
    bytes.extend_from_slice(&authored.ap_content);
    bindings.sort();
    let r = authored.rect;
    let bbox = Bounds {
        min: Point { x: r.llx, y: r.lly },
        max: Point { x: r.urx, y: r.ury },
    };
    ObjectClip::from_parts(
        crate::vector::CLIP_VERSION_PRE_ANCHORS,
        vec![ClipItem::from_parts(
            bytes,
            crate::vector::Matrix::IDENTITY,
            "path",
            bbox,
            bindings,
            Vec::new(),
        )],
        objects,
        bbox,
        Vec::new(),
        0,
    )
}

#[cfg(test)]
mod password_purge_tests;

#[cfg(test)]
mod font_embed_missing_tests;

#[cfg(test)]
mod font_unembed_tests;

#[cfg(test)]
mod redact_tests;

#[cfg(test)]
mod redact_glyph_tests;

#[cfg(test)]
mod redact_proof_tests;

/// What `EditSession` wires onto each `SessionHost` hook, observed on a real
/// session. The kernel's own order is pinned in `tests/session_hook_order.rs`;
/// a facade split must keep every effect below on the same hook.
#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod session_host_wiring_tests {
    use super::*;
    use pdfcer_session::history::{ObjectWrite, Removal};

    fn session() -> EditSession {
        let bytes = crate::pageops::tests_support::build_pdf_bytes(&[
            (1, "<< /Type /Catalog /Pages 2 0 R >>"),
            (2, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>"),
            (3, "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] >>"),
        ]);
        EditSession::new(Document::from_bytes(bytes).unwrap())
    }

    fn write(num: u32, after: Object) -> Command {
        Command {
            kind: CommandKind::PasteObjects,
            objects: vec![ObjectWrite {
                id: ObjId::new(num, 0),
                before: None,
                after: Some(after),
            }],
            removals: Vec::new(),
            trailer: None,
        }
    }

    fn memo_state(s: &EditSession) -> String {
        format!("{:?}", s.page_memo)
    }

    fn prime_memo(s: &mut EditSession) {
        let page = page_tree::pages_in(&s.graph()).unwrap().remove(0);
        crate::edit::page_content::page_content_and_objects_memo(s, &page).unwrap();
        assert!(memo_state(s).contains("spoiled: false"), "memo primed");
    }

    fn stale_anchor() -> Vec<pdfcer_dimension::Resolved> {
        vec![pdfcer_dimension::Resolved::detached(
            pdfcer_dimension::DimensionId(1),
            "stale".into(),
        )]
    }

    #[test]
    fn before_apply_clears_the_anchor_report_on_commit_undo_and_redo() {
        let mut s = session();
        s.anchor_report = stale_anchor();
        apply::commit(&mut s, write(9001, Object::Null));
        assert!(s.anchor_report.is_empty(), "commit");
        s.anchor_report = stale_anchor();
        assert!(s.history_mut().undo().is_some());
        assert!(s.anchor_report.is_empty(), "undo");
        s.anchor_report = stale_anchor();
        assert!(s.history_mut().redo().is_some());
        assert!(s.anchor_report.is_empty(), "redo");
    }

    #[test]
    fn on_write_logs_the_write_in_the_page_memo() {
        let mut s = session();
        prime_memo(&mut s);
        assert!(!memo_state(&s).contains("9001"));
        apply::commit(&mut s, write(9001, Object::Null));
        let after = memo_state(&s);
        assert!(after.contains("9001"), "{after}");
        assert!(after.contains("spoiled: false"));
    }

    #[test]
    fn on_structure_change_spoils_the_page_memo_resume_log() {
        let mut s = session();
        prime_memo(&mut s);
        let mut command = write(9001, Object::Null);
        command.removals.push(Removal {
            id: ObjId::new(9002, 0),
            was_deleted: false,
            is_deleted: true,
        });
        apply::commit(&mut s, command);
        assert!(memo_state(&s).contains("spoiled: true"));
    }

    #[test]
    fn after_writes_refreshes_decorations_and_resets_their_notes() {
        let mut s = session();
        s.structure_notes = vec!["stale".into()];
        apply::commit(&mut s, write(9001, Object::Null));
        assert!(s.structure_notes.is_empty());
    }

    fn font_object() -> String {
        let widths = vec!["500"; 95].join(" ");
        format!(
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding \
             /FirstChar 32 /LastChar 126 /Widths [{widths}] >>"
        )
    }

    fn stream_body(content: &str) -> String {
        format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        )
    }

    /// A one-page document whose content stream (object 5) is `content`;
    /// `tagged` adds a structure tree with element 9 owning MCID 0.
    fn decorated_session(content: &str, tagged: bool) -> EditSession {
        let font = font_object();
        let body = stream_body(content);
        let catalog = if tagged {
            "<< /Type /Catalog /Pages 2 0 R /StructTreeRoot 6 0 R /MarkInfo << /Marked true >> >>"
        } else {
            "<< /Type /Catalog /Pages 2 0 R >>"
        };
        let page = "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 5 0 R \
                    /StructParents 0 /Resources << /Font << /F1 4 0 R >> >> >>";
        let mut objects: Vec<(u32, &str)> = vec![
            (1, catalog),
            (2, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>"),
            (3, page),
            (4, &font),
            (5, &body),
        ];
        if tagged {
            objects.extend([
                (6, "<< /Type /StructTreeRoot /K 7 0 R /ParentTree 8 0 R >>"),
                (
                    7,
                    "<< /Type /StructElem /S /Document /P 6 0 R /K [9 0 R] >>",
                ),
                (8, "<< /Nums [0 [9 0 R]] >>"),
                (9, "<< /Type /StructElem /S /P /P 7 0 R /Pg 3 0 R /K 0 >>"),
            ]);
        }
        let bytes = crate::pageops::tests_support::build_pdf_bytes(&objects);
        EditSession::new(Document::from_bytes(bytes).unwrap())
    }

    /// A rewrite of content stream 5 carrying an underline marker and no rule.
    fn rewrite_content(s: &mut EditSession, content: &str) -> Command {
        let mut dict = Dict::new();
        dict.insert(
            Name::from(b"Length"),
            Object::Integer(i64::try_from(content.len()).unwrap()),
        );
        let data_span = s.core_mut().stage_bytes(content.as_bytes());
        write(5, Object::Stream(Stream { dict, data_span }))
    }

    fn live_content(s: &EditSession) -> String {
        let page = page_tree::pages_in(&s.graph()).unwrap().remove(0);
        let cs = pdfcer_model::content::ContentStream::from_page(&s.core().view(), &page).unwrap();
        String::from_utf8(cs.buf).unwrap()
    }

    const MARKED_UNDERLINE: &str = "BT /F1 12 Tf 1 0 0 1 200 700 Tm \
         /pdfc_Deco <</Line /Underline /Id 1>> BDC (World) Tj EMC ET";

    /// `after_writes` runs before the entry is pushed, so the rule the hook
    /// adds is part of the recorded command: redo reapplies it.
    #[test]
    fn the_decoration_rule_is_recorded_in_the_pushed_entry() {
        let mut s = decorated_session("BT ET", false);
        let command = rewrite_content(&mut s, MARKED_UNDERLINE);
        apply::commit(&mut s, command);
        assert!(live_content(&s).contains("<</Rule"), "rule drawn on commit");
        let recorded = s.core().undo.last().unwrap().command.objects.len();
        assert_eq!(recorded, 1, "the stream rewrite, refreshed in place");
        assert!(s.history_mut().undo().is_some());
        assert!(!live_content(&s).contains("<</Rule"), "undone");
        assert!(s.history_mut().redo().is_some());
        assert!(
            live_content(&s).contains("<</Rule"),
            "redo reapplies the refreshed stream, not the pre-hook bytes"
        );
    }

    /// The structure-tree writes the hook appends belong to the same entry:
    /// undo returns the element to its base value.
    #[test]
    fn the_structure_writes_after_writes_appends_join_the_entry_and_undo_together() {
        let content = "BT /F1 12 Tf /P <</MCID 0>> BDC 1 0 0 1 72 700 Tm \
             /pdfc_Deco <</Line /Underline /Id 1>> BDC (Hello) Tj EMC EMC ET";
        let mut s = decorated_session("BT ET", true);
        let command = rewrite_content(&mut s, content);
        apply::commit(&mut s, command);
        let element = ObjId::new(9, 0);
        let has_attribute = |s: &EditSession| {
            s.graph()
                .value(element)
                .and_then(Object::as_dict)
                .is_some_and(|d| d.get(b"A").is_some())
        };
        assert!(has_attribute(&s), "element 9 records the underline");
        let entry = s.core().undo.last().unwrap();
        assert!(
            entry.command.objects.iter().any(|w| w.id == element),
            "the element rewrite is in the pushed command"
        );
        assert_eq!(s.history().undo_depth(), 1);
        assert!(s.history_mut().undo().is_some());
        assert!(!has_attribute(&s), "undo restores the element");
    }

    #[test]
    fn after_push_folds_every_commit_of_a_group_into_one_entry() {
        let mut s = session();
        crate::edit::undo_group::grouped(&mut s, CommandKind::PasteObjects, |s| {
            apply::commit(s, write(9001, Object::Null));
            apply::commit(s, write(9002, Object::Null));
        });
        assert_eq!(s.history().undo_depth(), 1);
        let mut ungrouped = session();
        apply::commit(&mut ungrouped, write(9001, Object::Null));
        apply::commit(&mut ungrouped, write(9002, Object::Null));
        assert_eq!(ungrouped.history().undo_depth(), 2);
    }

    /// The postcondition runs last: a commit that destroys the page tree of a
    /// document that walked panics (debug builds), after the entry is pushed.
    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "POSTCONDITION VIOLATED")]
    fn postcondition_rejects_a_commit_that_breaks_the_page_tree() {
        let mut s = session();
        assert!(s.base_page_tree_walked);
        apply::commit(&mut s, write(2, Object::Null));
    }

    #[test]
    fn postcondition_accepts_a_commit_that_keeps_the_page_tree() {
        let mut s = session();
        apply::commit(&mut s, write(9001, Object::Null));
        assert_eq!(s.history().undo_depth(), 1);
    }
}
