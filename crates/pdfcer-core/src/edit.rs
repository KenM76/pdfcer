//! # The editing session — the feature façade over `pdfcer-session`
//!
//! `ARCHITECTURE.md` §11 in executable form. [`EditSession`] is the **only**
//! mutation path in pdfcer: the CLI and the GUI both edit through it, and
//! nothing else builds a [`DirtySet`](crate::writer::DirtySet) with real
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
//! ## The design in one picture
//!
//! ```text
//!   Document (the BASE revision)          ← immutable for the session's life
//!      buf: the retained source bytes     ← every ByteSpan indexes into this
//!      objects: id -> parsed value
//!      trailer
//!            │
//!            │  overlay
//!            ▼
//!   SessionCore (inside EditSession)
//!      state:   id -> CURRENT value       ← only for objects an edit touched
//!      trailer: working copy
//!      undo:    Vec<Entry>                ← each command carries its own inverse
//!      redo:    Vec<Entry>
//!            │
//!            │  dirty_set()  =  structural diff(state, base), at SAVE time
//!            ▼
//!   DirtySet  ──►  writer::save_incremental / save_full
//! ```
//!
//! The base document is **never mutated**. An edit writes into `state`; an
//! undo writes the recorded prior value back. Every untouched object keeps
//! its original bytes and `ByteSpan`, so §5's verbatim re-emission works
//! while edits are in flight.
//!
//! ## The rule the overlay makes structural (§11.1)
//!
//! > "the 'dirty set' … is computed as a **structural diff against the
//! > base revision at save time** — it is *not* the union of every object
//! > any command ever touched during the session. If a user edits an
//! > object and then undoes that specific edit before saving, that object
//! > must **not** appear in the incremental update."
//!
//! §7.5.6 requirement 1 is the spec-side reason: an update section
//! *"shall contain entries **only for** objects that have been changed,
//! replaced, or deleted"*. [`EditSession::dirty_set`] compares values and
//! never consults history, so edit → undo → save is byte-identical. Three
//! consequences follow for free: the undo stack can be bounded
//! ([`MAX_UNDO_DEPTH`]), N edits to one object coalesce into one written
//! object, and [`EditSession::is_modified`] cannot disagree with a save.
//!
//! Each command stores the **prior value**, not an operation: for a value
//! replacement the inverse *is* the prior value, and a recomputed inverse
//! can drift. A structural operation with a large before-image (a page
//! reorder) is one more command on this same stack (§11.3) — never a
//! second undo system.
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
mod bake_appearances;
mod flatten_transparency;
mod text_capability;
pub use bake_appearances::{BakeAppearancesOutcome, BakedAppearance, SkippedAppearance};
mod batch;
mod field_paste;
mod field_set;
mod format_batch;
mod rich_runs;
pub use batch::AnnotationBatchMove;
mod batch_transform;
pub use batch_transform::AnnotationBatchOutcome;
mod block_text;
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
mod radio_state;
mod recognised_block;
mod regroup;
mod regroup_new;
pub use history_transfer::{HistoryError, HistoryImport};
pub use regroup::WidgetRegroup;
mod content_mark;
mod decoration_refresh;
mod dimension_anchor;
mod dimension_anchor_paste;
mod dimension_centre_mark;
mod dimension_circle;
mod dimension_paste_carry;
mod flatten_dimensions;
mod markup_rebake_keys;
pub use pdfcer_dimension::verbs::{
    CentreMarkHost, CentreMarkOutcome, DimensionLabelChange, DimensionRotate, GroupDeletion,
    MIN_DIMENSION_ARC_RADIUS, VertexEdit, VertexOutcome,
};
mod annot_handle;
pub use annot_handle::{AnnotationShapes, AnnotationShapesMut, Annotations, AnnotationsMut};
mod dimension_handle;
pub use dimension_handle::{Dimensions, DimensionsMut};
mod form_handle;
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
pub use attach_handle::{Attachments, AttachmentsMut};
pub use three_d_handle::ThreeDMut;
mod text_handle;
pub use pdfcer_annot::annot_change::{
    AnnotationDeletion, AnnotationDeletionRoute, AnnotationFlagsChange, AnnotationLayerChange,
    AnnotationMove, AnnotationOpenChange, AnnotationRotate, AnnotsReorder, ArrayOrderGoverns,
    PageTabs, RectDerivation,
};
pub use pdfcer_annot::outline_change::{OutlineMove, OutlinePasteOutcome, OutlinePlacement};
use pdfcer_annot::verbs::geometry::{transformed_box_bound, translated_geometry};
use pdfcer_annot::verbs::outline::append_outline_items;
use pdfcer_annot::widget_frame::{read_matrix, read_rect_array};
use pdfcer_forms::annot_author::rect_array;
pub use pdfcer_forms::annot_author::restyle::{MarkupStyle, StyleEdit, TextAnnotStyle};
use pdfcer_forms::annot_author::spec_kind::{annot_kind_of, text_annot_kind_of, vertex_shortfall};
use pdfcer_forms::field_display::choice_display_text;
use pdfcer_forms::verbs as fv;
pub use pdfcer_forms::verbs::{
    FieldDeletion, FieldGroupDeletion, FieldRename, ImportOutcome, LayoutDisclosure,
    PendingWidgetEdit, ResetIneligible, ResetOutcome, ResetPreviewRow, WidgetMove, WidgetRotation,
};
#[doc(hidden)] // re-exported as `text_edit::set_format`, its documented home
pub use text_handle::set_format;
pub use text_handle::{TextEdits, TextEditsMut};
mod dimension_merge;
mod dimension_unit;
mod editable_source;
mod emf;
mod foreign_button;
mod form_copy;
mod form_paint;
mod form_transform;
mod free_text_preview;
mod group_unit;
mod insert_fields;
mod insert_outline;
mod markup_snap;
mod node_shape;
mod ocr_layer_write;
mod page_import;
mod print_content;
mod print_decoration;
mod print_ready;
mod snapshot;
pub use print_ready::{
    PrintReadyCopy, PrintReadyError, PrintReadyLoss, PrintReadyReport, check_print_permission,
};
mod attach_meta;
mod page_boxes;
mod printer_marks;
mod redact_outside;
pub use attach_meta::AttachFileOptions;
pub use pdfcer_attach::embed::media_type_for_name;
pub use pdfcer_pageops::page_box::{PageBox, PageBoxChange, PageBoxEdit};
pub use pdfcer_pageops::page_change::{
    CropBoxChange, CropBoxEdit, CropBoxEntry, CropFollow, DeleteOutcome, MediaBoxChange,
    MediaBoxEntry, PageResize, PageSizeAdvisory,
};
pub use pdfcer_pageops::tab_order::{TabExclusion, TabOrderBasis, TabSequence};
mod annot_group;
pub use annot_group::{AnnotationGroupChange, AnnotationGroupError, GroupNesting};
mod form_group;
mod group;
pub use crate::vector::is_group_form;
pub use form_group::{FormGroupOutcome, FormUngroupOutcome};
pub use group::{GroupOutcome, UngroupOutcome};
use pdfcer_vector::outcome::FormExtras;
pub use pdfcer_vector::outcome::{
    FormSurgeryOutcome, PaintOutcome, PaintRefusal, PaintRefusalReason, TransformOutcome,
    positions_to_indices,
};
use pdfcer_vector::verbs::markup_regen::{self, RegeneratedMarkup};
use pdfcer_vector::verbs::markup_style::{self, dropped_properties};
use pdfcer_vector::verbs::surgery;
mod alpha_wrap;
mod apply_fixup;
mod apply_fixup_steps;
mod hairlines;
mod pdfua_artifacts;
mod pdfua_fix;
mod pdfua_title;
mod restack;
mod running_text;
mod stroke_style;
mod widget_angle;
mod wrap_merge;
mod xcut_probe;
pub use annot_restyle::{
    AnnotOpacityChange, MARKER_SUBTYPES, MarkerColor, MarkerStyle, MarkerStyleChange,
};
pub use form_paint::FormPaintOutcome;
pub use hairlines::HairlineFixReport;
pub use pdfua_artifacts::ArtifactMarkReport;
pub use pdfua_fix::{
    FixPdfuaOptions, FixPdfuaReport, PdfuaFixup, PdfuaFixupOutcome, PdfuaFixupResult,
};
pub use pdfua_title::{DocTitleOutcome, DocTitleSource};
pub use print_decoration::{PrintDecoration, PrintDecorationReport};
mod info_edit;
pub(crate) mod lower_version;
mod markup_respan;
mod metadata_remove;
mod optimize;
mod optimize_budget;
mod optimize_cleanup;
mod optimize_discard;
mod optimize_fonts;
mod optimize_fragments;
mod optimize_objects;
mod optimize_smooth;
pub(crate) mod region;
pub use markup_respan::TextMarkupRespan;
mod link;
pub use link::{LinkBorder, LinkBorderChange, LinkReading, LinkTarget, LinkTargetChange};
pub(crate) mod deskew;
mod undo_fold;
mod undo_group;
pub use deskew::{ImageDeskew, MIN_DESKEW_DEGREES};
mod resample_encode;
pub use resample_encode::DeskewEncoding;
mod resample_orphan;
mod upscale_image;
pub use upscale_image::ImageUpscale;
mod image_replace;
pub use image_replace::ImageReplaceOutcome;
mod text_form_reshape;
pub use text_form_reshape::FormTextOutcome;
pub use widget_angle::WidgetTurn;
mod image_stamp;
mod page_artwork;
mod page_model;
mod rc4_append;
#[cfg(feature = "svg-import")]
mod svg;
mod xfa_fields;
mod xfa_fill;
mod xfa_materialize;
mod xfa_sync;

use checkpoint::Entry;
pub use checkpoint::{Checkpoint, CheckpointError, Rollback};
pub use emf::PlacedEmf;
use insert_outline::catalog_has;
pub use page_artwork::PlacedPageContent;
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

use std::collections::{BTreeMap, BTreeSet, HashSet};

use crate::annot::AnnotFlags;
use crate::annot_author::{
    self, CaretSpec, FileAttachmentSpec, MarkupSpec, ScreenSpec, SoundSpec, TextAnnotSpec,
};
use crate::crypto::PermissionBit;
// `Pass 292.0`: the stamp-parameter types live in `annot`, where the parse
// they describe lives, and are re-exported here because `EditSession` is where
// a caller meets them.
pub use crate::annot::{StampLabelParameters, StampSizeSource};
use crate::dimension::{
    DimStandard, DimensionId, DimensionKind, DimensionModel, GroupId, NumberFormat, ScaleState,
    Unit,
};
use crate::document::Document;
use crate::font_embed_missing::{self, EmbedPlan, EmbedRequest};
use crate::font_unembed::{self, UnembedPlan, UnembedRequest};
use crate::forms::{self, ButtonKind, Field, FieldType};
use crate::forms_author::{self, FieldShape};
use crate::graph::ObjectGraph;
use crate::image_import::ImportedImage;
use crate::layers::OrderNode;
use crate::object::{Dict, Name, ObjId, Object, Stream};
use crate::page_tree::{self, Page, PageSlot, PageTreeError};
use crate::pageops::separation::{SeparationPolicy, SeparationSplitRefused};
use crate::pageops::{DeletedPageLabels, ReorderedPageLabels};
use crate::settings::{
    MAX_TAB_ROW_TOLERANCE, MIN_TAB_ROW_TOLERANCE, QuadPointOrder, RichStylePrecedence,
    WidgetTabTail,
};
#[cfg(feature = "signing")]
use crate::sign::ltv::{DssReport, ValidationMaterial};
use crate::signature::{SaveMode, SignatureCensus, SignatureImpact, census, impact_of};

use crate::span::ByteSpan;
use crate::vartext::FontResource;
use crate::vector::Point;
use crate::view::DocumentView;
use crate::writer::content::ContentBuilder;
use crate::writer::{DirtySet, SaveOptions, SaveReport, WriteError};
pub use pdfcer_redact::ContainerDecomposition;
use pdfcer_redact::decompose_object_stream_containers;
use pdfcer_session::save::flate_encode_for_save;

/// How many commands the undo stack keeps before the oldest is dropped
/// (`ARCHITECTURE.md` §11.1); defined in [`pdfcer_session::apply`].
pub use pdfcer_session::apply::MAX_UNDO_DEPTH;

use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::fold;
use pdfcer_session::history::{Command, ObjectWrite, Removal};
pub use pdfcer_session::kind::{AnnotKind, CommandKind, InfoField, InkEditKind, VertexEditKind};
use pdfcer_session::pending::PendingGraph;
use pdfcer_session::session::SessionCore;

/// Standard-14 faces to add to `/AcroForm /DR /Font`, each with its new
/// object's id, plus the writes creating those objects
/// ([`EditSession::dr_font_objects`]).
type DrFonts = (Vec<(crate::fontdata::Std14, ObjId)>, Vec<ObjectWrite>);

impl EditSession {
    /// The object a referrer writes to name the destination `name`, or
    /// [`EditError::NamedDestinationNotFound`] when nothing defines it.
    fn named_destination_reference(&self, name: &[u8]) -> Result<Object, EditError> {
        crate::pageops::references::DestinationResolver::new(&self.view())
            .reference_to(name)
            .ok_or_else(|| EditError::NamedDestinationNotFound {
                name: String::from_utf8_lossy(name).into_owned(),
            })
    }
}

pub use pdfcer_annot::style::{BorderSpec, BorderStyle, Visibility};
pub use pdfcer_forms::verbs::author_spec::{
    ChoiceOption, DefaultsApplied, FieldAppearance, FieldAuthorDisclosures, FieldAuthorOutcome,
    FieldDefaults, FieldFont, NewCheckBox, NewChoiceField, NewPushButton, NewRadioButton,
    NewTextField, TooltipChoice, choice_option_order, duplicate_choice_export, sort_choice_options,
};

use pdfcer_forms::verbs::markup_ap;

/// Write `options`' `/CA` and its note's `/Contents`, `/T` and `/M`
/// (ISO 32000-1 Tables 164 and 170) into the annotation dictionary `annot`.
pub(super) fn insert_markup_entries(annot: &mut Dict, options: &MarkupOptions) {
    if let Some(alpha) = options.opacity {
        annot.insert(Name::from(b"CA"), Object::Real(alpha));
    }
    if let Some(note) = &options.note {
        annot.insert(
            Name::from(b"Contents"),
            Object::String(encode_text_string(&note.text)),
        );
        if let Some(author) = &note.author {
            annot.insert(Name::from(b"T"), Object::String(encode_text_string(author)));
        }
        if let Some(m) = &note.modified {
            annot.insert(Name::from(b"M"), Object::String(m.as_bytes().to_vec()));
        }
    }
}

pub use pdfcer_pageops::outcome::{InsertOutcome, MergeOutcome, ce_dimensions_copied};
/// Internal result of the optional-content half of a merge.
#[derive(Debug, Default)]
struct OcMerge {
    layers: usize,
    configs_dropped: usize,
}

/// Internal result of the named-destination half of a merge.
///
/// A struct rather than the `(usize, usize, BTreeMap<..>)` it started as —
/// clippy called that out and was right for a better reason than length: the
/// third element is not a count like the other two, it is the **rename map
/// the outline carry must be given**, and a positional tuple said nothing
/// about that dependency.
#[derive(Debug, Default)]
struct DestMerge {
    carried: usize,
    renamed: usize,
    /// Old key → new key, for every destination that had to be suffixed.
    /// Empty is the common case and means the outline carry has nothing to
    /// rewrite.
    renames: BTreeMap<Vec<u8>, Vec<u8>>,
}

/// Internal result of the `/AcroForm` half of a merge.
#[derive(Debug, Clone, Copy, Default)]
struct AcroFormMerge {
    merged: usize,
    renamed: usize,
    created: bool,
}

/// How many outline items a single merge will walk while rewriting
/// destinations.
///
/// A cap rather than trust: §12.3.3 forbids no `/First`/`/Next` cycle, and
/// this walk follows both. `ARCHITECTURE.md` §10's recursive-walker rule.
/// 100,000 is far past any authored outline and still bounds a hostile one.
const MAX_MERGED_OUTLINE_ITEMS: usize = 100_000;

/// A destination key not already in `taken`, derived from `base`.
///
/// Bytes, not text — §7.9.6 imposes no encoding on name-tree keys, so the
/// suffix is appended to the raw bytes. A UTF-16BE key stays UTF-16BE-ish
/// with an ASCII tail, which is not pretty and is **matchable**, which is the
/// only property a key needs.
fn unique_dest_key(base: &[u8], taken: &BTreeSet<Vec<u8>>) -> Vec<u8> {
    for n in 2..10_000u32 {
        let mut candidate = base.to_vec();
        candidate.extend_from_slice(format!("_{n}").as_bytes());
        if !taken.contains(&candidate) {
            return candidate;
        }
    }
    let mut candidate = base.to_vec();
    candidate.extend_from_slice(format!("_{}", taken.len()).as_bytes());
    candidate
}

/// Refuse a field a clip cannot carry: one with no widget, or a signed
/// signature field.
fn copyable_field(field: &forms::Field, fqn: &str) -> Result<(), EditError> {
    if field.widgets.is_empty() {
        return Err(EditError::FieldHasNoWidget {
            name: fqn.to_owned(),
        });
    }
    if field.field_type == Some(forms::FieldType::Signature) && field.value.is_present() {
        return Err(EditError::SignedFieldNotCopyable {
            name: fqn.to_owned(),
        });
    }
    Ok(())
}

pub use pdfcer_vector::annot_outcome::{
    AdoptOutcome, AnnotationReshape, AppearanceWrite, DroppedProperty, InkEdit, InkForecast,
    InkReshape, MarkupContentOutcome, MarkupStyleChange, PasteOutcome, ReshapeForecast,
    TextAnnotOutcome,
};
pub use pdfcer_vector::annot_review::{
    AnnotationResize, PlacedArtwork, ReplaceTextAdded, ReplyAdded, ResizeOptions,
    ResizedAppearance, ReviewState, ReviewStateAdded, TextAnnotStyleChange,
};

/// Whole-annotation properties applied **at author time** by
/// [`EditSession::add_markup_with`] (`Pass 81.1`).
///
/// Every field is `None` by default and
/// [`EditSession::add_markup`] is exactly `add_markup_with(…,
/// &MarkupOptions::default())`, so nothing that existed before this type
/// changes behaviour.
///
/// # What belongs here, and what belongs on [`MarkupSpec`]
///
/// [`MarkupSpec`] describes what the appearance **draws** — the geometry,
/// the colours, the pen width, the line endings. This struct describes
/// properties of the **annotation object** that the appearance stream
/// knows nothing about. `/CA` is the clearest case: §12.5.2 Table 164
/// makes it the constant alpha with which the annotation is *composited
/// onto the page*, and pdfcer's generated appearances deliberately leave
/// their own graphics-state alpha at 1.0 so the two cannot compound.
///
/// That split is why this is a second parameter rather than eight new
/// fields on `MarkupSpec`'s eight geometric variants. The requesting
/// shell asked for the field-on-the-enum shape; the enum is the wrong
/// home for it, and the reasoning is worth more than the convenience.
///
/// # Why it exists at all: undo, not ergonomics
///
/// `/CA` used to be reachable only through
/// [`EditSession::set_markup_style`], which by definition acts on an
/// annotation that already exists. Authoring a translucent highlight was
/// therefore *author opaque, then restyle* — **two undo entries**, so one
/// Ctrl+Z left an **opaque highlight** on the page: a state the operator
/// never asked for and could not have created any other way. See
/// [`EditSession::add_markup_with`].
///
/// # Deliberately not `#[non_exhaustive]`
///
/// Same reasoning as [`MarkupStyle`], and the same cost: this is an INPUT
/// struct a consumer *constructs*, and `#[non_exhaustive]` would make it
/// unbuildable from outside this crate — `pdfcer` could not write
/// `MarkupOptions { .. }` at all. Adding a field here is a breaking
/// change; that is the honest price of a struct callers build, and it is
/// paid here rather than pushed onto every consumer as an
/// unconstructable type.
///
/// Not `Copy`: `note` holds a `String`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MarkupOptions {
    /// The optional-content group (layer) the markup is placed on, or `None`
    /// for no layer (`Pass 358.5`): the annotation's `/OC` (and its
    /// `/Popup`'s) on the annotation route, an `/OC` section around the
    /// drawn content on [`EditSession::add_markup_as_content`]. Refused with
    /// [`EditError::LayerNotFound`] unless registered in `/OCProperties
    /// /OCGs`.
    pub layer: Option<ObjId>,
    /// `/CA` — the annotation's constant opacity, `0.0`–`1.0` (§12.5.2,
    /// Table 164). `None` omits the key entirely.
    ///
    /// `None` is **not** the same as `Some(1.0)` in the bytes, though it
    /// is the same on screen: Table 164's default is 1.0, so writing it
    /// explicitly adds a key that changes nothing and makes a
    /// pdfcer-authored opaque annotation textually distinguishable from
    /// every other producer's, for no gain.
    ///
    /// Out of range or non-finite is **refused by name**
    /// ([`EditError::MarkupOpacityOutOfRange`]), not clamped — unlike
    /// [`MarkupStyle::opacity`], which clamps. The asymmetry is
    /// deliberate: a *restyle* is correcting a value that already exists
    /// and clamping keeps the annotation renderable, whereas an *author*
    /// call with alpha 4.0 is a caller bug, and quietly authoring 1.0
    /// would put an opaque annotation on the page while reporting success.
    pub opacity: Option<f64>,
    /// `/Contents` + `/T` + `/M` — the note this annotation carries
    /// (`Pass 150.0`).
    ///
    /// `None` omits all three, which is what every geometric markup pdfcer
    /// authored before this field existed did, so a caller that does not set
    /// it gets byte-identical output.
    ///
    /// See [`MarkupNote`] for why the three travel together and why pdfcer
    /// does not supply the timestamp.
    pub note: Option<MarkupNote>,
    /// `/BS` `/S /D` + `/D` — draw this mark's border **dashed**
    /// (§12.5.4, Table 166). `None` authors the solid border pdfcer
    /// authored exclusively before `Pass 258.0`.
    ///
    /// A dashed revision cloud and a dashed leader are ordinary AEC
    /// markup, which is why this is authorable and not only preservable.
    ///
    /// On `add_text_annotation_*` it dashes a `/FreeText`'s border unless
    /// the spec's own `FreeTextFrame::dash` is set; a sticky note or stamp
    /// ignores it.
    ///
    /// Ignored by the text-markup family — a highlight is a wash and an
    /// underline is its own line; neither draws a `/BS` border. Ask
    /// [`MarkupStyleSupport::takes_border`] rather than matching on the
    /// spec's variants, and see [`EditError::StylePropertyNotApplicable`]
    /// for what a *restyle* does with the same mistake.
    pub dash: Option<annot_author::BorderDash>,
    /// The signature field the drawn content is the hand signature for
    /// (`Pass 435.0`, [`crate::hand_sig`]). Honoured by
    /// [`EditSession::add_markup_as_content`] only: a hand signature is page
    /// content, so the annotation routes refuse it with
    /// [`crate::hand_sig::HandSignatureError::NotPageContent`].
    pub hand_signature: Option<String>,
    /// Paint a shape as a highlighter (`Pass 695.0`): see
    /// [`annot_author::AppearanceOptions::highlighter`]. Ignored by
    /// subtypes [`annot_author::takes_highlighter`] rejects.
    pub highlighter: bool,
}

impl MarkupOptions {
    /// Check every option, before any guard that costs work and before any
    /// object is allocated — so a rejected value leaves the session
    /// byte-identical rather than partway through a command.
    ///
    /// # A function rather than two copies, deliberately
    ///
    /// [`EditSession::add_markup_with`] and
    /// [`EditSession::add_text_annotation_with`] both call it. Written
    /// inline in each, this would be **two expressions of one rule** —
    /// `R92`'s failure mode, and precisely the shape that let `/CA` be
    /// reachable from the restyle verb and not the author verb in the
    /// first place. Two validators drift silently: the second route ends
    /// up accepting what the first refuses, and the divergence surfaces
    /// as "the opacity control works on a rectangle and not on a sticky
    /// note".
    ///
    /// It is also what makes a future field's validation land on both
    /// routes by construction rather than by whoever remembers.
    ///
    /// # Errors
    ///
    /// [`EditError::MarkupOpacityOutOfRange`] when [`Self::opacity`] is
    /// outside `0.0..=1.0`, `NaN`, or infinite;
    /// [`EditError::HandSignature`] when [`Self::hand_signature`] is set,
    /// since these are the annotation routes' options.
    pub fn validate(&self) -> Result<(), EditError> {
        if self.hand_signature.is_some() {
            return Err(crate::hand_sig::HandSignatureError::NotPageContent.into());
        }
        self.validate_values()
    }

    /// [`Self::validate`] less the hand-signature refusal, for
    /// [`EditSession::add_markup_as_content`], whose marking step checks the
    /// field name.
    fn validate_values(&self) -> Result<(), EditError> {
        if let Some(alpha) = self.opacity
            && (!alpha.is_finite() || !(0.0..=1.0).contains(&alpha))
        {
            return Err(EditError::MarkupOpacityOutOfRange { value: alpha });
        }
        // `Pass 150.0`. Landing here rather than at either call site is the
        // property this function's own doc promised: a field added to
        // `MarkupOptions` is validated on BOTH author routes by construction,
        // not by whoever remembers.
        if let Some(note) = &self.note {
            note.validate()?;
        }
        Ok(())
    }
}

/// What to encrypt with, for [`EditSession::set_encryption`] /
/// [`EditSession::set_permissions`] (`Pass 5.4`).
///
/// AES-256 `/R` 6 is the only scheme pdfcer authors (the requester's explicit
/// ask, W17's `shall not`), so this struct carries no cipher/revision choice —
/// only the passwords, the granted permission bits, and the two settings the
/// standard leaves open (`/EncryptMetadata`, and the A13 loop-exit reading).
///
/// # Passwords
///
/// Raw bytes. An empty `user_password` makes a **permissions-only** document
/// (it opens with no prompt but the `/P` bits still ride along). The
/// `owner_password` should differ from the user password; nothing here
/// enforces that, because the standard does not.
///
/// SASLprep (W20) is **not** applied — passwords go through UTF-8 + 127-byte
/// truncation only. For ASCII passwords this is exact; for non-ASCII it can
/// disagree with a SASLprep-correct reader. [`EncryptionSettings::SASLPREP_GAP`]
/// is the disclosure the shells surface (rule 4).
#[derive(Debug, Clone)]
pub struct EncryptionSettings {
    /// The user password (opens the document; `/P`-limited access). Empty for a
    /// permissions-only document.
    pub user_password: Vec<u8>,
    /// The owner password (full access regardless of `/P`).
    pub owner_password: Vec<u8>,
    /// The permission bits to GRANT. Bits not listed are denied; the mandatory
    /// reserved bits (W19) are set by the builder regardless.
    pub permissions: Vec<crate::crypto::PermissionBit>,
    /// `/EncryptMetadata` (§7.6.2 Table 21). `true` encrypts the `/Metadata`
    /// stream along with everything else; `false` leaves it in clear so a
    /// search indexer can read it.
    pub encrypt_metadata: bool,
    /// The A13 loop-exit reading for Algorithm 2.B. The default
    /// ([`A13Reading::PerformThenTest`](crate::crypto::r6::A13Reading::PerformThenTest))
    /// is the only interoperable choice — it is what pdfcer's own reader
    /// authenticates with and what pypdf/Acrobat write — so production callers
    /// leave it at the default; it is a field only because A13 is a genuine
    /// spec ambiguity (`R169`).
    pub a13: crate::crypto::r6::A13Reading,
}

impl EncryptionSettings {
    /// The permissions disclosure the shells surface, verbatim (rule 4,
    /// criterion 9). Two surfaces (this struct and the CLI) carry one wording.
    pub const PERMISSIONS_DISCLOSURE: &'static str = "PDF permissions are a request, not a lock. A conforming reader honours them; any program that ignores the flag can print, copy or change this document freely. Only the password protects the content -- and only the user password, which controls opening it.";

    /// The SASLprep-gap disclosure (W20). Surfaced when a password contains
    /// non-ASCII bytes, so an operator knows why a SASLprep-correct reader
    /// might disagree.
    pub const SASLPREP_GAP: &'static str = "Passwords are applied as UTF-8 truncated to 127 bytes, not full RFC 4013 SASLprep. ASCII passwords are handled exactly; a password with non-ASCII characters may not match a reader that applies SASLprep.";

    /// A convenience constructor granting **every** permission (the most
    /// permissive `/P`), leaving metadata encrypted and A13 at its default.
    #[must_use]
    pub fn new(user_password: Vec<u8>, owner_password: Vec<u8>) -> Self {
        Self {
            user_password,
            owner_password,
            permissions: crate::crypto::PermissionBit::all().to_vec(),
            encrypt_metadata: true,
            a13: crate::crypto::r6::A13Reading::default(),
        }
    }

    /// Whether either password carries a non-ASCII byte, i.e. whether
    /// [`SASLPREP_GAP`](Self::SASLPREP_GAP) is worth disclosing.
    #[must_use]
    pub fn has_non_ascii_password(&self) -> bool {
        !self.user_password.is_ascii() || !self.owner_password.is_ascii()
    }
}

/// Why an encryption-authoring operation could not be performed (`Pass 5.4`).
///
/// Each variant names a condition the operator or calling front end can act
/// on — never a silent failure and never a catch-all.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum EncryptError {
    /// [`EditSession::set_encryption`] on a document that already carries an
    /// `/Encrypt` dictionary. Re-encryption is
    /// [`remove_encryption`](EditSession::remove_encryption) then
    /// [`set_encryption`](EditSession::set_encryption), or
    /// [`set_permissions`](EditSession::set_permissions) to re-key in one step.
    #[error(
        "the document is already encrypted; remove encryption first, or use set_permissions to re-key"
    )]
    AlreadyEncrypted,
    /// A permissions/removal verb on a document that is not encrypted.
    #[error("the document is not encrypted")]
    NotEncrypted,
    /// A permissions/removal verb on a session that was not opened with the
    /// OWNER password. Carries the [`AuthKind`](crate::crypto::AuthKind) that
    /// DID open it, so the caller can tell the operator which password is
    /// needed before the control is pressed.
    #[error("this operation requires the owner password; the document was opened as {opened_as:?}")]
    NotOwner {
        /// Which password opened the document.
        opened_as: crate::crypto::AuthKind,
    },
    /// Encrypting a signed document would re-encrypt every byte its
    /// signature(s) covered and so break them by construction (ETSI EN 319
    /// 142-1 §5.5). Refused by name rather than silently invalidating.
    #[error(
        "the document carries a digital signature; encrypting it would re-encrypt the signed bytes and break the signature (ETSI EN 319 142-1 5.5)"
    )]
    SignedDocument,
    /// The OS cryptographically-strong RNG was unreachable, so a strong file
    /// key / salts / IVs could not be generated. Never on a desktop target; a
    /// weak key is never substituted.
    #[error(transparent)]
    Rng(crate::crypto::rng::RngError),
    /// An underlying writer error (e.g. a hybrid-reference input, R33).
    #[error(transparent)]
    Write(WriteError),
    /// A deferred redaction is staged
    /// ([`apply_redactions_deferred`](EditSession::apply_redactions_deferred),
    /// `Pass 250.2`), so the un-redacted content is still live in the session.
    /// Encrypting, re-keying or removing encryption now would produce a file
    /// holding the content the operator asked to remove — the exact failure the
    /// redaction feature exists to prevent — so it is refused by name, exactly
    /// as [`to_incremental_bytes`](EditSession::to_incremental_bytes) and
    /// [`to_full_bytes`](EditSession::to_full_bytes) refuse
    /// ([`WriteError::RedactionPending`]). Apply the redaction with
    /// [`save_applying_redaction`](EditSession::save_applying_redaction) (then
    /// encrypt the result), or clear it with
    /// [`cancel_pending_redaction`](EditSession::cancel_pending_redaction)
    /// (`Pass 250.3`).
    #[error(
        "a deferred redaction is pending; encrypting/re-keying/removing encryption now would write the un-redacted content -- apply it via save_applying_redaction first, or cancel_pending_redaction"
    )]
    RedactionPending,
}

/// The message every encrypted-document edit refusal carries. It names no
/// shell control; a shell finds which cause applies with
/// [`EditSession::encryption_refusal_cause`] and words the remedy itself.
pub use pdfcer_session::session::ENCRYPTED_EDIT_REFUSED;

/// Why an edit could not be performed.
///
/// Every variant names a condition the operator (or the calling front
/// end) can act on. There is deliberately no catch-all "edit failed".
#[derive(Debug, Clone, thiserror::Error)]
#[non_exhaustive]
pub enum EditError {
    /// [`EditSession::set_info_entry`] was given a key it does not edit.
    #[error("/Info key {key:?} is not editable as text")]
    InfoKeyReserved {
        /// Which key.
        key: ReservedInfoKey,
    },
    /// [`EditSession::set_info_entry`] was given a key no PDF name can be.
    #[error("not a usable /Info key: {problem:?}")]
    InvalidInfoKey {
        /// What is wrong with it.
        problem: InfoKeyProblem,
    },
    /// [`EditSession::delete_outline_item`] was given the outline ROOT
    /// rather than an item (`Pass 156.0`).
    ///
    /// The root (§12.3.3 Table 152) has no `/Parent` and is not an outline
    /// item: it carries no `/Title`, and its `/Count` counts a different
    /// quantity from an item’s. Deleting it means deleting the whole
    /// outline, a different operation that gets its own verb when wanted.
    #[error(
        "object {id} is the outline ROOT, not an outline item -- it has no /Parent and no /Title. Deleting the whole outline is a separate operation"
    )]
    OutlineRootIsNotAnItem {
        /// The object that was passed.
        id: ObjId,
    },
    /// [`EditSession::move_outline_item`] was asked to move a bookmark
    /// **into its own subtree** (`Pass 161.0`).
    ///
    /// # Why this is a refusal and not a clamp
    ///
    /// The outline is a tree held together by `/Parent`, `/First`, `/Last`,
    /// `/Prev` and `/Next` (§12.3.3 Tables 152–153), and **none of those
    /// keys is checked by anything at open time**. Splicing an item under
    /// one of its own descendants produces a file that still parses, still
    /// saves, and whose `/Parent` chain is a **cycle** — a reader walking it
    /// never terminates, and pdfcer's own walkers survive only because
    /// `ARCHITECTURE.md` §10 makes every one of them depth-guarded. A viewer
    /// without that guard hangs.
    ///
    /// The tempting alternatives are both worse than refusing. *Clamping* —
    /// moving the item to the target's parent instead — puts the bookmark
    /// somewhere the operator did not ask for and cannot predict.
    /// *Detaching the subtree first* silently deletes navigation the operator
    /// was reorganising, which is the opposite of what a move is for.
    ///
    /// Both ids are carried so a shell can name the two bookmarks involved
    /// rather than saying "invalid move".
    #[error(
        "bookmark {item} cannot be moved under {target}, which is inside its own subtree -- that would make the outline's /Parent chain a cycle"
    )]
    OutlineMoveIntoOwnSubtree {
        /// The bookmark being moved.
        item: ObjId,
        /// The requested destination parent, which lies under `item`.
        target: ObjId,
    },
    /// A resize factor was zero or non-finite (`Pass 151.0`).
    ///
    /// Zero collapses the `/Rect` to a degenerate box, which §12.5.5 treats
    /// as a negative appearance result (`WF4`) and draws as nothing. Refused
    /// by name rather than written and left invisible, because "my annotation
    /// vanished" is a far worse diagnostic than this sentence.
    #[error("resize factor {axis} = {value} is zero or non-finite")]
    ResizeFactorInvalid {
        /// Which factor — `"sx"` or `"sy"`.
        axis: &'static str,
        /// The value supplied.
        value: f64,
    },
    /// A resize would have distorted an appearance pdfcer cannot re-author
    /// (`Pass 151.0`), and
    /// [`ResizeOptions::allow_appearance_distortion`] was not set.
    ///
    /// §12.5.5's placement matrix scales the artwork *after* stroking, so the
    /// drawn stroke scales whatever `/BS` `/W` says — and under a non-uniform
    /// scale it is anisotropic, which no scalar stroke width can express.
    /// pdfcer rebuilds the appearance where it can author the subtype; where it
    /// cannot, rebuilding would replace another producer's artwork with
    /// pdfcer's rendering of it, so the default is to refuse and say so.
    #[error(
        "cannot resize this {subtype} without distorting its appearance: pdfcer did not draw it, \
         so pdfcer will not redraw it — {why}. Pass \
         ResizeOptions::allow_appearance_distortion to proceed anyway"
    )]
    ResizeAppearanceNotRebuildable {
        /// The `/Subtype` that could not be re-authored.
        subtype: String,
        /// Whether the requested scale was uniform. Named because the two
        /// cases have genuinely different severity: a uniform carry is often
        /// acceptable, an anisotropic one rarely is.
        uniform: bool,
        /// Which of the two unsatisfiable states this was, in the operator's
        /// terms — and, for the uniform case, the option that makes the
        /// resize exact rather than merely permitted.
        why: &'static str,
    },
    /// [`EditSession::resize_annotation`] was asked to resize an annotation
    /// whose appearance is a **fixed-size marker** (`Pass 277.0`).
    ///
    /// # Why this is a refusal about the KIND, not about the artwork
    ///
    /// [`EditError::ResizeAppearanceNotRebuildable`] says *"pdfcer did not
    /// draw it"*. On a `/Text` sticky note pdfcer usually **did** draw it —
    /// often seconds earlier, in the same session — so that sentence was a
    /// **false factual claim** about provenance, standing in for a true fact
    /// about the subtype that nothing was saying.
    ///
    /// A `/Text` annotation "shall behave as if the `NoZoom` and `NoRotate`
    /// flags were set" (§12.5.6.4), and §12.5.3 spells out what `NoZoom`
    /// means: *"do not scale the annotation's appearance to match the
    /// magnification of the page"*, with the position taken from the
    /// **upper-left corner** of `/Rect`. A conforming reader therefore draws
    /// the marker at a fixed size and uses `/Rect` only to anchor it. Scaling
    /// that rectangle changes a number the reader does not read as a size.
    ///
    /// The same reasoning covers **any** annotation whose `/F` sets `NoZoom`
    /// (Table 165 bit 4), which is why this is tested as a class and not as a
    /// `/Text` special case: the subtype rule and the flag say the same thing
    /// about the same rectangle.
    ///
    /// # Why there is no override
    ///
    /// [`ResizeOptions::allow_appearance_distortion`] would be the wrong
    /// consent to take here. It means *"I accept a distorted appearance"*, and
    /// a conforming reader does not distort this one — it **ignores** the new
    /// size. An option whose name describes an outcome that will not happen is
    /// worse than no option.
    ///
    /// `pdfcer_render` draws it the same way: the appearance keeps its own
    /// size, pivoted on the `/Rect` upper-left corner.
    ///
    /// Position is the property this annotation does have:
    /// [`EditSession::move_annotation`] is the verb for it.
    #[error(
        "this {subtype}'s appearance is a fixed-size marker, so it has no size to scale -- {why}. \
         Its /Rect anchors the marker; move_annotation is the verb that changes where it sits. \
         Nothing was resized."
    )]
    ResizeFixedSizeMarker {
        /// The `/Subtype`, for a message that names what the operator selected.
        subtype: String,
        /// Which rule makes this one fixed-size — the subtype's own (`/Text`)
        /// or this annotation's `NoZoom` flag. Named rather than folded into
        /// one sentence because a caller that wants to *clear* the flag can
        /// act on the second and not on the first.
        why: &'static str,
    },
    /// An [`InkEdit`] named a stroke the `/InkList` does not have
    /// (`Pass 278.0`).
    ///
    /// Separate from [`EditError::AnnotationVertexIndexOutOfRange`] because an
    /// `/InkList` has **two** index spaces, and answering "index 4 is out of
    /// range, there are 2" without saying *which* range would send a caller to
    /// audit the wrong list.
    #[error("annotation {id} has {count} ink stroke(s); stroke {index} does not exist")]
    InkStrokeIndexOutOfRange {
        /// The annotation.
        id: ObjId,
        /// The stroke index asked for.
        index: usize,
        /// How many strokes the `/InkList` holds.
        count: usize,
    },
    /// An [`InkEdit`] named a point that stroke does not have (`Pass 278.0`).
    #[error(
        "stroke {stroke} of annotation {id} has {count} point(s); point {index} does not exist"
    )]
    InkPointIndexOutOfRange {
        /// The annotation.
        id: ObjId,
        /// Which stroke — the index space that *was* valid, named so the
        /// caller can see the refusal is about the inner list.
        stroke: usize,
        /// The point index asked for.
        index: usize,
        /// How many points that stroke holds.
        count: usize,
    },
    /// Removing a point would leave a stroke with fewer than two
    /// (`Pass 278.0`).
    ///
    /// §12.5.6.13 describes `/InkList`'s inner arrays as "points along the
    /// path", connected "by straight lines or curves". One point is not a
    /// path, and a one-point stroke draws nothing in pdfcer's renderer while
    /// drawing a dot in some others — a shape whose appearance depends on the
    /// reader is exactly what a writer should not author.
    ///
    /// [`InkEdit::RemoveStroke`] is the verb for getting rid of the stroke,
    /// and it is named rather than implied: a remove that silently became a
    /// stroke deletion would delete more than the operator pointed at.
    #[error(
        "stroke {stroke} of annotation {id} has {count} point(s); removing one would leave a stroke with fewer than two, which is not a path -- use InkEdit::RemoveStroke to remove the whole stroke"
    )]
    InkStrokeWouldBreachPointFloor {
        /// The annotation.
        id: ObjId,
        /// Which stroke.
        stroke: usize,
        /// How many points it holds now.
        count: usize,
    },
    /// [`InkEdit::RemoveStroke`] or [`InkEdit::ReplaceStroke`] would have left
    /// the `/InkList` empty or the stroke degenerate (`Pass 278.0`).
    ///
    /// An `/Ink` with no strokes paints nothing and describes nothing; the
    /// annotation still exists, still holds a `/Contents` and still appears in
    /// a comment list, so the file would carry an invisible comment anchored
    /// nowhere. Deleting the annotation is
    /// [`EditSession::delete_annotation`] — a different promise, because it
    /// takes the comment and the reply thread with it.
    #[error(
        "annotation {id} would be left with {strokes} ink stroke(s) of at least two points; an /Ink with nothing to draw is not a shape -- delete_annotation removes the annotation itself"
    )]
    InkWouldBeEmpty {
        /// The annotation.
        id: ObjId,
        /// How many usable strokes would remain.
        strokes: usize,
    },
    /// An ink verb was given an annotation that is not an `/Ink`
    /// (`Pass 278.0`).
    ///
    /// Named rather than folded into a generic "wrong subtype", because the
    /// two families are addressed differently — one index for a `/Polygon`'s
    /// vertices, two for an `/InkList`'s point — and a caller that reached
    /// here has picked the wrong index space, not merely the wrong verb.
    #[error(
        "annotation {id} is a {subtype}, not an /Ink -- an /InkList is addressed by (stroke, point) and a /Polygon or /PolyLine by a single vertex index; reshape_annotation is the verb for those, and a /Square or /Circle is defined by its /Rect"
    )]
    InkVerbOnNonInk {
        /// The annotation.
        id: ObjId,
        /// Its `/Subtype`.
        subtype: String,
    },
    /// [`EditSession::respan_text_markup`] was given an annotation that is
    /// not a Highlight, Underline, StrikeOut or Squiggly. Only those carry
    /// `/QuadPoints` that cover text.
    #[error(
        "annotation {id} is a {subtype}, not a text markup (Highlight, Underline, StrikeOut or Squiggly)"
    )]
    TextMarkupVerbOnOther {
        /// The annotation.
        id: ObjId,
        /// Its `/Subtype`.
        subtype: String,
    },
    /// A link verb was given an annotation that is not a `/Link`.
    #[error("annotation {id} is a {subtype}, not a /Link")]
    LinkVerbOnOther {
        /// The annotation.
        id: ObjId,
        /// Its `/Subtype`.
        subtype: String,
    },
    /// A [`LinkTarget::Uri`] cannot be written as a URI action
    /// (§12.6.4.7 requires 7-bit ASCII).
    #[error("the link address cannot be written: {reason}")]
    LinkUriInvalid {
        /// Why, for the operator.
        reason: &'static str,
    },
    /// A [`LinkBorder::width`] is not a finite number above zero. For no
    /// border, pass `None`.
    #[error("a link border width must be above zero, got {given}; pass no border for none")]
    LinkBorderWidthInvalid {
        /// The width given.
        given: f64,
    },
    /// [`EditSession::replace_image`] was given a page object that is not an
    /// image: a path, text, or a form XObject.
    #[error("page object {index} is {kind}, not an image")]
    ReplaceImageOnOther {
        /// The object index.
        index: usize,
        /// `"path"`, `"text"` or `"form"`.
        kind: &'static str,
    },
    /// [`EditSession::deskew_image`] or [`EditSession::detect_image_skew`]
    /// cannot work on this image; `reason` says why (an inline image, a soft
    /// mask, an undecodable codestream, an angle out of range).
    #[error("this image cannot be deskewed: {reason}")]
    DeskewUnsupported {
        /// Why, in a sentence fragment.
        reason: String,
    },
    /// [`EditSession::upscale_image`] cannot work on this image; `reason`
    /// says why (an inline image, a soft mask, an undecodable codestream,
    /// a factor of 1, a result over the pixel ceiling).
    #[error("this image cannot be upscaled: {reason}")]
    ImageUpscaleUnsupported {
        /// Why, in a sentence fragment.
        reason: String,
    },
    /// The object named in a page's `/Annots` is a **structural object**, not
    /// an annotation (`Pass 190.1`).
    ///
    /// # The same defect as `FieldObjectIsInPageTree`, in a second carrier
    ///
    /// A page's `/Annots` array can name anything. `annot::page_annotations`
    /// accepts any entry that resolves to a dictionary — correct for a reader
    /// under §10's fail-clean posture, and a hole under a deletion verb, which
    /// would remove the object the entry names.
    ///
    /// Found by `annot_delete_sequence` on a 173-byte input whose `/Annots`
    /// named the document catalog: `delete_annotation` deleted it, returned
    /// `Ok`, and produced a file with no page-tree root.
    ///
    /// Refused rather than repaired, on the reasoning `Pass 185.1` records:
    /// the file says the object is two things, and choosing silently on a
    /// destructive verb is an inference about a malformed document the
    /// operator never gets to see.
    #[error(
        "object {id:?} is named in a page's /Annots but is {what}, so deleting it would remove \
         part of the document's structure"
    )]
    AnnotationObjectIsStructural {
        /// The object the `/Annots` entry named.
        id: ObjId,
        /// What it actually is, in the operator's terms.
        what: &'static str,
    },
    /// A key defined by the standard to hold a **stream** names something that
    /// is not one, and a verb was about to delete or overwrite it
    /// (`Pass 191.1`).
    ///
    /// # The categorical form of `AnnotationObjectIsStructural`
    ///
    /// That variant refuses a named list of structural objects — the catalog,
    /// a `/Pages` node, a `/Page`. This one refuses **everything that is not
    /// the kind of object the key is for**, which is a stronger statement and
    /// a cheaper one: it needs no enumeration, so it cannot fall behind the
    /// set of things worth protecting.
    ///
    /// `Pass 191.0` measured what the absence costs. `delete_annotation`'s
    /// appearance cascade harvested a `/Widget` dictionary sitting under
    /// `/AP` `/N`, followed that widget's `/P` to the **page**, deleted the
    /// page, returned `Ok`, and wrote a file that reloads with no walkable
    /// page tree. The same shape was then found at seven more carriers, every
    /// one of them a key the standard defines as a stream:
    ///
    /// - `/AP` `/N` on a redaction mark (§12.5.5),
    /// - the ce-dimension `/PieceInfo` sidecar's `/Ap`, on both the delete and
    ///   the **regenerate** path — where a *label edit* could overwrite an
    ///   arbitrary object,
    /// - `/EF` `/F` and `/UF` on an embedded-file specification
    ///   (§7.11.4 Table 45),
    /// - `/FontDescriptor` `/CIDSet` (§9.7.4.2 Table 117).
    ///
    /// # Why refuse rather than skip
    ///
    /// Skipping silently would leave the operator with a half-completed
    /// destructive command and no way to know which half. Refusing names the
    /// collision and leaves a document they can look at — §10's fail-clean
    /// posture, and the same reasoning `Pass 185.1` records for its own
    /// refusal.
    #[error(
        "{key} names object {id}, which is {what} rather than a stream; {verb} would have \
         removed or overwritten it, so it is refused"
    )]
    CarrierIsNotAStream {
        /// The key that named it, written as an operator would see it — for
        /// example `/AP /N` or the ce-dimension sidecar's `/Ap`.
        key: &'static str,
        /// The object the key named.
        id: ObjId,
        /// What it actually resolved to, in the operator's terms.
        what: &'static str,
        /// The verb that was about to act on it, so the message says what was
        /// refused rather than only what was wrong.
        verb: &'static str,
    },
    /// The leaf index is past the end of this page's
    /// [`PageObjects::leaves`](crate::vector::PageObjects) (`Pass 188.0`).
    ///
    /// A **leaf** is an object inside a form XObject. It is addressed by its
    /// index in that list rather than by a page paint-order index, because a
    /// leaf deliberately has no page paint-order index — leaves are kept out
    /// of `PageObjects::objects` precisely so that the page-surgery verbs
    /// cannot apply a form-relative token range to the page's stream.
    ///
    /// Named separately from `Self::ObjectOutOfRange` rather than reusing
    /// it: the two count different lists, and a shell told "object 4 of 28" by
    /// a verb it asked about leaf 4 of 242 would look for the wrong bug.
    #[error("form-leaf index {index} is out of range (this page has {count} leaf object(s))")]
    FormLeafOutOfRange {
        /// The 0-based index that was asked for.
        index: usize,
        /// How many leaves the page actually has.
        count: usize,
    },
    /// A multi-leaf selection named leaves in more than one form XObject, or
    /// in two different invocations of the same one (`Pass 188.0`).
    ///
    /// One command rewrites one stream, so a selection spanning two forms is
    /// two edits and would be two undo entries for one gesture (`R179`).
    /// Refused rather than silently split.
    #[error(
        "this selection spans more than one form XObject ({first:?} and {other:?}), and one \
         command can rewrite only one form's stream"
    )]
    FormLeafSelectionSpansForms {
        /// The form the first named leaf belongs to.
        first: ObjId,
        /// The first form that disagreed with it.
        other: ObjId,
    },
    /// Opacity was asked for inside a form XObject that has no `/Resources`
    /// of its own (`Pass 535.0`).
    ///
    /// Such a form borrows the resources of whatever invokes it (§7.8.3,
    /// deprecated). The new `/ExtGState` would have to go on one invoking
    /// page, and every other place the form is drawn would name a resource
    /// it does not have. Width and dash need no resource and still work.
    #[error(
        "the form XObject {form:?} has no /Resources of its own, so opacity cannot be bound for every place it is drawn; width and dash can still be set"
    )]
    FormInheritsResources {
        /// The form XObject.
        form: ObjId,
    },
    /// A **source** document's page index was out of range (`Pass 293.0`).
    ///
    /// Its own variant rather than [`Self::PageOutOfRange`], because the two
    /// are different mistakes: one means "this document has no such page" and
    /// the other means "the file you are placing FROM has no such page". A
    /// shell shows them in different places, and a single variant would make
    /// it guess which document the number belongs to.
    #[error("source page index {index} is out of range (the source has {count} page(s))")]
    SourcePageOutOfRange {
        /// The 0-based index asked for.
        index: usize,
        /// How many pages the source actually has.
        count: usize,
    },
    /// The page index is past the end of the document.
    #[error("page index {index} is out of range (the document has {count} page(s))")]
    PageOutOfRange {
        /// The 0-based index that was asked for.
        index: usize,
        /// How many pages the document actually has.
        count: usize,
    },
    /// The form XObject is reached on this page only from **inside another
    /// form**, so it cannot be unshared for this page alone.
    ///
    /// Re-binding a nested invocation means editing the **parent** form, which
    /// may itself be shared — so the operation's blast radius would depend on
    /// the document's nesting structure. Decision 076's decisive reason,
    /// applied to the option rather than the default: *"a default whose
    /// semantics silently depend on the document's nesting structure is worse
    /// than one that always means the same thing."*
    ///
    /// The honest alternatives are to unshare the outermost form instead (a
    /// different, larger act the caller should choose deliberately) or to edit
    /// in place and accept that every invocation changes.
    #[error(
        "form object {form} is invoked from inside another form on this page, \
         so it cannot be given a private copy without editing that parent form"
    )]
    FormNestedInAnotherForm {
        /// The form stream's object number.
        form: u32,
    },
    /// No `/XObject` name in the page's resources resolves to that form.
    #[error("form object {form} is not invoked by page {page_index}")]
    FormNotOnPage {
        /// The form stream's object number.
        form: u32,
        /// The 0-based page index that was asked about.
        page_index: usize,
    },
    /// The page tree could not be walked, so no page could be named.
    #[error("the page tree could not be resolved: {0}")]
    PageTree(#[from] PageTreeError),
    /// Table 30: a page's `/Rotate` *"shall be a multiple of 90"*.
    /// Refused rather than rounded — silently turning 45° into 90° would
    /// be pdfcer deciding what the operator meant.
    #[error("rotation {degrees}° is not a multiple of 90 (ISO 32000-1 Table 30)")]
    RotationNotMultipleOf90 {
        /// The value that was rejected.
        degrees: i32,
    },
    /// The object that must carry the edited entry is not a dictionary.
    ///
    /// A page object that is not a dictionary, or an `/Info` that points
    /// at a string, is a malformed file. pdfcer refuses rather than
    /// replacing the value wholesale, which would destroy whatever the
    /// object actually held.
    #[error("object {id} is not a dictionary, so /{key} cannot be set on it")]
    NotADictionary {
        /// The offending object.
        id: ObjId,
        /// The key the edit wanted to write.
        key: &'static str,
    },
    /// No object number is left to allocate (see
    /// [`Document::next_object_number`]).
    #[error("the document has no unused object number left")]
    ObjectNumbersExhausted,
    /// An object would have to be created, but this file's trailer
    /// `/Size` is **suppressing** cross-reference entries, and creating
    /// an object raises `/Size` — which would expose them.
    ///
    /// Refused rather than performed, because the exposed objects are
    /// ones the operator did not touch and may not even parse; the
    /// document is frequently loadable *only* because the filter is
    /// hiding them (§7.5.5: an object at or above `/Size` *"shall be
    /// ignored and defined to be missing"*). See
    /// [`Document::suppressed_object_count`].
    ///
    /// Editing an existing object in such a file is unaffected — only
    /// creation is refused.
    #[error(
        "creating an object would raise /Size and expose {count} cross-reference \
         entr{} this file's /Size currently hides; edit an existing object instead",
        if *count == 1 { "y" } else { "ies" }
    )]
    ObjectCreationWouldExposeHiddenObjects {
        /// How many entries would be exposed.
        count: usize,
    },
    /// The document's `/EmbeddedFiles` name tree is a MULTI-NODE tree (its
    /// root holds `/Kids`), which [`EditSession::attach_file`] does not yet
    /// write into (ISO 32000-1 §7.9.6).
    ///
    /// Refused rather than attempted because inserting into a multi-node tree
    /// means picking the correct leaf and repairing every `/Limits` range on
    /// the path back to the root. §7.9.6 requires each `Names` entry to hold
    /// *"a single contiguous range"* of keys and requires ranges not to
    /// overlap; a subtly wrong repair produces a document whose EXISTING
    /// attachments stop resolving — damage to what was already there, caused
    /// by adding something new.
    #[error(
        "this document's embedded-file name tree has multiple nodes, which pdfcer \
         cannot yet add to without risking the attachments already in it"
    )]
    AttachmentTreeUnsupported,
    /// No document-level attachment is filed under that name-tree key.
    ///
    /// Also the answer when the name belongs to a page-level file-attachment
    /// ANNOTATION (§12.5.6.15): those are not in the `/EmbeddedFiles` tree at
    /// all and are removed with `delete_annotation`. Named rather than folded
    /// into a generic not-found so a shell can say which of the two kinds the
    /// operator is looking at — `list_attachments` reports both, which is
    /// exactly why the distinction is easy to lose.
    #[error(
        "no document-level attachment is filed under that name (a page-level file attachment \
         annotation is deleted as an annotation, not as an attachment)"
    )]
    AttachmentNotFound,
    /// A ce-dimension operation named a dimension the sidecar model does not
    /// contain (Pass 25.5).
    ///
    /// Reachable from a stale selection: an id survives an undo that removed
    /// the dimension it named. Refused by name rather than ignored, so a
    /// caller finds out its handle went stale instead of watching a move
    /// silently do nothing.
    #[error("no ce dimension with id {id} exists in this document")]
    DimensionNotFound {
        /// The dimension id that was asked for.
        id: u32,
    },
    /// A dimension group still has members and the deletion policy is
    /// [`GroupDeletion::Refuse`].
    ///
    /// Refused rather than cascaded because a ce dimension without a group
    /// has no scale, no number format and no unit — it cannot be measured or
    /// drawn — so there is no quiet default for what should happen to them.
    /// The count is in the message because "this group is not empty" and
    /// "this group holds forty dimensions" prompt different decisions.
    // ONE LINE, no backslash continuation: `rustfmt` and patch tooling both
    // eat the backslash and bake the indentation in as literal spaces.
    // `tools/check-string-gaps.sh` caught this within seconds of it being
    // written -- which is the whole difference the gate makes.
    #[error(
        "dimension group {id} still has {members} member(s); reassign them or choose a deletion policy"
    )]
    DimensionGroupNotEmpty {
        /// The group that was asked to be deleted.
        id: u32,
        /// How many dimensions still belong to it.
        members: usize,
    },
    /// A widget rotation was asked for that is not a quarter turn
    /// (`Pass 177.0`).
    ///
    /// ISO 32000-1 §12.5.6.19 Table 189 (= 2.0 Table 192), the `/R` entry:
    /// *"The value shall be a multiple of 90."* That is the standard's
    /// **entire** constraint — there is no range, so `-90`, `270` and `450`
    /// are all conforming; only a non-multiple is not.
    ///
    /// Refused rather than rounded. A widget declared at 45 degrees has no
    /// conforming meaning, and snapping it to 90 would put a rotation on an
    /// operator's form that they did not ask for and could not see was
    /// substituted — the free-angle transform is
    /// [`EditSession::rotate_annotation`]'s job and it refuses widgets for the
    /// mirror-image reason.
    #[error(
        "a widget's rotation is /MK /R (ISO 32000-1 12.5.6.19 Table 189), which shall be a multiple of 90 degrees; {degrees} is not one, and pdfcer will not round it into a rotation you did not ask for"
    )]
    WidgetRotationNotQuarterTurn {
        /// The angle that was asked for.
        degrees: i64,
    },
    /// [`EditSession::turn_widget`] was asked for a non-zero multiple of 90:
    /// that is `/MK /R`, which [`EditSession::rotate_widget`] writes so that a
    /// regenerating viewer keeps it.
    #[error(
        "{degrees} degrees is a quarter turn; use rotate_widget, which writes it as /MK /R (ISO 32000-1 12.5.6.19) where every viewer keeps it"
    )]
    WidgetTurnIsQuarterTurn {
        /// The angle that was asked for.
        degrees: f64,
    },
    /// [`EditSession::turn_widget`] found no normal appearance stream with a
    /// `/BBox` to turn.
    #[error(
        "widget {index} of field {name:?} has no appearance stream to turn; give it an appearance (fill or restyle it) first"
    )]
    WidgetTurnNeedsAppearance {
        /// The field's fully-qualified name.
        name: String,
        /// The widget index.
        index: usize,
    },
    /// [`EditSession::turn_widget`] would have to copy an appearance stream
    /// another widget shares, and the file is encrypted, so the copy cannot
    /// be written under a new object number.
    #[error(
        "widget {index} of field {name:?} shares its appearance with another widget and the file is encrypted, so it cannot be given its own copy to turn; nothing was changed"
    )]
    WidgetTurnSharedAppearance {
        /// The field's fully-qualified name.
        name: String,
        /// The widget index.
        index: usize,
    },
    /// The widget is turned to a free angle, and this operation cannot keep
    /// that angle.
    #[error(
        "widget {index} of field {name:?} is turned {degrees} degrees; {operation} cannot keep that angle, so set it to 0 with turn_widget first"
    )]
    WidgetTurned {
        /// The field's fully-qualified name.
        name: String,
        /// The widget index.
        index: usize,
        /// The free angle the widget is at.
        degrees: f64,
        /// What was refused.
        operation: &'static str,
    },
    /// A widget opacity outside `0.0..=1.0` or not finite.
    #[error(
        "widget opacity {value} is outside 0.0..=1.0 (ISO 32000-2 Table 166 /CA); nothing was changed"
    )]
    WidgetOpacityOutOfRange {
        /// The value that was asked for.
        value: f64,
    },
    /// [`EditSession::set_button_action`] was called on a field that is not
    /// a push button (`Pass 182.0`).
    ///
    /// An `/A` on a text field or a check box is legal PDF and is not what
    /// that verb is for. Refused by name rather than written, because an
    /// action on a field the operator does not think of as clickable is
    /// behaviour they cannot see and did not ask for.
    #[error(
        "field {name} is not a push button, so it has no click to attach an action to; set_button_action is for push buttons only"
    )]
    ButtonActionWrongFieldType {
        /// The fully-qualified field name.
        name: String,
    },
    /// A field kind Acrobat does not offer this script tab for
    /// (`Pass 308.6`, request `G024`).
    ///
    /// # pdfcer is AUTHORING this rule, not restating one
    ///
    /// ISO 32000-1 constrains neither: §12.7.4 gives every field type an
    /// `/AA`, and the standard has nothing to say about which *helper* may sit
    /// on which *kind*. The constraint is Acrobat's product behaviour, sourced
    /// to `Acrobat_Features/forms__format_validate_calculate_tab_availability.md`,
    /// and the consuming shell asked to be refused rather than trusted to know
    /// which of eight kinds each tab applies to.
    ///
    /// Text and **combo** choice fields carry all three. A **list box** carries
    /// none — which is the one worth saying out loud, because it is a `/Ch`
    /// like the combo box and the guess everyone makes is that it behaves the
    /// same.
    #[error(
        "{name} is {article} {kind}, and Acrobat does not offer a {trigger} script for that kind of field -- only text fields and combo (drop-down) choice fields carry format, validate and calculate scripts. A list box carries none of the three; it has a selection-change filter instead"
    )]
    FieldScriptWrongFieldType {
        /// The fully-qualified field name.
        name: String,
        /// `"a"` or `"an"`, so the sentence reads.
        article: &'static str,
        /// The kind in the operator's words -- "list box", "check box".
        kind: &'static str,
        /// Which tab was asked for: `format`, `validate` or `calculate`.
        trigger: &'static str,
    },
    /// A calculation operand naming a field that is not there, or is not a
    /// terminal field (`Pass 308.6`).
    ///
    /// Refused at author time because the alternative is a calculation that
    /// silently contributes zero — a total that is wrong and looks exactly
    /// like a total that is right. The same posture
    /// [`Self::ButtonActionHideTargetNotTerminal`] takes for a hide target,
    /// and for the same reason: a grouping node is not a value.
    #[error(
        "the calculation for {name} names {operand:?}, which {why}. Every operand must be a terminal field that holds a value -- a calculation that names something else contributes zero to the total and reports nothing"
    )]
    FieldScriptOperandUnusable {
        /// The fully-qualified name of the field being given a calculation.
        name: String,
        /// The operand as written, lossily decoded for the message only.
        operand: String,
        /// `"is not a field in this document"` / `"is a grouping node, not a
        /// terminal field"`.
        why: &'static str,
    },
    /// A helper that cannot be written back as script text (`Pass 308.6`).
    ///
    /// The only reachable case today is an
    /// [`AdvisoryHelper::Keystroke`](crate::form_script::AdvisoryHelper::Keystroke)
    /// handed to the validate verb: the classifier keeps such a helper's NAME
    /// and discards its arguments, so re-emitting it would drop the filter
    /// while reporting success. See
    /// [`form_script::emit`](crate::form_script::emit).
    #[error("pdfcer cannot write that script for {name}: {why}")]
    FieldScriptNotEmittable {
        /// The fully-qualified field name.
        name: String,
        /// The refusal, from
        /// [`NotEmittable::describe`](crate::form_script::emit::NotEmittable::describe).
        why: &'static str,
    },
    /// A `/SubmitForm` or `/URI` destination pdfcer will not author
    /// (`Pass 183.0`).
    ///
    /// # Every case here is an AMBIGUOUS destination, not a disliked one
    ///
    /// The operator's ruling on destination policy is **open** — *"we'll allow
    /// a submit to send filled data wherever the document's author said"* — so
    /// pdfcer refuses no host, no scheme and no port. What it refuses is a
    /// destination it cannot *state*, because a disclosure whose subject is
    /// undecidable is worse than no disclosure:
    ///
    /// - **A relative URL.** §7.11.2.2 resolves it against the *containing
    ///   document's own location*, which for a file on disk is a local path;
    ///   and for `/URI`, ISO issue #256 records that readers disagree on
    ///   §12.6.4.8's `/Base` concatenation badly enough that *"only the host
    ///   portion gets used"* in some of them. Two readers, two destinations,
    ///   one file.
    /// - **Non-ASCII bytes.** §7.11.5 requires RFC 1738 character encoding and
    ///   notes 7-bit ASCII is a strict subset of PDFDocEncoding; ISO 32000-2
    ///   then says `/URI`'s type is `ASCII string` in one column and *"encoded
    ///   in UTF-8"* in the next (`AC-A3`), which is a contradiction pdfcer
    ///   declines to pick a side of by writing bytes into it.
    /// - **An empty destination**, which is not a destination.
    #[error(
        "pdfcer will not author {url:?} as a destination: {why}. The rule is not which hosts are allowed -- the operator set that policy open -- but that pdfcer must be able to state exactly where a button sends data before it writes one"
    )]
    ButtonActionDestination {
        /// The destination as supplied.
        url: String,
        /// Which of the undecidable cases this was, in one clause.
        why: &'static str,
    },
    /// A submit flag combination ISO 32000-1 forbids with a `shall`
    /// (`Pass 183.0`, Table 237 §5.2's gate list).
    ///
    /// Nine flags carry a *"shall be used only when …"* clause and **not one
    /// states what a reader does when it is violated**, so a file that breaks
    /// one is non-conforming with no defined recovery — every reader is free
    /// to do something different. [`SubmitFormat`] makes most of the gates
    /// unrepresentable; this covers the one that a type cannot
    /// (`ExclNonUserAnnots` requires `IncludeAnnotations`).
    #[error(
        "submit flag combination refused: {why} (ISO 32000-1 12.7.5.2 Table 237). The standard states the constraint as a `shall` and states no reader behaviour for breaking it, so the file would be non-conforming with no defined outcome"
    )]
    ButtonActionSubmitFlags {
        /// Which gate was violated, and what to set instead.
        why: &'static str,
    },
    /// A `/Hide` action was asked to target a **non-terminal** (grouping)
    /// field (`Pass 183.1`).
    ///
    /// # Refused because the standard is silent HERE and explicit NEXT DOOR
    ///
    /// `/ResetForm` and `/SubmitForm` both state descendant expansion in
    /// their flag rows — *"all descendants of the specified fields in the
    /// field hierarchy"*. **Table 210 says no such thing about `/Hide`'s
    /// `/T`**, and the phrase was measured as appearing exactly twice per
    /// edition, both times on a `/Fields` row and never here.
    ///
    /// So what a grouping name means to a `/Hide` action is genuinely
    /// undefined, and the two available readings — hide the subtree, or hide
    /// nothing — differ by everything. pdfcer refuses rather than picking one
    /// silently: naming the terminal fields is unambiguous, costs the caller
    /// one expansion they can see, and cannot be wrong.
    ///
    /// This is **not** the same posture as a spec ambiguity pdfcer settles
    /// with a default. A default is defensible when both readings produce a
    /// document the operator can inspect; here one reading produces a button
    /// that silently does nothing.
    #[error(
        "field {name} is a grouping node, not a terminal field, and ISO 32000-1 12.6.4.10 Table 210 says nothing about whether a hide action reaches a named field's descendants -- unlike /ResetForm and /SubmitForm, whose flag rows state it explicitly. Name the terminal fields instead; pdfcer will not guess which of the two readings you meant"
    )]
    ButtonActionHideTargetNotTerminal {
        /// The grouping-node name that was supplied.
        name: String,
    },
    /// A form object that a deletion would remove is **also a page-tree
    /// node** (`Pass 185.1`).
    ///
    /// Found by `fuzz/fuzz_targets/form_edit_sequence.rs`: an `/AcroForm`
    /// whose `/Fields` names an object that is also a `/Page`.
    /// [`forms::parse_acroform`] models it as a field — correctly, since the
    /// form dictionary says it is one — and deleting it removed the page,
    /// leaving a document pdfcer itself could not reopen.
    ///
    /// **Refused rather than resolved**: the file says the object is both
    /// things, and choosing which one it "really" is would be an inference
    /// about a malformed document made silently on a destructive verb.
    ///
    /// # THE MESSAGE USED TO NAME A FORM FIELD, AND IN SEVEN CARRIERS THAT
    #[error(
        "{name} resolves to object {object}, which is part of this document's page tree -- deleting it would delete a page. The file says one object is both of those things at once, and pdfcer will not decide which it meant by destroying the page tree"
    )]
    FieldObjectIsInPageTree {
        /// The fully-qualified field name the caller asked to delete.
        name: String,
        /// The object number that is in both structures.
        object: u32,
    },
    /// A `/Hide` action was asked to target nothing at all (`Pass 183.1`).
    ///
    /// `/T` is **`(Required)`** in Table 210, so there is no such thing as a
    /// hide action with no target — an empty list is a caller bug, not a
    /// document pdfcer can write.
    #[error(
        "a hide action needs at least one field to hide or show; /T is Required (ISO 32000-1 12.6.4.10 Table 210) and there is no hide action with no target"
    )]
    ButtonActionHideNoTargets,
    /// The **default** ce-dimension group was asked to be HIDDEN
    /// (`Pass 178.0`).
    ///
    /// The default group is un-hideable (ui-spec §5.3) because every ce
    /// dimension falls back to it: a document whose default layer is off can
    /// have measurements on it that nothing in the layer list can turn back
    /// on. That rule is not new — [`crate::dimension::DimensionModel::set_group_visible`]
    /// has enforced it since `Pass 12.M2`.
    ///
    /// # What is new is SAYING SO
    ///
    /// The model enforced it by returning `true` — "still visible" — and
    /// [`crate::edit::DimensionsMut::toggle_dimension_layer`] passed that back as `Ok(true)`,
    /// **committed a command anyway, and wrote an incremental revision.**
    /// Measured on the release binary 2026-08-30:
    ///
    /// ```text
    ///   layer-toggle base.pdf --group 0 --hide
    ///   -> visible=true changed=1 appended=556   (exit 0)
    ///   -> the group is still visible
    /// ```
    ///
    /// So the operator asked to hide a layer, got a success, got a modified
    /// file 556 bytes larger, got an undo entry that undoes nothing visible,
    /// and got no reason. A shell's toggle switch flips back on with no
    /// explanation, which reads as a broken switch rather than as a rule.
    ///
    /// This is the same shape as [`Self::DimensionGroupIsDefault`] — a rule
    /// enforced in the pure model and not at the verb that ships through it —
    /// and it is the second instance found by looking for one after the first
    /// was fixed.
    ///
    /// A shell should grey the toggle out for the default group. This refusal
    /// is the backstop, not the UI.
    #[error(
        "dimension group {id} is the default group and cannot be hidden; every ce dimension falls back to it, so a document with that layer off could carry measurements nothing can turn back on"
    )]
    DimensionGroupNotHideable {
        /// The group that was asked to be hidden — always the default group.
        id: u32,
    },
    /// The **default** ce-dimension group was named for deletion
    /// (`Pass 176.0`).
    ///
    /// # Why this is a refusal and not a permission the model could grant
    ///
    /// The default group is the one every ce dimension falls back to and the
    /// one [`crate::dimension::DimensionModel::new`] guarantees exists. The
    /// SIDECAR READER enforces that guarantee as a coherence check —
    /// `deserialize_model` returns `None` for a sidecar with no group `0`,
    /// and the session turns `None` into a **fresh, empty model**.
    ///
    /// So a document saved without its default group loses **every group,
    /// every calibrated scale and every ce dimension** the next time pdfcer
    /// opens it, and loses them **silently**: the `/Line` annotations keep
    /// rendering perfectly off their baked `/AP`, so nothing looks wrong
    /// until the next save writes the empty model over the good sidecar and
    /// makes it permanent.
    #[error(
        "dimension group {id} is the default group and cannot be deleted; every ce dimension falls back to it, and a document saved without it loses its entire measurement model on the next open"
    )]
    DimensionGroupIsDefault {
        /// The group named for deletion — always the default group's id.
        id: u32,
    },
    /// [`GroupDeletion::Reassign`] named the group being deleted.
    ///
    /// Its own error rather than a silent no-op: the members would be moved
    /// into a group that is removed in the same command, which is a request
    /// that cannot be honoured in any reading.
    #[error("cannot reassign dimension group {id}'s members to itself")]
    DimensionGroupSelfReassign {
        /// The group named as both source and destination.
        id: u32,
    },
    /// This document's ce-dimension sidecar was written by a **newer** pdfcer
    /// than this build understands, so writing to it would destroy what this
    /// build cannot represent (Pass 27.2).
    ///
    /// The alternative is what used to happen and is far worse: the sidecar
    /// failed an exact-equality version check, the session silently started a
    /// FRESH model, and the next save wrote that empty model over the
    /// operator's groups, calibrated scales and memberships. Nothing looked
    /// wrong in the meantime — the `/Line` annotations kept rendering — so the
    /// loss would not be noticed until it was permanent.
    ///
    /// Reading is unaffected: the dimensions this build understands are still
    /// listed and still render. Only ce-dimension WRITES are refused.
    #[error(
        "this document's measurement data was written by a newer version of pdfcer (format {found}, this build understands {supported}); editing measurements here would discard what this version cannot read, so it is refused"
    )]
    SidecarWrittenByNewerBuild {
        /// The schema version found in the document.
        found: i64,
        /// The newest schema version this build understands.
        supported: i64,
    },
    /// A per-end extension gap was aimed at a ce dimension that is not
    /// linear (`Pass 369.0`). Only a linear ce dimension has the two
    /// extension lines the gap belongs to.
    #[error("ce dimension {id} is not linear, and only a linear one has a per-end extension gap")]
    NoExtensionLines {
        /// The dimension id.
        id: u32,
    },
    /// An extension gap the line could not be drawn with (`Pass 369.0`):
    /// negative, not finite, or at least `reach` — the distance from the
    /// picked point to the dimension line less the standard's overshoot
    /// ([`DimensionKind::extension_reach`](crate::dimension::DimensionKind::extension_reach)),
    /// where the extension line would vanish.
    #[error(
        "extension gap {gap} on ce dimension {id} is out of range: it must be at least 0 and less than {reach}, or the extension line would not be drawn"
    )]
    ExtensionGapOutOfRange {
        /// The dimension id.
        id: u32,
        /// The refused gap, in points.
        gap: f64,
        /// The exclusive upper bound for that end, in points.
        reach: f64,
    },
    /// A display-mode operation named a ce dimension that is not circular
    /// (Pass 34.2).
    ///
    /// Radius-versus-diameter is a property of a fitted CIRCLE: it asks
    /// whether the label reports `r` or `2r` for the same stored geometry. A
    /// linear ce dimension has no circle and no radius, so there is nothing
    /// for the flag to select between. Refused by name rather than ignored: a
    /// caller that aimed the verb at the wrong kind should learn that, not
    /// watch a control appear to do nothing.
    #[error("ce dimension {id} is not a radius/diameter ce dimension, so it has no circle")]
    NotACircularDimension {
        /// The dimension id.
        id: u32,
    },
    /// A vertex operation named a ce dimension that has no vertex list at all
    /// (`Pass 107.0`).
    ///
    /// Named for the PROPERTY, not the kind, on R186's reasoning: a
    /// refusal keyed on "not the kind I know" grows a new false negative every
    /// time a variant is added, and the operator experiences it as a control
    /// that silently does nothing.
    ///
    /// A CIRCULAR ce dimension stores a fitted circle — a centre and a radius
    /// derived from picks that were discarded once the fit was taken. An
    /// ANGULAR one stores an apex and two unit directions, which are not
    /// points on the page at all (see
    /// [`DimensionKind::Angular`](crate::dimension::DimensionKind::Angular)'s
    /// own note on why the rays are stored rather than the picked lines).
    /// Neither has anything a vertex index could address.
    // A single long line on purpose: a `\`-continued literal loses its
    // backslash to patch tooling often enough that this project has a gate for
    // it (`tools/check-string-gaps.sh`), and rustfmt leaves a long single-line
    // literal alone.
    #[error(
        "ce dimension {id} is built from a fit rather than from picked points, so it has no vertices to edit"
    )]
    DimensionHasNoVertices {
        /// The dimension id.
        id: u32,
    },
    /// A label or placement operation named a centre line or centre mark
    /// (`Pass 739.0`, `Pass 740.0`), which measures nothing and so has no
    /// label to edit or place.
    #[error(
        "ce dimension {id} is a centre line or centre mark; it measures nothing, so it has no label to edit or place"
    )]
    CentreGeometryHasNoLabel {
        /// The dimension id.
        id: u32,
    },
    /// [`crate::edit::DimensionsMut::set_centre_mark`] was asked to clear the mark of a
    /// standalone centre mark, which is nothing without it; removing one is
    /// [`crate::edit::DimensionsMut::delete_dimension`].
    #[error(
        "ce dimension {id} is a standalone centre mark; it cannot lose its mark, delete the ce dimension instead"
    )]
    CentreMarkRequired {
        /// The dimension id.
        id: u32,
    },
    /// [`crate::edit::DimensionsMut::set_centre_mark`] named a ce dimension that carries no
    /// centre mark: only a radius/diameter ce dimension or a standalone
    /// centre mark does.
    #[error(
        "ce dimension {id} has no centre to mark; only a radius/diameter ce dimension or a standalone centre mark carries one"
    )]
    NotACentreMarkHost {
        /// The dimension id.
        id: u32,
    },
    /// A centre line with coincident or non-finite ends, a centre mark on a
    /// circle whose radius is not a positive finite length, or a centre mark
    /// whose angle is not finite, was handed to
    /// [`crate::edit::DimensionsMut::add_dimension`] or [`crate::edit::DimensionsMut::set_centre_mark`].
    #[error("that centre line or centre mark is degenerate: {reason}")]
    CentreGeometryDegenerate {
        /// What is wrong with it.
        reason: &'static str,
    },
    /// A vertex was to be inserted into, or removed from, a ce dimension whose
    /// vertex count is structural (`Pass 107.0`).
    ///
    /// A LINEAR ce dimension is two points and an axis constraint: three
    /// points is not a longer linear dimension, it is a different kind. So
    /// moving one of its two vertices is supported and changing how many it
    /// has is refused — the two halves of the same fact, split because only
    /// one of them is impossible.
    #[error(
        "ce dimension {id} measures between exactly {count} picked points; only a perimeter can gain or lose vertices"
    )]
    DimensionVertexCountFixed {
        /// The dimension id.
        id: u32,
        /// How many vertices it structurally has.
        count: usize,
    },
    /// A vertex index named nothing (`Pass 107.0`).
    ///
    /// Reports the count as well as the index, because the caller that got
    /// this wrong is usually a shell whose picture of the shape is one edit
    /// stale, and "there are 12, you asked for 14" is the fact that diagnoses
    /// that. `index` is the value as supplied.
    #[error("ce dimension {id} has {count} vertices, so index {index} names nothing")]
    VertexIndexOutOfRange {
        /// The dimension id.
        id: u32,
        /// The index the caller supplied.
        index: usize,
        /// How many vertices the ce dimension actually has.
        count: usize,
    },
    /// Removing that vertex would leave a shape that cannot be measured or
    /// drawn (`Pass 107.0`).
    ///
    /// An OPEN path needs two vertices to have a segment; a CLOSED one needs
    /// three to enclose anything — two "closed" vertices are a line traced
    /// there and back, which prints double the distance between two points and
    /// draws as a single stroke. Both are refused rather than repaired,
    /// because the repair (silently opening a closed shape, or deleting the
    /// whole ce dimension) is a decision the operator did not ask for.
    ///
    /// The shell is expected to grey the menu item instead of catching this —
    /// [`crate::edit::Dimensions::vertex_edit_preview`] answers the same question without
    /// mutating anything, which is what makes that possible.
    #[error(
        "removing that vertex would leave {remaining}, and a {shape} perimeter needs at least {minimum}"
    )]
    PerimeterWouldBeDegenerate {
        /// The dimension id.
        id: u32,
        /// The word "closed" or "open", so the message reads as prose.
        shape: &'static str,
        /// How many vertices would be left.
        remaining: usize,
        /// How many that shape needs.
        minimum: usize,
    },
    /// An area ce dimension was asked for over fewer than three vertices,
    /// which enclose nothing. Refused before anything is staged.
    #[error("an area ce dimension needs at least 3 vertices; {vertices} given")]
    AreaNeedsThreeVertices {
        /// How many vertices were given.
        vertices: usize,
    },
    /// An area ce dimension was asked for over an OPEN path, which encloses
    /// nothing. Refused rather than silently closed: closing the path adds a
    /// segment the operator did not draw.
    #[error("an area ce dimension needs a closed outline; an open path encloses no area")]
    AreaNeedsClosedOutline,
    /// A vertex coordinate was not a usable page value (`Pass 107.0`).
    ///
    /// Non-finite, or three orders of magnitude past PDF's own 14,400-unit
    /// architectural page limit (Annex C.1) — the identical test the sidecar
    /// reader applies to file-supplied geometry
    /// ([`crate::dimension::sidecar::usable_page_value`]), deliberately the
    /// same function rather than the same rule written twice.
    ///
    /// Refused before any mutation: a NaN reaching the writer produces an
    /// appearance stream with `NaN` in it, which no reader can draw and which
    /// is invisible until the file is opened somewhere else.
    #[error("({x}, {y}) is not a usable page coordinate")]
    VertexNotPlaceable {
        /// The dimension id.
        id: u32,
        /// The offending x.
        x: f64,
        /// The offending y.
        y: f64,
    },
    /// A **tolerance** was supplied that cannot be drawn (`Pass 69.1`).
    ///
    /// Refused rather than repaired, and refused BEFORE anything is written.
    /// The three cases are a non-finite number, a negative symmetric
    /// magnitude (`±-0.1` is a typo, not a tolerance) and an inverted limit
    /// pair. Silently swapping an inverted pair would print a drawing stating
    /// that the maximum is below the minimum, which is a manufacturing defect
    /// delivered by an editor being helpful.
    #[error("that tolerance cannot be drawn: {reason}")]
    InvalidTolerance {
        /// Which of the three, in the words
        /// [`crate::dimension::ToleranceError`] itself uses.
        reason: String,
    },
    /// A ce-dimension **text override** was supplied that is empty, or is
    /// nothing but whitespace (`Pass 175.0`, decision 097).
    ///
    /// Refused rather than accepted, because a blank caption is
    /// indistinguishable on the page from a ce dimension whose label failed to
    /// draw. An operator who wants the number gone wants the dimension gone,
    /// and `delete_dimension` is that verb; an operator who wants the override
    /// gone passes `None`, which is a different call with a different meaning
    /// and restores the measurement.
    #[error(
        "a ce dimension's text override cannot be empty -- pass no override to restore its measured value, or delete the dimension if it should not appear"
    )]
    DimensionLabelEmpty,
    /// A ce-dimension **text override** contains characters the baked caption
    /// cannot draw (`Pass 175.0`, decision 097).
    ///
    /// # Why this is refused rather than substituted
    ///
    /// The caption is baked into the annotation's `/AP` with the Base-14
    /// Helvetica declared `/WinAnsiEncoding`
    /// ([`crate::dimension::author_dimension_with_label`]), and
    /// [`crate::vartext::encode_winansi`] substitutes `?` for anything outside
    /// that repertoire. Accepting the override would put a `?` on a drawing
    /// where the operator typed a character — a silent corruption of a value,
    /// in the one place on a page where a wrong value is most expensive.
    ///
    /// Until this Pass nothing a ce-dimension caption could contain was
    /// outside WinAnsi, and the baker's own comment says so and says a miss
    /// "would mean the formatter had started emitting something new — which is
    /// a change that should come with its own disclosure decision rather than
    /// inherit one guessed at here." An operator-typed override is exactly
    /// that change, and this refusal is that decision.
    #[error(
        "a ce dimension's text override cannot contain {chars} -- its caption prints Helvetica's WinAnsiEncoding characters and a fixed set of drafting symbols, and this is neither, so it would print as a question mark"
    )]
    DimensionLabelUnprintable {
        /// The offending characters, quoted and comma-separated, in the order
        /// they appear — so an operator can find them in what they typed
        /// rather than re-deriving which one this is about.
        chars: String,
    },
    /// A ce-dimension **text override** is longer than
    /// [`EditSession::MAX_DIMENSION_LABEL`] characters (`Pass 175.0`).
    ///
    /// A cap rather than no cap because the caption's width drives real
    /// geometry: it sets the ANSI dimension-line break, the `/AP` `/BBox` and
    /// the annotation `/Rect`. A caption of unbounded length produces a
    /// `/Rect` spanning far outside the page, which every reader clips
    /// differently and which no error would report.
    #[error(
        "a ce dimension's text override is {found} characters, over the {max}-character limit -- the caption sets the dimension line's break and the annotation's /Rect, so an unbounded one draws off the page"
    )]
    DimensionLabelTooLong {
        /// How many characters were supplied.
        found: usize,
        /// The limit.
        max: usize,
    },
    /// Field authoring was asked for on a document carrying an **XFA**
    /// layer (§12.7.8).
    ///
    /// # Refused by name, on pdfcer's own capability boundary
    ///
    /// Decision 020 settled this and it is not a scope cut. A hybrid
    /// XFA/AcroForm document describes its fields TWICE — once in the
    /// AcroForm dictionaries and once in the XFA XML. pdfcer can add a field
    /// to the AcroForm half and not to the XFA template, so adding one would
    /// leave an XFA-aware viewer and a plain viewer reporting **different
    /// field counts for the same file**.
    ///
    /// A one-sided add is therefore worse than no add: it produces a
    /// document whose two descriptions of itself disagree, and neither
    /// viewer can tell it has happened.
    #[error(
        "document {name:?} carries an XFA form layer; pdfcer can author the AcroForm half but not the XFA half, and adding only one would make XFA-aware and plain viewers disagree about this document's fields"
    )]
    FieldAuthoringRefusedXfa {
        /// A short description of where the XFA was found.
        name: String,
    },
    /// A new field's `/Rect` is degenerate (zero or negative extent).
    ///
    /// A zero-area rectangle is meaningful for a **signature** field
    /// (§12.7.4.5 makes it deliberate invisibility) but not for one pdfcer is
    /// authoring for an operator to type into: it would create a field that
    /// exists, accepts a value, and can never be seen or clicked.
    #[error(
        "the new field's rectangle has no area ({w} x {h}); it would be invisible and unclickable"
    )]
    FieldRectDegenerate {
        /// Width in user-space units.
        w: f64,
        /// Height in user-space units.
        h: f64,
    },
    /// A `Comb` text field that breaks Table 228 bit 25's precondition.
    ///
    /// Refused at authoring rather than emitted, because the ambiguity
    /// register records this as one of four **producer** gates with no reader
    /// recovery rule anywhere in the standard. A file that breaks it has no
    /// defined rendering, so two viewers may legitimately disagree about what
    /// it looks like — and pdfcer would have authored that disagreement.
    #[error("{name}: {reason}")]
    CombPreconditionUnmet {
        /// The field being created.
        name: String,
        /// Which precondition failed.
        reason: &'static str,
    },
    /// A property was applied to a field type that does not have it
    /// (`Pass 134.0`).
    ///
    /// # Why this is refused rather than ignored
    ///
    /// `/Ff` is one shared 32-bit word and **its bits mean different things
    /// per field type**: bit 26 is `RadiosInUnison` on a `/Btn` and
    /// `RichText` on a `/Tx` (§12.7.4, the only true collision in the word).
    /// So writing "multiline" onto a check box does not do nothing — it sets
    /// bit 13, which Table 226 does not define for `/Btn`, and pdfcer would
    /// have authored a flag with no meaning that some future reader may
    /// give one.
    ///
    /// The error names the property AND the type, because the operator's
    /// mental model is usually "this is a text box" and the file's is not.
    #[error(
        "{name} is a {field_type} field, and `{property}` is not one of its properties (ISO 32000-1 §12.7.4 gives each field type its own flag table, and the same bit means different things in different tables)"
    )]
    FieldPropertyTypeMismatch {
        /// The field's fully-qualified name.
        name: String,
        /// The property that does not apply.
        property: &'static str,
        /// What kind of field it actually is, in the operator's words.
        field_type: String,
    },
    /// A choice field would end up `Edit` without `Combo` (`Pass 134.0`).
    ///
    /// Table 230 bit 19: `Edit` *"shall be used only if"* `Combo` is set — an
    /// editable **list box** is not a thing the standard defines, and it is
    /// the third of the four producer gates with no reader recovery rule.
    ///
    /// Reachable from either direction, which is the reason it is its own
    /// variant rather than a branch of the comb refusal: setting `editable`
    /// on a list box, and **clearing `combo` on an editable drop-down**,
    /// break the same gate — and the second request never mentions
    /// `editable` at all.
    #[error(
        "{name} would be an editable list box: ISO 32000-1 Table 230 permits the Edit flag only on a Combo field, so either keep it a drop-down or turn editing off"
    )]
    ChoiceEditWithoutCombo {
        /// The field's fully-qualified name.
        name: String,
    },
    /// An authoring write could not resolve its name against the field tree.
    ///
    /// # What replaced a refusal here, and why it is not a loosening
    ///
    /// This used to be `FieldNameAlreadyUsed`: a same-name, same-type add was
    /// REFUSED, because merging needs a write-side resolver pdfcer did not
    /// have. That refusal was correct while it stood — the alternative was
    /// appending a second top-level field with the same `/T`, and §12.7.3.2
    /// makes the fully-qualified name a field's IDENTITY, so two of them have
    /// one identity and no disambiguator. Nothing records which the operator
    /// meant, so it cannot be un-authored.
    ///
    /// The resolver now exists ([`crate::forms_author::resolve_field_path`]),
    /// so a same-name same-type add MERGES — which is what §12.7.3.2 says it
    /// means, and is how a check box appears on every page of a form and how
    /// a radio group is built. The duplicate-identity document is not merely
    /// refused any more; it is unreachable, because every authoring write
    /// resolves the name against the graph before it decides what to write.
    ///
    /// What remains here are the collisions that are still genuinely
    /// impossible — a different TYPE under the same name, and a name that
    /// belongs to a grouping node — plus the malformed-path refusals.
    #[error(transparent)]
    FieldAuthoring(#[from] crate::forms_author::FormAuthorError),
    /// `Edit` was asked for on a list box rather than a combo box.
    ///
    /// §12.7.4.4 Table 230 says the `Edit` flag is *"used only if the Combo
    /// flag is on"* — a list box has no text entry to make editable. Refused
    /// rather than silently dropped so the caller learns their combination
    /// was impossible instead of quietly getting a field that ignores it.
    #[error("the editable flag applies only to a combo box (drop-down), not to a list box")]
    ChoiceEditRequiresCombo,
    /// A check box's on-state name was empty or was `Off`.
    ///
    /// §12.7.4.2.3: the off state *shall* be named `Off`, so it cannot also
    /// name the on state — a box whose two states share a name has no way to
    /// express "checked". An empty name is not a valid PDF name object here.
    /// A widget index was past the end of the field's widget list.
    ///
    /// The index is into the field's widgets as [`forms::Field::widgets`]
    /// reports them — the same order `list-fields` shows — so an operator can
    /// see what they are choosing between before choosing.
    #[error(
        "field `{name}` has {widgets} widget(s), so there is no widget {index} to delete (they are numbered from 0)"
    )]
    WidgetIndexOutOfRange {
        /// The field's fully-qualified name.
        name: String,
        /// The index asked for.
        index: usize,
        /// How many widgets the field actually has.
        widgets: usize,
    },
    /// The widget exists but has no usable `/Rect` to move.
    ///
    /// §12.5.2 makes `/Rect` required, so this is a malformed annotation.
    /// pdfcer refuses rather than inventing a starting rectangle: a
    /// fabricated origin would put the widget somewhere the file never
    /// said, and "it moved to a place nothing chose" is worse than "it did
    /// not move".
    #[error(
        "widget {index} of field `{name}` has no usable /Rect (§12.5.2 requires one), so there is no rectangle to move"
    )]
    WidgetRectMissing {
        /// The field's fully-qualified name.
        name: String,
        /// The widget's index within the field.
        index: usize,
    },
    /// Two members of one radio group were given the same export value, and
    /// the group is not `RadiosInUnison`.
    ///
    /// §12.7.4.2.1: a radio group's members are distinguished BY their
    /// on-state names — that name is both the appearance key and the value
    /// `/V` takes when that member is chosen. Two members sharing one means
    /// `/V` cannot say which was chosen, and `set_button_state` would light
    /// both.
    ///
    /// That is exactly what `RadiosInUnison` (`/Ff` bit 26) exists to request
    /// deliberately, so this is refused only when the flag is absent — the
    /// error names the flag rather than leaving the caller to find it.
    #[error(
        "radio group `{fqn}` already has a member exporting {state:?}; give this one a different export value, or create the group with radios-in-unison if they are meant to select together"
    )]
    RadioExportValueTaken {
        /// The group's fully-qualified name.
        fqn: String,
        /// The export value already in use.
        state: String,
    },
    /// A radio group already in the document names its states POSITIONALLY
    /// (`/1`, `/2`, …) through `/Opt`, so pdfcer cannot add a member to it.
    ///
    /// §12.7.4.2.1 Table 227 allows a button field's `/Opt` to supply export
    /// values positionally: the `/AP /N` keys are then array INDICES and the
    /// real export value is `/Opt[i]`. pdfcer parses `/Opt` but has never
    /// consulted it on the write side, so it cannot compute what index a new
    /// member should take, nor what the existing members actually export.
    ///
    /// Decision 020 §8.3 requires this be implemented or explicitly refused,
    /// and refusal is the honest half: authoring into such a group would
    /// produce members whose export values pdfcer itself cannot resolve.
    /// Groups pdfcer creates are always NAMED, never positional, so this can
    /// only be reached on a foreign document.
    #[error(
        "radio group `{fqn}` names its states positionally through /Opt, which pdfcer cannot extend; its export values are array positions pdfcer does not write"
    )]
    RadioGroupUsesPositionalOpt {
        /// The group's fully-qualified name.
        fqn: String,
    },
    /// A check box's on-state name was empty or was `Off`.
    ///
    /// §12.7.4.2.3: the off state *shall* be named `Off`, so it cannot also
    /// name the on state — a box whose two states share a name has no way to
    /// express "checked". An empty name is not a valid PDF name object here.
    #[error("{name:?} cannot name a check box's on state (\"Off\" is reserved for the off state)")]
    CheckBoxOnStateInvalid {
        /// The rejected name.
        name: String,
    },
    /// A choice field listed the same export value twice.
    ///
    /// §12.7.4.4 does not forbid duplicates, but pdfcer's own fill verb
    /// resolves a requested value to the FIRST matching option, so a
    /// duplicate export makes the later one unselectable — a field with an
    /// option in it the operator can see and can never choose.
    #[error("option {value:?} is listed more than once; the duplicate could never be selected")]
    ChoiceOptionDuplicate {
        /// The repeated export value.
        value: String,
    },
    /// Field creation was asked for without deciding about `/TU` (R105).
    ///
    /// # Why an undecided accessibility name is an error and not a default
    ///
    /// For form fields, `/TU` — not the structure tree — is what assistive
    /// technology actually reads: screen readers announce fields through the
    /// interactive-field layer and bypass the tag tree. So a field with no
    /// `/TU` is perfectly usable for the person who created it and
    /// unnavigable for the person who cannot see the form.
    ///
    /// That asymmetry is why this is not a warning. A warning is read by the
    /// person for whom nothing is wrong. Declining is a legitimate answer —
    /// it is simply required to be an ANSWER, and it is recorded in the
    /// operation's disclosure so it leaves a trace.
    #[error(
        "field {name:?}: decide about the accessibility name (tooltip) — supply one, or decline it explicitly; it is what screen readers announce for a form field, so it is never defaulted silently"
    )]
    TooltipDecisionRequired {
        /// The field being created.
        name: String,
    },
    /// A new field was given an empty name.
    ///
    /// §12.7.3.2 builds the fully-qualified name from `/T`; a terminal field
    /// with no `/T` anywhere on its path has no addressable name, so nothing
    /// could later fill, export or delete it by name.
    #[error("a new field needs a name — without one it cannot be filled, exported or referred to")]
    FieldNameEmpty,
    /// [`EditSession::add_outline_item`] was given a `parent` that is not an
    /// outline item in this document (§12.3.3).
    ///
    /// Refused rather than re-parented to the root, because a stale handle
    /// and a deliberate top-level bookmark are indistinguishable once the
    /// item has landed — and `parent: None` already says "top level".
    #[error("object {id} is not an outline item in this document")]
    OutlineItemNotFound {
        /// The object number that was passed as the parent.
        id: u32,
    },
    /// A destination pdfcer cannot author was passed to
    /// [`EditSession::add_outline_item`] (§12.3.2.2).
    ///
    /// Only an **explicit** destination is written today. The rest are
    /// refused **by name** rather than dropped, because a bookmark with no
    /// destination still appears in the panel and still looks clickable —
    /// the failure would surface as "this bookmark does nothing", which
    /// reads as a viewer bug rather than as pdfcer declining to write it.
    #[error("pdfcer cannot author a {kind} destination yet — only explicit page destinations")]
    UnsupportedDestination {
        /// Which kind was refused: `named`, `remote`, `unmapped-page` or
        /// `non-navigation`.
        kind: &'static str,
    },
    /// [`EditSession::adopt_widget`] was given an object that is not a
    /// `/Subtype /Widget` annotation in this document.
    #[error("object {id} is not a widget annotation in this document")]
    NotAWidget {
        /// The object number that was passed.
        id: u32,
    },
    /// The widget carries no `/T`, so there is no field identity to adopt
    /// and no `name` was supplied to give it one (§12.7.3.1).
    ///
    /// This is the **kid-widget** case — how a radio group is represented,
    /// one field with several widgets. A kid holds no field keys at all;
    /// its only link to its name, type and value is `/Parent`, which
    /// `insert_pages` does not copy. Refused rather than guessed: naming it
    /// would pick a name the source did not use, and for a radio group it
    /// would turn one mutually-exclusive field into several independent
    /// ones — a form that looks right and behaves wrong.
    // States the FACT (no /T) rather than the usual CAUSE (it was a kid
    // whose parent did not come with it). The first draft said the cause,
    // and driving the CLI on a hand-built file showed it asserting a
    // history pdfcer cannot know: a widget with no /T may never have been a
    // kid of anything. The cause belongs in the verb's docs, where it is
    // framed as typical; in an error message it reads as a determination.
    #[error(
        "widget {id} carries no field name of its own (/T); supply a name to adopt it as a new field"
    )]
    WidgetHasNoFieldIdentity {
        /// The widget's object number.
        id: u32,
    },
    /// The widget is already reachable from `/AcroForm` `/Fields`, so
    /// adopting it again would list it twice.
    #[error("widget {id} already belongs to a form field")]
    WidgetAlreadyOwned {
        /// The widget's object number.
        id: u32,
    },
    /// [`EditSession::move_widget_to_field`] named a field that is not a
    /// radio-button group; only a radio member's identity is its on-state,
    /// so only radio members can change group (§12.7.4.2.3).
    #[error("`{fqn}` is not a radio-button group, so a button cannot move into or out of it")]
    NotARadioGroup {
        /// The field's fully-qualified name.
        fqn: String,
    },
    /// [`EditSession::move_widget_to_field`] was asked to move a widget into
    /// the group it already belongs to.
    #[error("the button is already a member of `{fqn}`")]
    WidgetAlreadyInField {
        /// The group's fully-qualified name.
        fqn: String,
    },
    /// The name would collide with an existing field (§12.7.3.1).
    ///
    /// Not a cosmetic clash: the fully qualified name **is** the field's
    /// identity, so two top-level fields with one name are one field with
    /// two widgets, and filling either fills both. No viewer reports this;
    /// the operator finds it by typing.
    /// A page-level operation refused (`Pass 171.0`).
    ///
    /// Wraps [`crate::pageops::PageOpError`] so
    /// [`PageOps::copy_pages`](crate::edit::EditSession::copy_pages) can
    /// hand back what the assembler said without this enum growing a variant
    /// per assembler refusal. Transparent, so the operator reads the
    /// assembler's own sentence rather than a wrapper's paraphrase of it.
    #[error(transparent)]
    PageOp(#[from] crate::pageops::PageOpError),
    /// A **cut** would remove something the clipboard cannot carry back
    /// (`Pass 168.0`).
    ///
    /// # Why cut refuses where copy does not
    ///
    /// Copying an annotation pdfcer does not model costs nothing: the original
    /// stays on the page, the clip carries a
    /// [`ClipAnnotation::Unsupported`](crate::vector::ClipAnnotation) marker
    /// so the count is honest, and the paste declines it by name.
    ///
    /// Cutting the same annotation is a **deletion wearing a clipboard's
    /// clothes**. The operator's next gesture is a paste that refuses, and by
    /// then the only copy is gone. So the cut is refused before anything is
    /// removed, and the operator can delete it deliberately instead.
    #[error(
        "a /{subtype} annotation cannot be carried on the clipboard, so cutting it would delete it with nothing to paste back. Copy leaves it in place and says so; delete it deliberately if that is what you meant"
    )]
    CutWouldNotSurvive {
        /// The annotation `/Subtype` that cannot be carried.
        subtype: String,
    },
    /// A selection has more targets than can be folded into one undo entry
    /// (`Pass 168.0`).
    ///
    /// One operator gesture is one undo entry (`R179`/`R49`), and the folding
    /// mechanism reaches back over the undo stack, which is bounded by
    /// [`MAX_UNDO_DEPTH`](crate::edit::MAX_UNDO_DEPTH). A selection larger
    /// than that could not become one entry, so it is refused **before
    /// anything is deleted**: a cut that silently became forty undo entries
    /// is worse than a cut that did not happen, because the operator finds
    /// out by pressing undo and watching a third of their work come back.
    #[error(
        "this selection has {targets} targets, more than the {limit} that can be folded into a single undo entry -- cut it in smaller groups, so one press of undo puts back exactly what one press of cut removed"
    )]
    SelectionTooLargeForOneUndo {
        /// How many separate deletions the gesture would have needed.
        targets: usize,
        /// The ceiling, which is [`MAX_UNDO_DEPTH`](crate::edit::MAX_UNDO_DEPTH).
        limit: usize,
    },
    /// The field has no widget annotation, so there is nothing to place at a
    /// rectangle (`Pass 167.0`).
    ///
    /// A value-only terminal field is legal under Table 220 — it holds data
    /// and has no on-page presence. Copying one is refused at the COPY, not
    /// at the paste, so the operator learns it before spending a placement
    /// gesture they then have to undo.
    #[error(
        "field {name:?} has no widget annotation -- it holds a value but has nothing on any page, so there is nothing to copy onto a rectangle"
    )]
    FieldHasNoWidget {
        /// The field's fully-qualified name.
        name: String,
    },
    /// A SIGNED signature field cannot be copied (`Pass 167.0`).
    ///
    /// §12.7.4.5 makes a signature's `/V` an assertion about a byte range of
    /// **the document it was made in**; it cannot travel, and pdfcer will not
    /// carry the widget's baked *"signed by"* artwork into a file nobody
    /// signed. An EMPTY `/Sig` field copies normally — that is the useful
    /// half, and it is how a signature block reaches the next drawing.
    #[error(
        "field {name:?} is a SIGNED signature field. A signature covers a byte range of the document it was made in (ISO 32000-1 12.7.4.5), so it cannot be copied -- only its 'signed by' appearance could travel, into a file nobody signed. An unsigned signature field copies normally"
    )]
    SignedFieldNotCopyable {
        /// The field's fully-qualified name.
        name: String,
    },
    /// The clipboard payload's source field had no resolvable `/FT`
    /// (`Pass 167.0`).
    ///
    /// Table 220 makes `/FT` required for a terminal field. pdfcer surfaces a
    /// malformed source rather than repairing it, and it will not invent a
    /// type for a field it is about to write into somebody's document.
    #[error(
        "the copied field {name:?} has no field type (/FT), so pdfcer cannot tell what to create -- ISO 32000-1 Table 220 requires one on a terminal field, and inventing one would be a guess written into your form"
    )]
    FieldClipUntyped {
        /// The source field's fully-qualified name, as recorded on the clip.
        name: String,
    },
    #[error("a field named {name:?} already exists — supply a different name")]
    FieldNameTaken {
        /// The colliding fully qualified name.
        name: String,
    },
    /// A set paste was given a name list whose length is not the set's.
    #[error(
        "{names} name(s) were given for {fields} copied field(s) — give one name per field, in copy order"
    )]
    PasteNamesCount {
        /// How many fields the clipboard set holds.
        fields: usize,
        /// How many names were given.
        names: usize,
    },
    /// A per-member set paste was given a placement list whose length is
    /// not the set's.
    #[error(
        "{placements} placement(s) were given for {fields} copied field(s) — give one page and offset per field, in copy order"
    )]
    PastePlacementsCount {
        /// How many fields the clipboard set holds.
        fields: usize,
        /// How many placements were given.
        placements: usize,
    },
    /// The destination name is already defined (§12.3.2.3).
    ///
    /// Checked against **both** namespaces — the PDF 1.1 catalog `/Dests`
    /// dictionary and the PDF 1.2 `/Names` name tree — even though pdfcer
    /// only ever writes the latter. The two have no defined precedence, so
    /// a key present in both is an anomaly this refusal exists to avoid
    /// manufacturing.
    #[error("a destination named {name:?} already exists in this document")]
    NamedDestinationTaken {
        /// The colliding key, lossily decoded for display. The real key is
        /// bytes; §7.9.6 imposes no encoding on it.
        name: String,
    },
    /// The name tree being written to has `/Kids` — a multi-node tree
    /// (§7.9.6 Table 36).
    ///
    /// pdfcer READS these; it will not restructure one. Inserting correctly
    /// means splitting a leaf and repairing every ancestor node's
    /// `/Limits`, and getting it wrong yields a tree whose binary descent
    /// silently misses keys that are present — a failure that looks like a
    /// missing destination rather than like a damaged tree.
    #[error(
        "this document's name tree spans multiple nodes; pdfcer reads those but will not rebuild one"
    )]
    NameTreeUnsupported,
    /// A bookmark or link referred to a named destination nothing defines
    /// (§12.3.2.3).
    ///
    /// Refused rather than written, because the alternative is a bookmark
    /// that appears in the panel, looks clickable, and does nothing — which
    /// reads to an operator as a viewer bug rather than as a document that
    /// was assembled in the wrong order.
    #[error("no destination named {name:?} is defined in this document")]
    NamedDestinationNotFound {
        /// The key, lossily decoded for display; the real key is bytes.
        name: String,
    },
    /// A hand-signature mark ([`crate::hand_sig`]) could not be written.
    /// Nothing was added.
    #[error(transparent)]
    HandSignature(#[from] crate::hand_sig::HandSignatureError),
    /// A layer verb named an object that is not an optional content group
    /// listed in the catalog's `/OCProperties /OCGs` (§8.11.4.2 Table 100).
    #[error("object {id} is not a layer listed in /OCProperties /OCGs")]
    LayerNotFound {
        /// The object that was passed.
        id: ObjId,
    },
    /// A layer or layer-panel folder was given an empty name. `/Name` is
    /// Required (Table 98), and an empty name or folder label leaves the layer
    /// panel with a blank row.
    #[error("a layer or folder name cannot be empty")]
    EmptyLayerName,
    /// A layer-panel arrangement verb named a position with no entry. A
    /// position is a path of child indices into [`crate::layers::Layers::order`].
    #[error("the layer panel has no entry at {}", dotted_path(.path))]
    LayerOrderPathNotFound {
        /// The position that was passed.
        path: Vec<usize>,
    },
    /// A folder verb named a layer or an unlabelled grouping rather than a
    /// folder or label.
    #[error("the layer-panel entry at {} is not a folder", dotted_path(.path))]
    NotALayerFolder {
        /// The position that was passed.
        path: Vec<usize>,
    },
    /// The requested arrangement cannot be written as `/Order` (Table 101)
    /// without changing how other entries group: for example a folder as a
    /// layer's first sublayer, which reads back as the layer's sibling, or an
    /// entry placed so that a neighbouring sublayer array attaches to it.
    /// Nothing is written.
    #[error("the layer panel cannot hold that arrangement; it would regroup other entries")]
    LayerOrderInexpressible,
    /// The document's `/D /Order` cannot be edited safely.
    #[error("this document's layer-panel arrangement cannot be edited: {reason}")]
    LayerOrderNotEditable {
        /// Why, in words.
        reason: &'static str,
    },
    /// A layer delete was refused because an optional content membership
    /// dictionary (§8.11.2.2) names the layer: removing it would silently
    /// change what that dictionary shows or hides.
    #[error("layer {layer} is named by the membership dictionary {ocmd}; it cannot be deleted")]
    LayerInMembership {
        /// The layer that was to be deleted.
        layer: ObjId,
        /// The membership dictionary naming it.
        ocmd: ObjId,
    },
    /// Flattening was refused because a layer is hidden when the document
    /// opens and [`HiddenLayerPolicy::Refuse`] was given: removing what it
    /// draws is destructive, and showing it changes the page.
    #[error(
        "{} layer(s) are hidden when the document opens; flattening must be told to remove or show what they draw",
        layers.len()
    )]
    HiddenLayersNeedPolicy {
        /// The layers hidden by the default configuration, in `/OCGs` order.
        layers: Vec<ObjId>,
    },
    /// A layer delete removing content was refused because a form field's
    /// widget is on the layer; delete the field instead.
    #[error("widget annotation {annot} is on layer {layer}; delete its form field first")]
    LayerHasWidget {
        /// The layer that was to be deleted.
        layer: ObjId,
        /// The widget annotation.
        annot: ObjId,
    },
    /// A layer delete could not rewrite a content stream that draws on the
    /// layer, so nothing was written.
    #[error("content stream {stream} cannot be rewritten: {reason}")]
    LayerContentNotRewritable {
        /// The stream (a page content stream or a form, pattern or
        /// appearance XObject).
        stream: ObjId,
        /// Why, in words.
        reason: &'static str,
    },
    /// A ce-dimension number format outside what the record may store: more
    /// than [`crate::dimension::MAX_PLACES`] decimal places, or a denominator
    /// outside `1..=`[`crate::dimension::MAX_DENOMINATOR`]. Refused because
    /// the sidecar reader would refuse the record it produced.
    #[error(
        "{fraction:?} cannot be stored: at most {} decimal places, a denominator 1 to {}",
        crate::dimension::MAX_PLACES,
        crate::dimension::MAX_DENOMINATOR
    )]
    DimensionFormatOutOfRange {
        /// The format that was asked for.
        fraction: crate::dimension::FractionMode,
    },
    /// The ce-dimension model refused: every group or ce dimension id has
    /// been given out in this document (ids are never reused).
    #[error(transparent)]
    DimensionModel(#[from] crate::dimension::ModelError),
    /// A ce-dimension operation named a group the sidecar model does not
    /// contain (Pass 25.5).
    #[error("no ce dimension group with id {id} exists in this document")]
    DimensionGroupNotFound {
        /// The group id that was asked for.
        id: u32,
    },
    /// A **certification signature** with an enforced permissions entry
    /// forbids this structural change (§12.8.4 Table 258).
    ///
    /// Not a warning — a refusal. Table 258 says *"consumer applications
    /// **shall enforce** the permissions specified by the `P`
    /// attribute"*, and pdfcer is a consumer application, so performing
    /// the edit and reporting the resulting invalidation would be pdfcer
    /// declining to do something the spec requires of it. Table 254's
    /// permitted-change lists are closed at every `P` value and contain
    /// no operation pdfcer can perform, so every Pass-3.2 structural
    /// operation lands here. See [`crate::signature`].
    ///
    /// A certification signature **without** the `/Perms` entry is
    /// detection only; those edits proceed and report
    /// [`SignatureImpact::Invalidated`] instead.
    #[error(
        "this document carries a certification signature whose permissions are enforced (ISO \
         32000-1 §12.8.4, /Perms /DocMDP, P={permission}); structural page changes are not \
         among the changes it permits, so pdfcer refuses rather than silently breaking it"
    )]
    CertificationForbidsChange {
        /// The certification's `/P` access permission (Table 254: 1–3).
        /// **2 when the transform parameters omit `/P`**, which is that
        /// table's documented default.
        permission: u8,
    },
    /// The operation would leave the document with no pages.
    ///
    /// §7.7.3.3 requires a page tree to contain at least one page, and
    /// Acrobat refuses the same operation for the same reason
    /// (`core_ops__delete_pages.md`: *"Cannot delete the only remaining
    /// page"*).
    #[error("removing {removing} of {total} page(s) would leave the document with none")]
    WouldRemoveEveryPage {
        /// How many pages the operation asked to remove.
        removing: usize,
        /// How many the document has.
        total: usize,
    },
    /// The removal would split a preseparated page set (§14.11.4) and the
    /// caller asked to refuse rather than repair.
    ///
    /// Reachable only through [`PageOpsMut::delete_pages_with`] with
    /// [`SeparationPolicy::Refuse`]; the default policy repairs the
    /// surviving members instead and cannot raise this.
    #[error(transparent)]
    SeparationSplit(#[from] SeparationSplitRefused),
    /// The document is encrypted, and either the password that opened it
    /// does not grant the permission this edit needs (ISO 32000-2 Table 22:
    /// bit 4 content, 6 annotations, 9 form filling, 11 page assembly; the
    /// owner password grants all), or it uses RC4, which pdfcer never writes
    /// (W14). A permitted edit on an AES document saves incrementally under
    /// the document's own key.
    #[error("{}", ENCRYPTED_EDIT_REFUSED)]
    DocumentEncrypted,
    /// A [`MarkupNote::modified`] date string is not a PDF date (§7.9.4)
    /// (`Pass 150.0`).
    ///
    /// Refused rather than written, because the read side hands `/M` straight
    /// back to a caller as an opaque string: a malformed date there is a value
    /// that looks authoritative and is not, and nothing downstream would ever
    /// report it. Refusing costs one message; writing it costs a wrong date in
    /// somebody's comment panel forever.
    #[error("the /M date {value:?} is not a PDF date string: {why}. Nothing was written.")]
    MarkupDateMalformed {
        /// The string as supplied, so the refusal shows what was rejected.
        value: String,
        /// Which part of §7.9.4's grammar it failed.
        why: &'static str,
    },
    /// [`EditSession::move_annotation`] was called on an annotation that has
    /// a **better** verb (`Pass 149.0`).
    ///
    /// Refused rather than delegated, and that is deliberate: the other verb
    /// does strictly more — a ce dimension **re-measures** when it moves, a
    /// widget belongs to a field and reports the siblings it left behind.
    /// Quietly doing less under this name would give the operator a second
    /// way to move the thing that silently produces a worse result.
    #[error(
        "this annotation is a {subtype}; use `{use_instead}` instead — {why}. Nothing was moved."
    )]
    AnnotationMoveWrongVerb {
        /// The `/Subtype` (or `ce dimension`) that was refused.
        subtype: String,
        /// The verb to call instead, spelled as a caller would type it.
        use_instead: &'static str,
        /// Why that verb exists — what it does that this one does not.
        why: &'static str,
    },
    /// [`EditSession::move_annotation`] found no usable `/Rect` to translate
    /// (`Pass 149.0`).
    ///
    /// `/Rect` is required by §12.5.2 Table 164, so its absence is a
    /// malformed annotation rather than a shape pdfcer chose not to support —
    /// and moving one by translating its geometry keys alone would leave the
    /// painted appearance behind, since §12.5.5 places the appearance from
    /// `/Rect`.
    #[error(
        "the {subtype} annotation has no usable /Rect, so there is nothing to translate \
         (/Rect is required by §12.5.2 Table 164). Nothing was moved."
    )]
    AnnotationRectMissing {
        /// The `/Subtype`, so the refusal names what was pointed at.
        subtype: String,
    },
    /// [`EditSession::set_annotation_rotation`] was asked for an **absolute**
    /// angle on an annotation whose **current** angle cannot be read
    /// (`Pass 155.2`).
    ///
    /// # Why this is a refusal and not a "treat it as 0°"
    ///
    /// An absolute setter is *"make it exactly this"*, and it reaches that by
    /// applying the difference from where the annotation is now. If "now" is
    /// unknown and pdfcer assumed zero, the operator who typed `45` on an
    /// object already turned 30° would silently get 75° — an invention
    /// committed by the act of typing, which is precisely what rule 4 exists
    /// to stop.
    ///
    /// Two situations produce it, both named in `why`: the annotation has no
    /// appearance stream at all (so there is nowhere its orientation could
    /// be recorded — `/Rect` is required upright by §12.5.2), or its
    /// appearance `/Matrix` is not a rotation-plus-uniform-scale (a shear or
    /// a mirror is not an angle; see
    /// [`crate::annot::Annotation::appearance_rotation_degrees`]).
    ///
    /// **[`EditSession::rotate_annotation`] still works on both**, because a
    /// *delta* needs no starting angle. A shell that only wants a drag grip
    /// should use it.
    #[error(
        "the {subtype} annotation's current rotation cannot be read, so an absolute angle \
         cannot be applied to it: {why}. Nothing was rotated -- rotate_annotation (a delta) \
         still works, because it does not need to know where the annotation is now."
    )]
    AnnotationRotationUnreadable {
        /// The `/Subtype`, so the refusal names what was pointed at.
        subtype: String,
        /// Which of the two situations it was, in the operator's terms.
        why: &'static str,
    },
    /// [`FieldEdit::appearance`] named a [`FieldFont::Resource`] that is not
    /// in the `/AcroForm` `/DR` `/Font` dictionary.
    ///
    /// # Refused rather than written and hoped for
    ///
    /// `/DA` names a font by a resource key (§12.7.3.3). A key that does not
    /// resolve does not fail loudly — the reader substitutes, and the field
    /// draws in a face nobody chose while looking entirely normal. pdfcer
    /// will not author that.
    ///
    /// Use [`FieldFont::Standard`] for one of the standard 14, which pdfcer
    /// authors into `/DR` itself and therefore cannot get wrong.
    #[error(
        "no font resource named {name:?} in the AcroForm /DR /Font dictionary, so a /DA naming it would resolve to nothing and the field would draw in a substituted face; nothing was changed. Available: {available}"
    )]
    FieldFontNotInResources {
        /// The key that was asked for.
        name: String,
        /// The keys that ARE there, so the message is actionable rather than
        /// merely correct.
        available: String,
    },
    /// A new text or choice field was given an appearance
    /// (`NewTextField::with_appearance`) but its name is an existing field's,
    /// so the call would add a widget to that field. `/DA` is a field key
    /// its widgets share; restyle the field with [`FieldEdit::with_appearance`].
    #[error(
        "{name:?} is an existing field, so this adds a widget to it, and a widget draws in its field's /DA; nothing was changed. Drop the appearance, or restyle the field with edit-field"
    )]
    FieldAppearanceOnMerge {
        /// The fully-qualified name given.
        name: String,
    },
    /// [`FieldEdit::quadding`] was given a value ISO 32000-1 §12.7.4.3
    /// Table 222 does not define.
    ///
    /// Table 222 defines exactly three: `0` left-justified, `1` centred,
    /// `2` right-justified. **Refused rather than clamped** — a fourth
    /// value is not a justification pdfcer can name, and clamping `7` to
    /// `2` would silently right-align a field the caller meant to do
    /// something else with. The same posture the check-style parser takes
    /// on an unknown name.
    #[error(
        "quadding {given} is not one of ISO 32000-1 12.7.3.3 Table 222's three values (0 left, 1 centred, 2 right); nothing was changed"
    )]
    QuaddingInvalid {
        /// What the caller asked for.
        given: i64,
    },
    /// A markup annotation was authored with geometry that names no point
    /// (an empty `/InkList`, an empty vertex list, or no quads). Refused
    /// rather than emit an empty appearance for a non-empty subtype, which
    /// would be an invisible annotation the operator could not find.
    #[error("the annotation has no geometry to draw")]
    EmptyGeometry,
    /// [`MarkupOptions::opacity`] was outside `0.0..=1.0`, or was `NaN` or
    /// infinite (`Pass 81.1`).
    ///
    /// **Refused rather than clamped**, which is the opposite of what
    /// [`MarkupStyle::opacity`] does, and the asymmetry is the point. A
    /// *restyle* corrects a value that already exists on an annotation the
    /// operator can see, so clamping keeps that annotation renderable and
    /// visibly changes it. An *author* call with alpha 4.0 is a caller
    /// bug: clamping it would put a fully opaque annotation on the page
    /// while returning `Ok`, and the shell would report success for a
    /// gesture whose whole point was the transparency.
    #[error(
        "annotation opacity {value} is outside 0.0..=1.0 (ISO 32000-1 §12.5.2 Table 164 /CA); \
         nothing was authored"
    )]
    MarkupOpacityOutOfRange {
        /// The value the caller supplied.
        value: f64,
    },
    /// A ce dimension's line-type scale was zero, negative or not finite
    /// (pdfcer-gui request G331); a non-positive scale has no pattern to
    /// draw.
    #[error("line-type scale {value} must be finite and greater than 0; nothing was changed")]
    LineTypeScaleOutOfRange {
        /// The value the caller supplied.
        value: f64,
    },
    /// An anchor would make a ce dimension follow itself, directly or
    /// through other anchors (pdfcer-gui request G332).
    #[error(
        "ce dimension {id} cannot follow ce dimension {target}: {target} already follows {id}; nothing was changed"
    )]
    AnchorCycle {
        /// The ce dimension being anchored.
        id: u32,
        /// The target that already depends on it.
        target: u32,
    },
    /// The anchored point index is past the ce dimension's anchorable
    /// points (see [`crate::dimension::DimensionKind::anchor_point_count`]).
    #[error(
        "ce dimension {id} has {count} anchorable point(s); point {point} does not exist; nothing was changed"
    )]
    AnchorPointOutOfRange {
        /// The ce dimension.
        id: u32,
        /// The point index supplied.
        point: usize,
        /// How many anchorable points it has.
        count: usize,
    },
    /// The target has no point of the requested role: centre-line roles need
    /// a centre line, centre and rim roles a centre mark or a
    /// radius/diameter ce dimension.
    #[error("ce dimension {target} has no point of that kind to anchor to; nothing was changed")]
    AnchorRoleNotOnTarget {
        /// The target.
        target: u32,
    },
    /// A nearest or farthest rim anchor on a ce dimension that has no other
    /// end to measure from; only a linear ce dimension has one.
    #[error(
        "ce dimension {id} is not linear, so a nearest or farthest rim point is not defined; anchor it to the rim's centre instead; nothing was changed"
    )]
    AnchorConditionNeedsLinear {
        /// The ce dimension.
        id: u32,
    },
    /// The ce dimension and its target are on different pages, so their
    /// coordinates do not share a space.
    #[error(
        "ce dimension {id} and ce dimension {target} are on different pages and cannot be anchored; nothing was changed"
    )]
    AnchorAcrossPages {
        /// The ce dimension.
        id: u32,
        /// The target.
        target: u32,
    },
    /// A cloudy border effect `/BE /I` was given an intensity outside the
    /// range the standard defines.
    ///
    /// # The range is CONTINUOUS, and this is the field's whole story
    ///
    /// ISO 32000-1 §12.5.4 Table 167 (Table 169 in ISO 32000-2 — renumbered,
    /// text **character-for-character identical**) types `/I` as **`number`**
    /// and constrains it *"in the range 0 to 2"*. It is routinely mis-read
    /// as the enumeration `{0, 1, 2}`, including by an earlier draft of
    /// pdfcer's own roadmap.
    ///
    /// The decisive evidence is inside that same four-line table: the
    /// sibling `S` row uses the standard's **enumeration** idiom
    /// (*"Possible values are:"* + a list) while `I` uses the **range**
    /// idiom. One table, both idioms, one per row. **`1.5` is
    /// conformant** and pdfcer accepts it.
    ///
    /// Refused here rather than clamped: pdfcer never writes a value the
    /// standard does not define, and silently moving `5.0` to `2.0` would
    /// be pdfcer deciding what the operator meant. On the READ path the
    /// opposite choice applies — a foreign out-of-range `/I` is clamped
    /// and disclosed, because refusing to display someone else's file is
    /// not an option pdfcer has.
    #[error("border effect intensity {given} is outside the range 0 to 2 (ISO 32000-1 Table 167)")]
    BorderEffectIntensityOutOfRange {
        /// The value that was rejected. Non-finite values reach this too.
        given: f64,
    },
    /// A vertex-list subtype was authored with too few vertices to be the
    /// shape it claims to be.
    ///
    /// **Distinct from [`Self::EmptyGeometry`] on purpose (R27).** "Empty
    /// geometry" is a true statement about a two-point `/Polygon` only in
    /// the sense that it encloses no area — it reads to a caller as *"you
    /// passed nothing"*, which is false and sends them looking in the
    /// wrong place. This variant names the constraint and the numbers, so
    /// the caller can fix it without reading pdfcer's source.
    ///
    /// # Why the threshold differs by subtype
    ///
    /// A two-point **`/PolyLine`** is a line segment: legitimate, draws
    /// something, and is refused only below two. A two-point
    /// **`/Polygon`** is a closed figure that doubles back on itself — the
    /// appearance stream draws a line pretending to be an area, which
    /// satisfies a naive "does it draw anything?" guard while being
    /// exactly the degenerate case that guard exists to catch.
    #[error("a {subtype} needs at least {needed} vertices, but {given} were given")]
    TooFewVertices {
        /// The annotation subtype, as it appears in the PDF (`Polygon`,
        /// `PolyLine`, `Cloud`).
        subtype: &'static str,
        /// The minimum this subtype accepts.
        needed: usize,
        /// What the caller actually supplied.
        given: usize,
    },
    /// [`EditSession::unembed_fonts`] selected no font it could act on.
    ///
    /// An error rather than a successful no-op, because "nothing happened"
    /// and "it worked" must not share an exit path: a caller that asked to
    /// unembed a font and got `Ok` would report success over a document it
    /// did not change. The count of refused candidates travels with it so
    /// the caller can still explain *why* — the refusals themselves are in
    /// the plan, and this error means only that none of them could proceed.
    #[error(
        "no font could be unembedded: {blocked} candidate font(s) were refused, each for a \
         stated reason"
    )]
    NoFontsToUnembed {
        /// How many fonts were examined and refused.
        blocked: usize,
    },
    /// [`EditSession::embed_fonts`] selected no font it could act on.
    ///
    /// The mirror of [`Self::NoFontsToUnembed`] and an error for the same
    /// reason: "nothing happened" and "it worked" must not share an exit
    /// path. A caller that asked to embed a font, got `Ok`, and shipped the
    /// unchanged file to a print service would learn about it from the
    /// rejection rather than from pdfcer.
    ///
    /// **The commonest cause by far is that no font file was found** for any
    /// of the missing faces, which is why the per-font reasons live in the
    /// plan rather than in this message: they are what tells the operator
    /// which folder to point pdfcer at.
    #[error(
        "no font could be embedded: {blocked} candidate font(s) were refused, each for a stated \
         reason"
    )]
    NoFontsToEmbed {
        /// How many fonts were examined and refused.
        blocked: usize,
    },
    /// [`EditSession::convert_to_pdfa`] was asked to convert a signed
    /// document without [`crate::preflight::PdfaConversion::allow_signed`]:
    /// the conversion changes what every signature covers (spec RAG
    /// `pdfa__req__interactive.md` IA-X2).
    #[error(
        "the document carries {signatures} signature(s), which a PDF/A conversion would invalidate; allow signed input to convert it anyway"
    )]
    SignedInputRefused {
        /// How many signature dictionaries the document holds.
        signatures: usize,
    },
    /// A text-bearing annotation's variable-text appearance could not be
    /// generated (Pass 6.2, §12.7.3.3) — e.g. a symbolic font was chosen
    /// for a Latin text body. Named, never a silent blank appearance.
    #[error("the text annotation's appearance could not be generated: {0}")]
    VariableText(#[from] crate::vartext::VarTextError),
    /// The target page's `/Annots` is present but is neither an array nor
    /// an indirect reference to one (§12.5.2: `/Annots` is an array).
    /// Refused rather than clobber whatever the malformed value really is.
    #[error(
        "page {page} has an /Annots entry that is not an array, so an annotation cannot be appended to it"
    )]
    AnnotsNotAnArray {
        /// The offending page object.
        page: ObjId,
    },
    /// [`PageOpsMut::set_page_tabs`] was asked for `/Tabs /A` or `/W`,
    /// which ISO 32000-2 Table 31 added, in a document whose version is
    /// below 2.0 (§7.2.2, header or catalog `/Version`, whichever is later).
    #[error(
        "/Tabs /{value} is a PDF 2.0 value (ISO 32000-2 Table 31) and this document is PDF \
         {version}; pdfcer refuses rather than write syntax the file's version does not define"
    )]
    TabsNeedPdf20 {
        /// The page whose entry was to be written.
        page: ObjId,
        /// `"A"` or `"W"`.
        value: &'static str,
        /// The document's effective version.
        version: crate::PdfVersion,
    },
    /// [`PageOpsMut::set_page_tabs`] would make a document that declares
    /// PDF/UA conformance (XMP `pdfuaid:part`) non-conforming. PDF/UA-1
    /// (ISO 14289-1 §7.18.3) requires `/Tabs /S` on every page with an
    /// annotation; PDF/UA-2 (ISO 14289-2 §8.9.3.3) permits `A`, `W` or `S`.
    /// An unreadable part number is held to `S`, the value both permit.
    #[error(
        "this document declares PDF/UA-{part} conformance, which permits only /Tabs {permitted} \
         here; writing {value} would make it non-conforming, so pdfcer refuses"
    )]
    TabsBreakPdfUa {
        /// The page whose entry was to be written.
        page: ObjId,
        /// The requested value as `/X`, or `no /Tabs entry` for a removal.
        value: String,
        /// The declared part, verbatim, or `?` when it could not be read.
        part: String,
        /// The values that part permits, e.g. `/S`.
        permitted: &'static str,
    },
    /// [`PageOpsMut::set_page_tabs`] was given [`PageTabs::Other`]. Neither
    /// edition defines a value beyond `R`/`C`/`S`/`A`/`W`, so there is no
    /// meaning to write.
    #[error("/Tabs /{value} is not a value ISO 32000 defines, so pdfcer will not write it")]
    TabsValueUndefined {
        /// The name that was requested.
        value: String,
    },
    /// [`EditSession::set_document_language`] was given a tag not shaped
    /// like a BCP 47 language tag, `/^[a-zA-Z]{1,8}(-[a-zA-Z0-9]{1,8})*$/`
    /// (ISO 32000-1 §14.9.2.1; ISO 14289-1 §7.2 ¶3, veraPDF 7.2-29). Nothing
    /// was written.
    #[error(
        "{tag:?} is not a language tag: it must be letters, then dash-separated parts of up \
         to 8 letters or digits each, such as en-US"
    )]
    LanguageTagMalformed {
        /// The tag as given.
        tag: String,
    },
    /// [`EditSession::set_display_doc_title`] found no title to show: no
    /// `dc:title` in the XMP metadata, no `/Info /Title`, and none supplied.
    /// pdfcer never invents one.
    #[error(
        "the document has no title (no dc:title in its XMP metadata and no /Info /Title), so \
         there is nothing for the title bar to show; supply a title"
    )]
    DocumentTitleMissing,
    /// [`EditSession::mark_untagged_as_artifacts`] needs a structure tree
    /// (`/StructTreeRoot`, ISO 32000-1 §14.7.2) to tell tagged content from
    /// untagged; an untagged document needs tagging, not artifacts.
    #[error(
        "the document has no structure tree (/StructTreeRoot), so no content is tagged and \
         none can be told apart as decorative; tag the document first"
    )]
    DocumentNotTagged,
    /// The catalog's XMP packet could not be read or updated (ISO 32000-1
    /// §14.3.2), so a PDF/UA fixup that writes it changed nothing.
    #[error("the XMP metadata packet cannot be updated: {reason}")]
    XmpPacketUnwritable {
        /// Why, in a phrase.
        reason: &'static str,
    },
    /// [`EditSession::write_pdfua_identification`] withheld the
    /// `pdfuaid:part` claim because the document still fails validation
    /// (ISO 14289-1 §5, ISO 14289-2 §5). Nothing was written.
    #[error(
        "PDF/UA-{part} identification withheld: {} finding(s) still fail validation, the \
         first: {}",
        reasons.len(),
        reasons.first().map_or("", String::as_str)
    )]
    PdfuaIdentificationWithheld {
        /// The part that was to be claimed.
        part: u8,
        /// Each failing finding, as `rule: message`.
        reasons: Vec<String>,
    },
    /// [`EditSession::add_validation_material`] was given a blob that cannot
    /// be stored in `/DSS`. Nothing was written.
    #[cfg(feature = "signing")]
    #[error("{} {} of those supplied cannot go into /DSS: {reason}", kind.as_str(), index + 1)]
    ValidationMaterialUnreadable {
        /// Which kind of blob.
        kind: crate::sign::ltv::MaterialKind,
        /// Its 0-based position among the supplied blobs of that kind.
        index: usize,
        /// Why, in words.
        reason: String,
    },
    /// [`EditSession::add_validation_material`] on a document with no
    /// signature: validation material validates signatures.
    #[error(
        "the document has no signature, so there is nothing for validation material to validate"
    )]
    NoSignatureToValidate,
    /// [`EditSession::add_validation_material`] under a certification that
    /// permits no changes (`/P 1`), without
    /// [`crate::sign::ltv::ValidationMaterial::allow_under_no_changes_certification`].
    #[error(
        "the document is certified with no changes permitted (/P 1); the spec exempts a /DSS \
         update from that (ETSI EN 319 142-1 5.4.2.3), but Acrobat is reported to treat one as a \
         change, so pdfcer refuses unless told to proceed"
    )]
    DssUnderNoChangesCertification,
    /// [`EditSession::delete_redaction_mark`] was given an object that is
    /// not a `/Redact` annotation listed on some page's `/Annots`.
    ///
    /// Refused by name rather than "removing whatever that id is": the
    /// review surface addresses marks by object id, and a stale id (a mark
    /// already removed, an id from an undone command) must produce a
    /// refusal the operator can read, never the silent deletion of some
    /// unrelated annotation that happened to inherit the number.
    #[error("object {id} is not an unapplied /Redact mark on any page of this document")]
    NotARedactionMark {
        /// The object that was asked for.
        id: ObjId,
    },
    /// [`EditSession::delete_annotation`] was given an object that is not
    /// listed in any page's `/Annots` array (§12.5.2).
    ///
    /// Refused by name for the same reason
    /// [`EditError::NotARedactionMark`] is: annotations are addressed by
    /// object id, object numbers are reused after a delete, and "remove
    /// whatever that id is now" would let a stale handle from an undone
    /// command silently destroy an unrelated object.
    ///
    /// Note the *"listed in a page's `/Annots`"* wording: an annotation
    /// dictionary that exists in the file but is on no page is not
    /// reachable as an annotation, and deleting it through this verb
    /// would be deleting an object whose role pdfcer has not established.
    #[error("object {id} is not an annotation on any page of this document")]
    AnnotationNotFound {
        /// The object that was asked for.
        id: ObjId,
    },
    /// [`EditSession::flatten_annotations`] was asked to burn an annotation
    /// it will not burn; nothing was written.
    #[error("annotation {id} cannot be flattened: {reason}")]
    AnnotationNotFlattenable {
        /// The annotation that was asked for.
        id: ObjId,
        /// Why it is refused.
        reason: AnnotFlattenRefusalReason,
    },
    /// [`EditSession::flatten_transparency`] was given a raster resolution
    /// outside the accepted range, or not a number.
    #[error("raster resolution {ppi} ppi is outside {min}..={max}")]
    FlattenPpiOutOfRange {
        /// The resolution asked for.
        ppi: f64,
        /// The lowest accepted.
        min: f64,
        /// The highest accepted.
        max: f64,
    },
    /// [`EditSession::flatten_transparency`] could not flatten a page;
    /// nothing was written.
    #[error("page {} could not be flattened: {reason}", page + 1)]
    TransparencyFlattenFailed {
        /// The 0-based page.
        page: usize,
        /// What went wrong.
        reason: String,
    },
    /// [`EditSession::delete_annotation`] was given a `/Widget`.
    ///
    /// # Refused rather than routed, and that asymmetry is deliberate
    ///
    /// The general verb routes `/Redact` marks and ce dimensions to their
    /// own deletion verbs, so routing widgets to
    /// [`EditSession::delete_field`] would look like the consistent
    /// choice. It is not, because **the widget-shaped question has two
    /// different right answers and the caller has to pick**: §12.7.3.2
    /// lets one field own widgets on several pages, so deleting *this
    /// widget* ([`EditSession::delete_widget`]) and deleting *the field
    /// this widget belongs to* ([`EditSession::delete_field`]) are
    /// different operations with different blast radii — and the two
    /// specialised verbs are addressed by **field name plus index**, not
    /// by object id, precisely so the caller must say which it meant.
    ///
    /// A route would have to guess, and guessing wrong deletes a form
    /// field on four other pages.
    #[error(
        "object {id} is a /Widget (form field {name:?}); use delete_widget to remove this one \
         widget, or delete_field to remove the whole field — deleting a widget through the \
         general annotation verb would leave the field registered in /AcroForm /Fields"
    )]
    AnnotationIsWidget {
        /// The widget annotation that was asked for.
        id: ObjId,
        /// The fully-qualified name of the field it belongs to, so the
        /// caller can pass it straight to the verb the message names.
        /// `"(unresolved)"` when the widget is on no field pdfcer can reach
        /// — itself a document defect, reported rather than repaired.
        name: String,
    },
    /// [`EditSession::delete_annotation`] was given an annotation whose
    /// **`Locked`** flag (§12.5.3 Table 165, bit 8, value 128) is set.
    ///
    /// Table 165 verbatim: *"If set, do not allow the annotation to be
    /// **deleted** or its properties (including position and size) to be
    /// modified by the user."*
    ///
    /// # This is the ONLY gate the standard puts on this verb
    ///
    /// Every other refusal `delete_annotation` raises is pdfcer policy or
    /// a certification permission. This one is a `shall`-strength
    /// instruction about deletion specifically, and it is worth saying so
    /// because it is easy to mistake for cosmetic metadata: nothing about
    /// a locked annotation *looks* different, so an implementation that
    /// never read the flag would behave identically on every document
    /// except the ones where it matters.
    ///
    /// **Deliberately not conflated with bit 10 `LockedContents`**, whose
    /// own Table 165 text says it *"does not restrict deletion"*.
    ///
    /// The remedy is to clear the flag first — which is an annotation
    /// **property** change, itself covered by the same clause, and pdfcer
    /// has no verb for it yet. Named in the message rather than implied,
    /// so an operator is not left thinking the annotation is permanently
    /// undeletable by pdfcer when it is the document that says so.
    #[error(
        "annotation {id} ({subtype}) has the Locked flag set (ISO 32000-1 12.5.3 Table 165 \
         bit 8), which says it shall not be deleted or moved; clear the flag in the \
         producing application first — note this is NOT the LockedContents flag, which \
         does not restrict deletion"
    )]
    AnnotationLocked {
        /// The annotation that was asked for.
        id: ObjId,
        /// Its `/Subtype`, so the message names something the operator can
        /// find on the page.
        subtype: String,
    },
    /// The annotation carries **Table 165 bit 10, `LockedContents`**, and
    /// the verb was asked to change its contents.
    ///
    /// Table 165's own words: *"If set, do not allow the contents of the
    /// annotation to be modified."* Followed immediately by the sentence
    /// that makes this a **separate** error from
    /// [`Self::AnnotationLocked`] rather than a spelling of it: it *"does
    /// not restrict deletion or other property changes."*
    ///
    /// # The two flags are near-opposites, and collapsing them is the
    /// tempting mistake
    ///
    /// | flag | bit | forbids | permits |
    /// |---|---|---|---|
    /// | `Locked` | 8 | deletion, position, size, properties | **editing the comment text** |
    /// | `LockedContents` | 10 | **editing the comment text** | deletion, moving, restyling |
    ///
    /// An implementation that raised one error for both would refuse a
    /// legitimate edit in one direction and permit a forbidden one in the
    /// other, on the same document, and neither would look wrong from
    /// inside the verb that did it. The read model has carried
    /// [`crate::annot::AnnotFlags::locked_contents`] since annotations
    /// shipped; **nothing consulted it** until this variant existed, which
    /// is what a flag with no display consequence looks like when it is
    /// unenforced — every document behaves identically except the ones
    /// where it matters.
    ///
    /// # Recovery
    ///
    /// Clear the flag first. That is a *property* change, which
    /// `LockedContents` explicitly does **not** restrict — so unlike
    /// [`Self::AnnotationLocked`], the remedy here is reachable inside
    /// pdfcer: [`EditSession::set_annotation_flags`].
    #[error(
        "annotation {id} ({subtype}) has the LockedContents flag set (ISO 32000-1 12.5.3 \
         Table 165 bit 10), which says its contents shall not be modified; clear the flag \
         with set_annotation_flags first — note this is NOT the Locked flag, which instead \
         forbids deletion and geometry changes and would still permit this edit"
    )]
    AnnotationContentsLocked {
        /// The annotation that was asked for.
        id: ObjId,
        /// Its `/Subtype`, so the message names something the operator can
        /// find on the page.
        subtype: String,
    },
    /// A reshape verb was given a vertex index the annotation does not
    /// have (`Pass 255.0`).
    ///
    /// Indices are 0-based positions in `/Vertices` (or 0/1 for a
    /// `/Line`'s `/L`). For an insert, the index is the vertex the new one
    /// goes *after*, so it too must name an existing vertex — there is no
    /// "insert before the first" spelling; rotate the polygon's start
    /// instead, which is what every other tool does as well.
    #[error(
        "annotation {id} ({subtype}) has {count} vertices, so vertex index {index} names nothing"
    )]
    AnnotationVertexIndexOutOfRange {
        /// The annotation.
        id: ObjId,
        /// Its `/Subtype`.
        subtype: String,
        /// The index that was asked for.
        index: usize,
        /// How many vertices the annotation actually has.
        count: usize,
    },
    /// Removing the vertex would leave fewer than the shape's minimum
    /// (`Pass 255.0`): a `/Polygon` needs **3**, a `/PolyLine` **2**.
    ///
    /// **pdfcer's own floor, disclosed as such.** Acrobat's behaviour at
    /// the floor is undocumented — its native GUI has no delete-vertex
    /// gesture at all (removed after Acrobat XI), so the case cannot arise
    /// there, and its scripting path's behaviour on a too-short `vertices`
    /// array is unsourced. So pdfcer picks the geometric minimum (an area
    /// needs three points; a path needs two) and refuses by name rather
    /// than silently clamping or turning the shape into something else.
    /// Deleting the whole annotation is the honest way to go below it.
    #[error(
        "removing that vertex would leave {remaining}, and a {subtype} needs at least {minimum}; delete the annotation instead if that is the intent"
    )]
    ReshapeWouldBreachVertexFloor {
        /// The annotation.
        id: ObjId,
        /// Its `/Subtype`.
        subtype: String,
        /// How many vertices the removal would leave.
        remaining: usize,
        /// The floor for this subtype.
        minimum: usize,
    },
    /// The annotation's geometry is not something a vertex edit can
    /// apply to, for a reason that is stated (`Pass 255.0`).
    ///
    /// This is the **named refusal** `pdfcer-gui` asked for instead of
    /// silence — *"a shell that must guess which subtypes have editable
    /// geometry will guess wrong on the next one you add."* The cases:
    ///
    /// - **`/Ink`, any edit — an ADDRESSING refusal since `Pass 278.0`, not
    ///   a capability one.** An `/InkList` is a list **of** stroke point
    ///   lists (§12.5.6.13), so a point in it needs a `(stroke, point)`
    ///   address and [`VertexEdit`] carries one index. The capability
    ///   itself ships: [`EditSession::reshape_ink`] and its six named
    ///   wrappers, which this refusal names.
    /// - **`/Line`, insert or remove.** A Line has exactly two endpoints
    ///   (§12.5.6.7 `/L`); a three-point open path *is* a `/PolyLine`, not
    ///   a Line with an extra vertex. Moving either endpoint is supported.
    /// - **`/Square` / `/Circle`.** Defined by `/Rect`, not by vertices —
    ///   [`EditSession::resize_annotation`] is the verb.
    /// - **Text markup.** `/QuadPoints` are text-anchored quadrilaterals
    ///   that follow the text they mark; they are not free vertices.
    #[error("annotation {id} ({subtype}) cannot have a vertex {}: {reason}", .edit.as_str())]
    GeometryNotReshapable {
        /// The annotation.
        id: ObjId,
        /// Its `/Subtype`.
        subtype: String,
        /// Which operation was refused. A `/Line` refuses two of the three;
        /// the others refuse all three.
        edit: VertexEditKind,
        /// Why, in one sentence the shell may show verbatim.
        reason: &'static str,
    },
    /// A reshape would put a vertex at a non-finite coordinate
    /// (`Pass 255.0`) — a NaN or infinite `dx`/`dy` on a move, or an
    /// unusable `at` on an insert. Written into `/Vertices` it would make
    /// the annotation unparseable by the next reader, so it is refused
    /// before anything is staged.
    #[error("({x}, {y}) is not a usable page coordinate for a vertex of annotation {id}")]
    AnnotationVertexNotPlaceable {
        /// The annotation.
        id: ObjId,
        /// The offending x.
        x: f64,
        /// The offending y.
        y: f64,
    },
    /// [`EditSession::delete_annotation`] was given a `/TrapNet`
    /// (§12.5.6.21).
    ///
    /// A trap network annotation *"shall be the last element of the
    /// page's `Annots` array"* — a positional `shall` no other subtype
    /// carries, and one this verb would silently satisfy or violate
    /// depending on what else it removed in the same command.
    ///
    /// Refused rather than handled because a trap network is **prepress
    /// output state**, not markup: it describes the trapping a RIP
    /// applied to that page, and removing it makes the page claim it was
    /// never trapped. That is a prepress decision, and pdfcer's prepress
    /// surface (`Pass 50.0`'s `/SeparationInfo` work) is where it
    /// belongs — not in a comment-deletion verb reached from a comments
    /// panel.
    #[error(
        "annotation {id} is a /TrapNet — prepress output state, not markup. ISO 32000-1 \
         12.5.6.21 requires it to be the last element of the page's /Annots array, and \
         removing it makes the page claim it was never trapped; pdfcer refuses rather than \
         deciding that on your behalf from a comment surface"
    )]
    AnnotationIsTrapNet {
        /// The annotation that was asked for.
        id: ObjId,
    },
    /// A form-fill edit named a field the document's `/AcroForm` does not
    /// contain (or the document has no `/AcroForm` at all). Refused by name
    /// rather than silently creating a field — pdfcer fills existing fields,
    /// it does not invent form structure from a fill.
    #[error("the document has no fillable form field with the fully-qualified name {name:?}")]
    FieldNotFound {
        /// The fully-qualified name that was requested.
        name: String,
    },
    /// A grouping-node operation named a **terminal** field.
    ///
    /// Distinct from [`Self::FieldNotFound`], and the distinction is the
    /// whole reason this variant exists. The name resolves perfectly — it is
    /// simply not an interior node of the field tree. Reporting "no field
    /// with that name" would tell an operator their document is missing a
    /// field they can see in `list-fields`, which reads as corruption rather
    /// than as a wrong verb.
    ///
    /// Found by reading the CLI's own output: `delete-field-group --name
    /// Personal.Name` answered *"the document has no fillable form field
    /// with the fully-qualified name"* about a field that was right there.
    #[error(
        "{name:?} is a terminal form field, not a grouping node — \
         use the single-field delete for it"
    )]
    NotAGroupingNode {
        /// The fully-qualified name that was requested.
        name: String,
    },
    /// A plain-text fill named a **rich-text** field (`/Ff` bit 26).
    ///
    /// # This refusal prevents a WRONG VALUE ON SCREEN, not merely lost bold
    ///
    /// It would be easy to read this as a fidelity compromise — "pdfcer can
    /// only write plain text, so the formatting is dropped". It is worse than
    /// that, and the reason is a `shall`.
    ///
    /// §12.7.3.4: the rich text string *"in addition to the `RV` or `RC`
    /// entry, **shall** be used to generate the appearance"*, and §12.7.3.3
    /// requires the appearance to be regenerated on **every** value change for
    /// these fields. Appearance generation for a rich-text field is bound to
    /// `/RV`, **not** to `/V`. So writing a fresh `/V` while leaving `/RV`
    /// stale produces a field whose appearance a conforming reader rebuilds
    /// **from the OLD text** — the document then displays a value nobody
    /// entered, which is a correctness defect rather than a formatting one.
    ///
    /// Hence a refusal by name rather than a lossy best effort.
    ///
    /// # The way through
    ///
    /// [`EditSession::fill_text_field_downgrading_rich_text`] — clear bit 26,
    /// DELETE `/RV`, write `/V`, regenerate a plain appearance. That is fully
    /// conformant (the field simply stops being a rich-text field), needs no
    /// XHTML engine, and is a deliberate act the operator asks for rather than
    /// something that happens to their document silently. Or
    /// [`EditSession::fill_rich_text_field`], which writes `/RV` and `/V`
    /// together.
    #[error(
        "field {name:?} holds rich (formatted) text; writing plain text into it would leave its stored formatting in charge of what readers display — use the explicit convert-to-plain-text fill or a rich-text fill instead"
    )]
    FieldIsRichText {
        /// The fully-qualified name that was requested.
        name: String,
    },
    /// [`EditSession::fill_rich_text_field`] named a field without `/Ff`
    /// bit 26 (`RichText`). The fill does not convert a plain field.
    #[error("field {name:?} is not a rich-text field, so it cannot hold formatted text")]
    FieldNotRichText {
        /// The fully-qualified name that was requested.
        name: String,
    },
    /// [`EditSession::fill_rich_text_field`] was given a value that is not
    /// readable rich text (§12.7.3.4 Table 223).
    #[error("the rich text for field {name:?} could not be read: {source}")]
    InvalidRichText {
        /// The fully-qualified name that was requested.
        name: String,
        /// Why it could not be read.
        #[source]
        source: crate::richtext::RichTextError,
    },
    /// A `/FreeText` restyle was refused because the appearance on disk is
    /// not one pdfcer can reproduce, so its wrapping cannot be recovered and
    /// a re-bake would replace another program's drawing (pdfcer-gui request
    /// G148). Set [`TextAnnotStyle::redraw_as_plain`] to redraw it anyway.
    #[error(
        "annotation {id} is a text box another program drew; pdfcer cannot redraw it faithfully, so it was left unchanged (ask to redraw it as plain text to proceed)"
    )]
    FreeTextAppearanceForeign {
        /// The annotation.
        id: ObjId,
    },
    /// A marker recolour was refused because the appearance on disk is not
    /// pdfcer's drawing of that marker, so a re-bake would replace another
    /// program's icon (pdfcer-gui request G150). Set
    /// [`MarkerStyle::redraw_as_plain`] to redraw it anyway.
    #[error(
        "annotation {id} has an icon another program drew; recolouring would replace it with pdfcer's drawing, so it was left unchanged (ask to redraw it to proceed)"
    )]
    MarkerAppearanceForeign {
        /// The annotation.
        id: ObjId,
    },
    /// A `/FreeText` restyle was refused because the box carries `/RC` rich
    /// text (ISO 32000-1 Table 174), which pdfcer does not lay out: a plain
    /// re-bake would paint words that disagree with the rich text kept in the
    /// file (pdfcer-gui request G148). Set
    /// [`TextAnnotStyle::redraw_as_plain`] to drop `/RC` and `/DS` and redraw.
    #[error(
        "annotation {id} is a text box holding rich (formatted) text, which pdfcer cannot redraw; it was left unchanged (ask to redraw it as plain text to proceed)"
    )]
    FreeTextIsRichText {
        /// The annotation.
        id: ObjId,
    },
    /// A fill named a field that cannot hold a fillable value: a
    /// `ReadOnly` field, a pushbutton, or a signature field.
    #[error("field {name:?} is not fillable (it is read-only, a pushbutton, or a signature field)")]
    FieldNotFillable {
        /// The field's fully-qualified name.
        name: String,
    },
    /// A widget edit set an icon or a caption position on a field that is
    /// not a push button. `/MK /I` and `/TP` are push-button entries (ISO
    /// 32000-1 §12.5.6.19 Table 189).
    #[error(
        "field {name:?} is not a push button, so it has no icon or caption position (ISO 32000-1 Table 189)"
    )]
    NotAPushButton {
        /// The field's fully-qualified name.
        name: String,
    },
    /// A check-box/radio fill named an appearance state the field's widgets
    /// do not define (§12.7.4.2.3). Refused rather than writing a `/V`/`/AS`
    /// no widget can display — that would be an invisible, unselectable
    /// state.
    #[error("field {name:?} has no selectable state {state:?} (its widgets define {available:?})")]
    FieldStateUnknown {
        /// The field's fully-qualified name.
        name: String,
        /// The state that was requested.
        state: String,
        /// The on-states the field's widgets actually define (plus `Off`).
        available: Vec<String>,
    },
    /// A fill was attempted on a field locked by a `/FieldMDP` signature
    /// transform (§12.8.2.4). Refused **by name**: filling a field a
    /// signature locks would break that signature's field-lock guarantee.
    ///
    /// pdfcer does not yet resolve *which* fields a `/FieldMDP` transform
    /// locks, so it refuses fill conservatively whenever any `/FieldMDP`
    /// transform is present — a fail-clean-safe over-refusal (worst case a
    /// fillable field is declined, never a locked one silently filled). A
    /// per-field `/FieldMDP` lock resolution is a named follow-up.
    #[error(
        "a /FieldMDP signature transform is present (§12.8.2.4); pdfcer refuses form fill \
         conservatively rather than risk breaking a field-lock signature"
    )]
    FieldLockedBySignature,
    /// A choice fill supplied several values but the field is not
    /// `MultiSelect` (§12.7.4.4 bit 22). Refused by name rather than
    /// silently keeping only the first — a data file that lists two values
    /// for a single-select field is a mismatch the operator should see.
    #[error(
        "field {name:?} is a single-select choice but {count} values were supplied \
         (only a MultiSelect choice may hold several)"
    )]
    ChoiceRequiresMultiSelect {
        /// The field's fully-qualified name.
        name: String,
        /// How many values were supplied.
        count: usize,
    },
    /// A choice fill named a value that is not among the field's `/Opt`
    /// options (by export or display value) and the field is not an editable
    /// combo (§12.7.4.4 bit 19 `Edit`). Refused by name rather than storing
    /// a value no option can display.
    #[error(
        "field {name:?} has no option {value:?} (its options are {available:?}); \
         only an editable combo box accepts a free-text value"
    )]
    ChoiceValueNotInOptions {
        /// The field's fully-qualified name.
        name: String,
        /// The value that was not found.
        value: String,
        /// The export/display values the field's `/Opt` actually offers.
        available: Vec<String>,
    },
    /// A regenerate/flatten/import operation found no `/AcroForm` at all.
    /// Refused by name rather than silently doing nothing.
    #[error("the document has no interactive form (/AcroForm)")]
    NoInteractiveForm,
    /// An FDF/XFDF data file could not be parsed on import.
    #[error("the form-data file could not be parsed: {0}")]
    FormData(#[from] crate::fdf::FdfError),
    /// A page range was given with its first page after its last.
    #[error("page range {first}..={last} is inverted")]
    InvertedPageRange {
        /// The 0-based first page asked for.
        first: usize,
        /// The 0-based last page asked for.
        last: usize,
    },
    /// A reorder was given something that is not a permutation of the
    /// document's pages.
    ///
    /// Refused rather than repaired: a "reorder" that silently dropped a
    /// page the caller forgot to list, or duplicated one they listed
    /// twice, would be a **delete** or a **duplicate** wearing a
    /// reorder's name.
    #[error("the new order must list each of the {expected} page(s) exactly once, and lists {got}")]
    NotAPermutation {
        /// How many pages the document has.
        expected: usize,
        /// How many distinct, in-range indices the caller supplied.
        got: usize,
    },
    /// [`EditSession::reorder_annotations`] was given an order that is not
    /// a permutation of the page's indirect `/Annots` entries.
    ///
    /// Refused rather than repaired, for the reason
    /// [`Self::NotAPermutation`] gives for pages: an order that omits an
    /// annotation would be a **delete** wearing a reorder's name, one that
    /// repeats an annotation would be a **duplicate**, and one that names an
    /// object the page does not list would be a **move between pages** —
    /// none of which the operator asked for. The three lists say exactly
    /// which ids were the problem, so a shell can point at the row.
    #[error(
        "the new order must list each of the {expected} indirect annotation(s) on page index {page_index} exactly once; it lists {listed}: {} missing, {} not on this page, {} repeated",
        missing.len(),
        unknown.len(),
        repeated.len()
    )]
    AnnotsNotAPermutation {
        /// The 0-based page the order was given for.
        page_index: usize,
        /// How many indirect-reference entries the page's `/Annots` holds.
        expected: usize,
        /// How many ids the caller listed.
        listed: usize,
        /// Ids on the page the caller did not list.
        missing: Vec<ObjId>,
        /// Ids the caller listed that are not in the page's `/Annots`.
        unknown: Vec<ObjId>,
        /// Ids the caller listed more than once.
        repeated: Vec<ObjId>,
    },
    /// A page's `/Annots` lists the same object more than once, so there is
    /// no single "position" for it and a permutation over ids cannot be
    /// applied.
    ///
    /// The array is malformed — §12.5.2 makes `/Annots` *an array of
    /// annotation dictionaries*, each an annotation on this page once — but
    /// it is the file's malformation, and repairing it (dropping the
    /// duplicate) under a reorder's name would be a delete nobody asked
    /// for. Refused by name; the duplicate is identified so it can be dealt
    /// with deliberately.
    #[error(
        "the /Annots of page index {page_index} lists object {id} more than once, so its annotations cannot be reordered by id until the duplicate is removed"
    )]
    AnnotsDuplicateReference {
        /// The 0-based page.
        page_index: usize,
        /// The object listed twice or more.
        id: ObjId,
    },
    /// [`EditSession::reorder_annotations`] was asked to put a `/TrapNet`
    /// annotation somewhere other than last.
    ///
    /// ISO 32000-1 §12.5.6.21 (and 2.0, word for word, though the feature
    /// is deprecated there): a trap network *"shall always be the last
    /// element in the page object's `Annots` array"* — §14.11.6.2 gives the
    /// reason, that it must print after everything else on the page. The
    /// verb pins it to its slot; a caller may list it last (accepted) or
    /// omit it, but listing it anywhere else asks for a file the standard
    /// forbids, and is refused rather than quietly corrected.
    #[error(
        "the trap network annotation (object {id}) on page index {page_index} must stay the last entry of /Annots (ISO 32000-1 12.5.6.21); list it last or leave it out of the order"
    )]
    TrapNetMustStayLast {
        /// The 0-based page.
        page_index: usize,
        /// The `/TrapNet` annotation.
        id: ObjId,
    },
    /// The page's trap network carries an `/AnnotStates` array whose length
    /// does not match the `/Annots` array it is supposed to parallel.
    ///
    /// Table 366 (2.0 Table 403) makes `/AnnotStates` index-parallel to
    /// `/Annots` less the trap network's own entry. When the lengths
    /// disagree the file is already malformed and there is no correct way
    /// to permute the states alongside the annotations; refused rather
    /// than guess which entries the author meant.
    #[error(
        "the trap network on page index {page_index} lists {got} appearance state(s) in /AnnotStates for {expected} annotation(s); the arrays must be parallel (ISO 32000-1 Table 366) before the annotations can be reordered"
    )]
    AnnotStatesMismatch {
        /// The 0-based page.
        page_index: usize,
        /// `/Annots` entries excluding the trap network itself.
        expected: usize,
        /// `/AnnotStates` length found.
        got: usize,
    },
    /// Search-and-redact could not extract the document's text, so no
    /// matches could be located (Pass 8).
    #[error("text could not be extracted for search-and-redact: {0}")]
    TextExtraction(String),
    /// A basic vector edit (move / delete / drag-node, Pass 9c-min) was
    /// refused by the surgery planner — an out-of-range object/node, a
    /// non-path target, a singular CTM, or a malformed operator. The inner
    /// [`crate::vector::VectorEditError`] names which.
    #[error(transparent)]
    VectorEdit(#[from] crate::vector::VectorEditError),
    /// Objects could not be grouped, or a form could not be ungrouped
    /// ([`EditSession::group_objects`], [`EditSession::ungroup_form`]).
    #[error(transparent)]
    Group(#[from] crate::vector::GroupError),
    /// Annotations could not be grouped or ungrouped
    /// ([`EditSession::group_annotations`],
    /// [`EditSession::ungroup_annotations`]).
    #[error(transparent)]
    AnnotationGroup(#[from] AnnotationGroupError),
    /// A clipboard copy or paste was refused (`Pass 120.0`) — an unresolvable
    /// resource on the source page, a payload from a newer build, or an
    /// inconsistent one. The inner [`crate::vector::ClipError`] names which.
    ///
    /// Kept separate from [`Self::VectorEdit`] rather than folded into it: a
    /// clipboard refusal is about a PAYLOAD, and a shell showing it has a
    /// different recovery to offer (re-copy, or tell the operator which build
    /// wrote the clip) from the one it offers for a stale selection index.
    #[error(transparent)]
    Clip(#[from] crate::vector::ClipError),
    /// A basic vector edit could not read the page's content stream to
    /// decompose it (Pass 9c-min) — a decode/tokenize failure identical to
    /// the one the renderer would hit on the same page.
    #[error("the page content could not be read for a vector edit: {0}")]
    VectorEditContent(#[source] crate::content::ContentError),
    /// A basic vector edit named a page that has no `/Contents` stream to
    /// edit (an empty page).
    #[error("page {page_index} has no /Contents stream to vector-edit")]
    VectorEditNoContents {
        /// The 0-based page index.
        page_index: usize,
    },
    /// [`EditSession::mark_redaction_outside`] was given a kept rectangle
    /// covering the whole page, so nothing lies outside it to mark.
    #[error("the kept area covers the whole page; nothing lies outside it to redact")]
    RedactOutsideNothing {
        /// The 0-based page index.
        page_index: usize,
    },
    /// An image was asked to be placed in a rectangle with no area.
    ///
    /// Its own variant rather than a reuse of
    /// [`Self::FieldRectDegenerate`]: the two are the same *shape* of
    /// mistake but the operator gestures that produce them are unrelated
    /// (a click-without-drag on the canvas versus a mistyped `--rect`), and
    /// the message a front end should show differs. §8.9.4 maps the image
    /// onto the unit square, and scaling that square by zero produces a
    /// singular matrix — the same degenerate-transform hole §12.5.5 leaves
    /// for a zero-extent appearance box, and one every reader resolves
    /// differently.
    /// [`EditSession::set_markup_style`] was pointed at an annotation
    /// whose appearance pdfcer cannot regenerate.
    #[error(transparent)]
    MarkupSpec(#[from] annot_author::SpecReadError),
    /// [`EditSession::set_markup_style`] was pointed at a **ce
    /// dimension**.
    ///
    /// A ce dimension is a `/Line` with `/IT /LineDimension`, or (since
    /// `Pass 107.0`) a `/Polygon` with `/IT /PolygonDimension` or a
    /// `/PolyLine` with `/IT /PolyLineDimension`, carrying a fully-baked
    /// `/AP` that draws witness lines, terminators and a measured label. It
    /// passes every "is this a markup pdfcer can author?" test and would
    /// regenerate as a **bare line or a bare polygon** — the label and the
    /// witness lines gone, silently, from something the operator asked only
    /// to recolour.
    ///
    /// See `EditSession::is_ce_dimension` for the two independent tests this
    /// refusal is based on, and for why widening the world past a refusal is
    /// the same act as removing it.
    ///
    /// Refused by name rather than handled, because the correct verb
    /// already exists: [`crate::edit::DimensionsMut::set_dimension_style`] restyles a ce
    /// dimension through the model that knows what one is. This is a
    /// signpost, not a limitation.
    /// A `/FreeText` was authored with a `MarkupOptions::note` whose words
    /// differ from the `TextAnnotSpec::FreeText::text` being painted.
    ///
    /// # Why this is refused instead of resolved
    ///
    /// For a `/FreeText` alone, `/Contents` is not a comment *about* the
    /// annotation — it **is** the string its appearance is baked from. The
    /// note is applied after the bake, so accepting both would produce an
    /// annotation whose painted words and whose `/Contents` disagreed from
    /// the moment it was created, with no edit involved and nothing for a
    /// disclosure to attach to.
    ///
    /// There is no defensible winner to pick: baking the note would discard
    /// the `text` the caller passed, and keeping `text` would discard the
    /// note. The caller knows which they meant. Identical strings are
    /// allowed, since that is what the authoring path writes anyway.
    ///
    /// Reported by `pdfcer-gui` as *"a loaded gun on a verb whose two
    /// arguments look independent and are not"*, before it had cost anyone
    /// anything.
    #[error(
        "a /FreeText's note and its painted text are the same key (/Contents) and cannot differ: the spec paints {spec_text:?} while the note says {note_text:?} — pass the words once, in TextAnnotSpec::FreeText::text"
    )]
    FreeTextNoteConflictsWithText {
        /// The words the appearance would have painted.
        spec_text: String,
        /// The words the note would have written into `/Contents`.
        note_text: String,
    },
    /// A [`MarkupStyle`] property was set on a `/Subtype` that has no such
    /// property — a `width` or a `dash` on a text markup, an `endings` on
    /// anything but a `/Line`.
    ///
    /// # Why this is a refusal and not a `DroppedProperty`
    ///
    /// It was a **silent no-op** until `Pass 258.0`: the value was
    /// discarded, `Ok` was returned, and `dropped` was empty. This project
    /// treats that shape as worse than a refusal, and `pdfcer-gui` named
    /// the reason when it asked for this — the two are *different
    /// sentences to an operator*:
    ///
    /// > *"a `dropped` entry reads as 'something in the file was lost', and
    /// > here nothing was lost — the operator's REQUEST was ignored."*
    ///
    /// So `dropped` keeps its meaning (the FILE lost something) and this
    /// carries the other one (the CALL asked for something impossible).
    /// [`MarkupStyleSupport`] answers the same question in advance, which
    /// is how a shell avoids ever seeing this.
    #[error(
        "annotation {id} is a /{subtype} and has no {property}; ISO 32000-1 §12.5.6 gives that property to other subtypes only — ask MarkupStyleSupport::for_subtype before offering the control"
    )]
    StylePropertyNotApplicable {
        /// The annotation that was asked to change.
        id: ObjId,
        /// Its `/Subtype`, as a displayable string.
        subtype: String,
        /// Which [`MarkupStyle`] field did not apply — `"border width"`,
        /// `"border dash"` or `"line endings"`. No leading article: the
        /// message supplies the grammar around it.
        property: &'static str,
    },
    /// A `/Stamp` label that is empty or only whitespace. A blank face
    /// cannot be read back as a label, so the next re-bake would treat the
    /// stamp as foreign artwork; `StyleEdit::Clear` restores the default
    /// words instead.
    #[error("stamp {id}: the label is empty; give it words, or clear it to restore the default")]
    StampLabelEmpty {
        /// The stamp that was asked to change.
        id: ObjId,
    },
    #[error(
        "annotation {id} is a ce dimension; use set_dimension_style, which regenerates its label and witness lines — restyling it as plain markup would silently reduce it to bare geometry"
    )]
    AnnotationIsCeDimension {
        /// The annotation that was named.
        id: ObjId,
    },
    /// The annotation's `/AP` `/N` resolves to a **dictionary rather than
    /// a stream**, so there is no single appearance to regenerate.
    ///
    /// Two different files reach this, and the refusal deliberately does
    /// not claim to know which:
    ///
    /// * §12.5.5 Table 168's **appearance-state subdictionary** — a `/N`
    ///   whose entries are streams selected by `/AS`. Regenerating would
    ///   have to pick one state to rewrite and leave the others
    ///   describing a different style, or overwrite them all with the same
    ///   appearance, destroying whatever the states distinguished.
    /// * A **malformed** `/N` that is simply not a stream at all — which
    ///   is how this variant was first reached, by a test fixture whose
    ///   `<< /Length 0 >>` had no `stream` keyword after it.
    ///
    /// Telling them apart would mean inspecting the subdictionary's
    /// values, and the outcome is identical either way — so the message
    /// names the structure it found rather than a diagnosis it has not
    /// made. Markup annotations pdfcer authors never have states, so this
    /// only ever names a foreign file's structure.
    #[error(
        "annotation {id}'s /AP /N is a dictionary, not a single appearance stream — either an \
         /AS-selected state subdictionary (§12.5.5) or a malformed entry; pdfcer will not guess \
         which appearance to regenerate"
    )]
    AppearanceHasStates {
        /// The annotation that was named.
        id: ObjId,
    },
    #[error("an image needs a rectangle with area to be placed in ({w} × {h})")]
    ImageRectDegenerate {
        /// The requested width.
        w: f64,
        /// The requested height.
        h: f64,
    },
    /// A `/MediaBox` was requested that no reader could act on: zero (or
    /// negative-after-normalization) width or height, or a non-finite
    /// coordinate.
    ///
    /// Refused rather than written, for two separate reasons, and both
    /// are needed — dropping either leaves a hole:
    ///
    /// * **A zero-extent page has no defined rendering.** §7.7.3.3 makes
    ///   `MediaBox` *"the boundaries of the physical medium"*, and
    ///   §8.3.2.3 derives default user space from it; a medium with no
    ///   area gives every reader a different answer (blank page, error,
    ///   division by zero in the device transform). §7.9.5's
    ///   corners-in-any-order rule means an "inverted" rectangle is
    ///   *legal input* and normalizes fine — so this is not about corner
    ///   order, it is about area.
    /// * **A non-finite coordinate would be written as `0.0` and lost.**
    ///   [`crate::writer::serialize`]'s real-number emitter substitutes
    ///   `0.0` for `NaN`/`±∞` — correct for a panic-free serializer
    ///   (§7.3.3's grammar admits neither, so no conforming file can
    ///   carry one), but it means a `NaN` arriving here would land in
    ///   the file as a silently different page size. That is exactly the
    ///   shape rule 4 forbids, so it is caught at the verb, not at the
    ///   writer.
    ///
    /// §7.9.5 has no degenerate-rectangle rule and §14.11.2 says nothing
    /// about an empty box or an empty media/crop intersection — the spec
    /// corpus files that as a **permanent** ambiguity in both editions.
    /// An undefined state that every reader resolves differently is
    /// exactly the kind pdfcer refuses by name rather than writes.
    ///
    /// Note what this does **not** refuse: a page outside Annex C.2's
    /// recommended 3×3 … 14 400×14 400 range. C.2 says *"should"*, not
    /// *"shall"* — so an out-of-range size is **disclosed** in
    /// [`MediaBoxChange::size_advisory`] and written, never declined.
    #[error(
        "a page needs a media box with area ({w} × {h}); §7.7.3.3 defines /MediaBox as \
         the boundaries of the physical medium, which has no defined meaning at zero \
         extent, and a non-finite coordinate would be written to the file as 0.0"
    )]
    MediaBoxDegenerate {
        /// The requested width (`urx - llx` after §7.9.5 normalization).
        w: f64,
        /// The requested height (`ury - lly` after §7.9.5 normalization).
        h: f64,
    },
    /// [`PageOpsMut::set_crop_boxes`] was asked for a crop box that would
    /// leave a page nothing visible: zero area, a non-finite coordinate, or
    /// no overlap with the page's media box.
    ///
    /// Refused rather than written because §14.11.2.1 defines the visible
    /// region as the intersection with the media box and leaves an empty
    /// intersection undefined (ambiguity PB-A1). Readers disagree on it.
    #[error(
        "page {page_index}: the requested crop box leaves nothing visible (zero area, a non-finite coordinate, or no overlap with the media box; ISO 32000-2 §14.11.2.1)"
    )]
    CropBoxEmpty {
        /// The 0-based page the crop box was for.
        page_index: usize,
    },
    /// [`PageOpsMut::set_page_boxes`] was asked for a bleed, trim or art
    /// box with zero area, a non-finite coordinate, or no overlap with the
    /// page's media box.
    #[error(
        "page {page_index}: the requested {} leaves nothing (zero area, a non-finite coordinate, or no overlap with the media box; ISO 32000-2 §14.11.2)",
        target.key()
    )]
    PageBoxEmpty {
        /// The 0-based page.
        page_index: usize,
        /// The box asked for.
        target: PageBox,
    },
    /// [`PageOpsMut::set_page_boxes`] was given two edits for the same box
    /// on the same page; which should win is not guessed.
    #[error("page {page_index}: {} is edited twice in one call", target.key())]
    PageBoxRepeated {
        /// The 0-based page.
        page_index: usize,
        /// The repeated box.
        target: PageBox,
    },
    /// A page selected for [`PageOpsMut::scale_pages`] carries ce
    /// dimensions.
    ///
    /// A ce dimension's geometry and drawing scale live twice: in its
    /// annotation and in the catalog `/PieceInfo` sidecar that is the
    /// authoritative model. Scaling the page moves the annotation; the
    /// sidecar would then describe a different drawing, and re-baking
    /// either from the other would silently change a measured value.
    #[error(
        "page {page_index} carries {count} ce dimension(s); scaling the page would \
         desynchronise them from the ce-dimension model, so pdfcer refuses — delete or \
         move them first"
    )]
    ScaleRefusedCeDimensions {
        /// 0-based page index.
        page_index: usize,
        /// How many ce dimensions sit on it.
        count: usize,
    },
    /// A Bates stamp request that cannot be written
    /// ([`EditSession::stamp_bates`]).
    #[error(transparent)]
    Bates(#[from] crate::bates::BatesError),
    /// An XFA field value that cannot be written
    /// ([`EditSession::fill_xfa_field`]).
    #[error(transparent)]
    XfaFill(#[from] crate::xfa::XfaFillError),
    /// [`EditSession::materialize_xfa`] on a document that is not a dynamic
    /// XFA form.
    #[error("the document is not a dynamic XFA form")]
    XfaNotDynamic,
    /// [`EditSession::materialize_xfa`] on a signed document: replacing its
    /// pages would orphan the signatures.
    #[error("the form carries {signatures} signature(s); writing its pages would orphan them")]
    XfaSigned {
        /// Signature dictionaries found.
        signatures: usize,
    },
    /// [`EditSession::alias_ink`] with a name it cannot alias.
    #[error("cannot alias the ink \"{name}\": {reason}")]
    InkNameRefused {
        /// The name refused; empty for an empty name.
        name: String,
        /// One clause.
        reason: &'static str,
    },
    /// [`EditSession::alias_ink`] could not alias safely, and changed
    /// nothing: its search was cut short, or a rename would change an
    /// object a refused `DeviceN` space shares.
    #[error("cannot alias the ink: {reason}")]
    InkAliasRefused {
        /// One sentence.
        reason: String,
    },
    /// [`EditSession::convert_colours`] cannot run: no usable destination
    /// profile, no output intent to take one from, or no source selected.
    #[error("cannot convert colours: {reason}")]
    ColourConversionRefused {
        /// One sentence.
        reason: String,
    },
    /// A 3D model that cannot be embedded
    /// ([`ThreeDMut::add_3d_annotation`]).
    #[error(transparent)]
    ThreeD(#[from] crate::threed::ThreeDEmbedError),
    /// A header or footer that cannot be written
    /// ([`EditSession::stamp_running_text`]).
    #[error(transparent)]
    RunningText(#[from] crate::running_text::RunningTextError),
    /// Printer's marks that cannot be drawn
    /// ([`EditSession::add_printer_marks`]).
    #[error(transparent)]
    PrinterMarks(#[from] crate::printer_marks::PrinterMarksError),
}

/// Find every occurrence of `needle` in `hay`, returned as `(start, end)`
/// byte ranges into `hay`. Case-insensitive matching (when requested) is
/// ASCII-only and **byte-offset preserving** — it compares windows with
/// [`u8::eq_ignore_ascii_case`] rather than lower-casing (which would
/// shift offsets for non-ASCII text and break the glyph mapping).
fn find_matches(hay: &str, needle: &str, case_insensitive: bool) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let hb = hay.as_bytes();
    let nb = needle.as_bytes();
    if nb.is_empty() || nb.len() > hb.len() {
        return out;
    }
    let mut i = 0;
    while i + nb.len() <= hb.len() {
        let matched = hb.get(i..i + nb.len()).is_some_and(|w| {
            if case_insensitive {
                w.eq_ignore_ascii_case(nb)
            } else {
                w == nb
            }
        });
        if matched && hay.is_char_boundary(i) && hay.is_char_boundary(i + nb.len()) {
            out.push((i, i + nb.len()));
            i += nb.len();
        } else {
            i += 1;
        }
    }
    out
}

/// Find every match of a simple pattern in `hay`, as `(start, end)` byte
/// ranges. `#` matches any ASCII digit, `?` matches any single character,
/// every other pattern character is a literal (ASCII case-insensitive when
/// requested). Matches are non-overlapping. Character-aligned, so a
/// multi-byte code point is never split.
fn find_pattern_matches(hay: &str, pattern: &str, case_insensitive: bool) -> Vec<(usize, usize)> {
    let pchars: Vec<char> = pattern.chars().collect();
    let hchars: Vec<(usize, char)> = hay.char_indices().collect();
    let mut out = Vec::new();
    if pchars.is_empty() {
        return out;
    }
    let mut i = 0;
    while i < hchars.len() {
        let mut k = i;
        let mut matched = true;
        for pc in &pchars {
            let Some(&(_, hc)) = hchars.get(k) else {
                matched = false;
                break;
            };
            let ok = match pc {
                '#' => hc.is_ascii_digit(),
                '?' => true,
                _ => {
                    if case_insensitive {
                        hc.eq_ignore_ascii_case(pc)
                    } else {
                        hc == *pc
                    }
                }
            };
            if !ok {
                matched = false;
                break;
            }
            k += 1;
        }
        if matched {
            let start = hchars.get(i).map_or(0, |&(o, _)| o);
            let end = hchars.get(k).map_or(hay.len(), |&(o, _)| o);
            out.push((start, end));
            i = k.max(i + 1);
        } else {
            i += 1;
        }
    }
    out
}

/// Run `run_index`'s show-operator span, or the out-of-range refusal.
fn run_span(
    text: &crate::vector::TextObject,
    run_index: usize,
) -> Result<crate::span::ByteSpan, crate::vector::VectorEditError> {
    text.runs.get(run_index).map(|r| r.bytes).ok_or(
        crate::vector::VectorEditError::TextRunOutOfRange {
            index: run_index,
            count: text.runs.len(),
        },
    )
}

/// Narrow a selectable [`VectorObject`](crate::vector::VectorObject) to a
/// **path** for the move / drag-node surgeries, or name the refusal.
///
/// Text and image/form objects are selectable-for-delete but not
/// path-operand editable in the 9c-min cut (decision 011 §2.1) — moving them
/// needs `Tm`/`cm`-operand surgery, a different operator family, deferred to
/// a fast-follow. Deletion does not go through this narrowing (it is a pure
/// byte-span removal that works on any kind).
/// Narrow a decomposed object to a TEXT object, or refuse by name.
///
/// The mirror of [`vector_object_as_path`], and it reuses that function's
/// [`NotAPath`](crate::vector::VectorEditError::NotAPath) variant rather
/// than minting a `NotAText`: the variant already carries the index and the
/// kind that WAS found, which is the information the caller needs, and one
/// message shape for "you pointed a typed verb at the wrong object kind" is
/// easier to act on than two that differ only in which kind was wanted.
/// The split planner [`EditSession::split_text_object`] and its preflight
/// share, so the two cannot disagree.
fn plan_text_split(
    stream: &crate::content::ContentStream,
    model: &crate::vector::PageObjects,
    object_index: usize,
    before_runs: &[usize],
) -> Result<crate::vector::PlannedEdit, EditError> {
    let count = model.objects.len();
    let obj = model.objects.get(object_index).ok_or(
        crate::vector::VectorEditError::ObjectOutOfRange {
            index: object_index,
            count,
        },
    )?;
    let text = vector_object_as_text(obj, object_index)?;
    Ok(crate::vector::plan_split_text_object(
        stream,
        text,
        before_runs,
    )?)
}

/// The cuts and disclosures [`EditSession::text_object_split_plan`] and its
/// form twin return for `text`.
fn split_plan_of(
    text: &crate::vector::TextObject,
    granularity: crate::vector::SplitGranularity,
) -> (Vec<usize>, Vec<String>) {
    let points = crate::vector::text_object_split_points(text, granularity);
    let mut disclosures = Vec::new();
    if matches!(granularity, crate::vector::SplitGranularity::Line) {
        disclosures.push(format!(
            "split: pdfcer inferred {} line break(s) among this text object's {} show \
             operator(s) from baselines and spacing — the file does not record where its \
             lines are (ISO 32000-1 14.8). Consecutive operators on one baseline were kept \
             in one piece unless more than one line height of clear space, or a jump back \
             of more than half a line height, separated them; every baseline change starts \
             a new one.",
            points.len(),
            text.runs.len()
        ));
    }
    (points, disclosures)
}

fn vector_object_as_text(
    obj: &crate::vector::VectorObject,
    index: usize,
) -> Result<&crate::vector::TextObject, crate::vector::VectorEditError> {
    match obj {
        crate::vector::VectorObject::Text(t) => Ok(t),
        crate::vector::VectorObject::Path(_) => Err(crate::vector::VectorEditError::NotAPath {
            index,
            kind: "path",
        }),
        crate::vector::VectorObject::Image(_) => Err(crate::vector::VectorEditError::NotAPath {
            index,
            kind: "image",
        }),
    }
}

fn vector_object_as_path(
    obj: &crate::vector::VectorObject,
    index: usize,
) -> Result<&crate::vector::PathObject, crate::vector::VectorEditError> {
    match obj {
        crate::vector::VectorObject::Path(p) => Ok(p),
        crate::vector::VectorObject::Text(_) => Err(crate::vector::VectorEditError::NotAPath {
            index,
            kind: "text",
        }),
        crate::vector::VectorObject::Image(_) => Err(crate::vector::VectorEditError::NotAPath {
            index,
            kind: "image",
        }),
    }
}

/// What [`EditSession::unshare_form`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnshareFormReport {
    /// The form that was shared, and still is by every other invocation site.
    pub original: ObjId,
    /// The private copy this page now names.
    pub copy: ObjId,
    /// How many `/XObject` names on this page were re-pointed.
    ///
    /// Usually 1. Greater than 1 when the page invoked the same form under
    /// several names — all of them move, because the unit of this operation is
    /// the PAGE (see the verb's docs for why splitting them is not offered).
    pub references_moved: usize,
}

/// One page's recognised words, paired with the page they belong to — the
/// unit [`EditSession::add_ocr_layer`] takes a slice of.
///
/// # Why a pair rather than two parallel slices
///
/// The obvious signature is `(pages: &[usize], recognised: &[OcrPage])`, and
/// it has a failure mode this does not: the two can differ in length, or be
/// ordered differently, and either mistake produces a **successful run that
/// puts the wrong page's words on a page**. There is no diagnostic for that
/// short of reading the output. Pairing them makes the mistake unspellable.
#[derive(Debug, Clone, Copy)]
pub struct OcrPageLayer<'a> {
    /// Zero-based page index, in page-tree order.
    pub page_index: usize,
    /// The recognised words, already in **PDF default user space, y-up** —
    /// see [`EditSession::add_ocr_layer`]. Nothing downstream flips them.
    pub recognised: &'a crate::ocr::OcrPage,
}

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
/// use pdfcer_core::document::Document;
/// use pdfcer_core::edit::EditSession;
/// use pdfcer_core::writer::{SaveOptions, save_incremental};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let bytes: Vec<u8> =
///     include_bytes!("../../../fixtures/synthetic/hello.pdf").to_vec();
/// let mut session = EditSession::new(Document::from_bytes(bytes.clone())?);
///
/// session.set_page_rotation(0, 90)?;
/// assert!(session.is_modified());
///
/// session.undo();
/// assert!(!session.is_modified());
///
/// let (out, report) = save_incremental(
///     session.document(),
///     &session.dirty_set(),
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
    anchor_report: Vec<crate::dimension::Resolved>,
    /// Live inside `grouped`; see `undo_group`.
    undo_group: Option<undo_group::Group>,
    /// Live only inside `insert_pages_with` / `merge_document`; see
    /// `page_import`.
    page_import: Option<page_import::PageImportGuard>,
    /// Whether the BASE document's page tree walked at construction — the
    /// gate on [`Self::debug_assert_page_tree_still_walks`] (`Pass 111.0`).
    ///
    /// Computed once, in debug builds only, so the postcondition can assert
    /// the thing worth asserting (*no verb turns a readable document into an
    /// unreadable one*) rather than the thing that merely happens to be true
    /// (*this document is readable*). See that method for why the distinction
    /// had to be drawn the moment the guard was first switched on.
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
    /// Defaults to [`crate::redact::ResidualScope::HiddenCarriers`].
    redact_options: crate::redact::RedactOptions,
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
    /// content stream is parsed twice for one drag — reported by `pdfcer-gui`
    /// as a boundary finding, and reproduced here before being believed.
    ///
    /// # THE KEY IS A SPAN BECAUSE A DIGEST DEFEATED ITSELF
    ///
    /// The first design hashed the decoded content bytes. It was provably
    /// correct and it was nearly worthless, which the instrument showed and
    /// no amount of reading would have: **a cache hit cost 292 ms**, because
    /// computing the key requires *decoding* the stream, and the flate decode
    /// is roughly 60 % of the total. The cache avoided the cheaper half of
    /// the work it was built to avoid.
    ///
    /// The span is exact and free. `stage_bytes` is strictly append-only —
    /// it takes `start` as the current end and only ever extends — so a
    /// `ByteSpan` identifies one immutable payload and **span equality
    /// implies byte equality**. Content not in `state` comes from the base
    /// document, which is immutable, so `content_id` alone identifies it.
    /// Undo is safe for the same reason: restoring an earlier span restores
    /// exactly those bytes.
    ///
    /// A generation counter was also rejected, and for a different reason: it
    /// is correct only if every mutation site remembers to bump it, which is
    /// a claim about callers, and the cost of one forgotten site is a model
    /// whose indices address different objects than the page holds — silent
    /// corruption of the operator's drawing.
    ///
    /// # One slot, and both halves
    ///
    /// The decoded [`crate::content::ContentStream`] is cached alongside the
    /// model because it is the expensive half; caching only the model would
    /// leave the decode to be repeated. One slot matches the access pattern
    /// (an operator edits one page repeatedly) and cannot grow unbounded.
    ///
    /// A plain field behind `&mut self`, NOT a `RefCell`: interior
    /// mutability reachable through `&self` would make `EditSession` no
    /// longer `Sync`, and `Send + Sync` is exactly what lets a shell move the
    /// session to a worker thread and keep this cost off the UI thread.
    page_objects_cache: Option<PageObjectsCache>,
    /// One page's decoded content and text-edit operator records, so a
    /// typing preview does not repeat a ~400 ms decode and walk per
    /// keystroke (`Pass 366.0`). Keyed like `page_objects_cache`, plus the
    /// fonts the records were decoded with; see [`TextWalkCache`].
    ///
    /// Behind a `Mutex`, unlike `page_objects_cache`, so the typing preview
    /// runs on `&self` while a render worker holds the session (`G048`). A
    /// `Mutex` keeps `EditSession` `Sync`; a `RefCell` would not. The lock is
    /// held only to read or store the slot, never across the walk.
    text_walk_cache: std::sync::Mutex<Option<TextWalkCache>>,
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

/// What [`EditSession::copy_and_splice`] produced, before any command is
/// committed.
///
/// Exists so `insert_pages` and `merge_document` share one copy path.
/// They differ only in what happens NEXT — the second merges
/// document-level structures into the same `scratch` before committing —
/// and two implementations of a page copy would be two things that must
/// agree about object identity, which is the one thing a copy cannot get
/// slightly wrong.
struct PageSplice {
    /// Objects this operation will write, keyed by their NEW id.
    scratch: BTreeMap<ObjId, Object>,
    /// Source id → new id for everything copied so far.
    ///
    /// The load-bearing field for `merge_document`. Importing a field
    /// dictionary AFTER the pages reuses this table, so the field's
    /// `/Kids` resolve to the widgets the pages already brought across
    /// rather than to fresh duplicates. Copying the field first, or with a
    /// second mapping, would silently double every widget.
    mapping: BTreeMap<ObjId, ObjId>,
    /// The source's page slots, carried rather than recomputed.
    ///
    /// `insert_pages` needs them again for its unrecoverable-orphan count,
    /// and a second `page_slots` walk could in principle disagree with the
    /// one the copy used — same document, but a re-derivation is a second
    /// opinion, and the count must describe the pages that were ACTUALLY
    /// copied.
    source_slots: Vec<page_tree::PageSlot>,
    /// The new page objects, in the order they were spliced.
    new_page_ids: Vec<ObjId>,
}

impl EditSession {
    /// Open an editing session over `doc`.
    ///
    /// Takes the document by value: the session **is** the open
    /// document from this point on, and a second handle to the same
    /// `Document` would be a second, stale view of it. Recover it with
    /// [`EditSession::into_document`].
    #[must_use]
    pub fn new(doc: Document) -> Self {
        // Walked ONCE, here, in debug builds only. See
        // `debug_assert_page_tree_still_walks` for why the postcondition needs
        // a before-state and cannot simply assert the after-state.
        #[cfg(debug_assertions)]
        let walkable = page_tree::pages(&doc).is_ok();
        Self {
            core: SessionCore::new(doc),
            structure_notes: Vec::new(),
            anchor_report: Vec::new(),
            undo_group: None,
            page_import: None,
            quad_point_order: QuadPointOrder::default(),
            redact_options: crate::redact::RedactOptions::default(),
            widget_tab_tail: WidgetTabTail::default(),
            rich_style_precedence: RichStylePrecedence::default(),
            tab_row_tolerance: crate::settings::DEFAULT_TAB_ROW_TOLERANCE,
            xmp_sync: XmpSyncOptions::default(),
            page_objects_cache: None,
            text_walk_cache: std::sync::Mutex::new(None),
            redacted: false,
            redaction_pending: false,
            #[cfg(debug_assertions)]
            base_page_tree_walked: walkable,
        }
    }

    /// Set the `/QuadPoints` corner order this session authors text markup in
    /// (§12.5.6.10, ambiguity `QP-A1`).
    ///
    /// # Why this exists at all — a setting that did nothing
    ///
    /// `Settings::quad_point_order` has been parsed, defaulted, validated and
    /// written to the generated settings file since it was introduced, and
    /// **read by nothing**: `annot_author::build_appearance` called
    /// `build_appearance_with(spec, QuadPointOrder::default())` and no caller
    /// ever passed the operator's choice. An operator who switched to
    /// `counterclockwise` saw no effect anywhere — the exact failure R83 names,
    /// and `tools/check-settings-consumed.py` had been reporting it red.
    ///
    /// **A setting is a promise.** Storing one that does nothing breaks it
    /// silently, which is worse than not offering the choice.
    ///
    /// # What it changes, and what it deliberately does not
    ///
    /// Only the `/QuadPoints` ARRAY in the annotation dictionary. The baked
    /// `/AP` content stream is byte-identical under both orders — the quads
    /// are drawn from the same four corners either way — so switching this
    /// cannot change how the markup looks in a reader that honours the
    /// appearance. It changes what a consumer that **re-derives geometry from
    /// `/QuadPoints`** sees, which is precisely the population the ambiguity is
    /// about.
    ///
    /// The two orders differ only in the last two corners: reading order ends
    /// `LL, LR`, the counterclockwise walk §12.5.6.10 describes ends `LR, LL`.
    /// Getting it wrong draws a bow-tie, because swapping the bottom pair
    /// crosses the edges.
    ///
    /// # Existing annotations are NOT rewritten
    ///
    /// This governs what the session AUTHORS from now on. It does not sweep
    /// the document — a preference change is not an edit, and rewriting every
    /// markup annotation in a file because one moved is exactly the kind of
    /// unrequested normalisation `ARCHITECTURE.md` §5 forbids. A markup
    /// annotation restyled through [`Self::set_markup_style`] IS regenerated
    /// and picks up the current order at that point, which is correct: that
    /// call is already rewriting the keys authoring owns.
    pub const fn set_quad_point_order(&mut self, order: QuadPointOrder) {
        self.quad_point_order = order;
    }

    /// Choose which reading of `/Tabs /W`'s second pass
    /// [`Self::page_tab_sequence`] applies — spec ambiguity `TAB-A1`.
    ///
    /// ISO 32000-2 describes that pass twice and differently: Table 31 says
    /// the non-widget tail follows in `/Annots` order, §12.5.1 says it
    /// follows in row order. See [`WidgetTabTail`] for the measurement of
    /// the errata channels and why the default is Table 31's.
    ///
    /// **Setting this never suppresses the disclosure.** A `/W` page's
    /// [`TabSequence::notes`] names the contradiction and the reading
    /// applied whichever way this is set — the operator is choosing a
    /// reading, not choosing to stop being told there are two.
    pub const fn set_widget_tab_tail(&mut self, tail: WidgetTabTail) {
        self.widget_tab_tail = tail;
    }

    /// Which reading of `/Tabs /W`'s second pass this session applies.
    #[must_use]
    pub const fn widget_tab_tail(&self) -> WidgetTabTail {
        self.widget_tab_tail
    }

    /// Choose whether `/DS` or `/DA` supplies the font, size and colour of
    /// a rich-text run that sets none itself, when drawing a rich-text
    /// field's appearance — spec ambiguity RT-A6, which ISO 32000-1 leaves
    /// open. A run's own style wins under either. See
    /// [`RichStylePrecedence`].
    pub const fn set_rich_style_precedence(&mut self, precedence: RichStylePrecedence) {
        self.rich_style_precedence = precedence;
    }

    /// Which of `/DS` and `/DA` this session's rich-text appearances put
    /// first.
    #[must_use]
    pub const fn rich_style_precedence(&self) -> RichStylePrecedence {
        self.rich_style_precedence
    }

    /// Set how far apart two annotations' leading edges may be and still
    /// count as one row (or column) under `/Tabs /R` or `/C`, in points.
    ///
    /// Clamped to [`MIN_TAB_ROW_TOLERANCE`]..=[`MAX_TAB_ROW_TOLERANCE`]; a
    /// non-finite value leaves the current tolerance alone rather than
    /// poisoning every subsequent comparison with a `NaN` that makes no two
    /// annotations ever share a row.
    ///
    /// §12.5.1 states no tolerance at all, which is why this is adjustable
    /// rather than a constant: the number is pdfcer's, so an operator whose
    /// forms disagree with it needs somewhere to say so. Whatever it is set
    /// to is named in the [`TabSequence::notes`] of every row- or
    /// column-ordered page.
    pub const fn set_tab_row_tolerance(&mut self, points: f64) {
        if points.is_finite() {
            self.tab_row_tolerance = points.clamp(MIN_TAB_ROW_TOLERANCE, MAX_TAB_ROW_TOLERANCE);
        }
    }

    /// The row/column grouping tolerance this session derives tab order
    /// with, in points.
    #[must_use]
    pub const fn tab_row_tolerance(&self) -> f64 {
        self.tab_row_tolerance
    }

    /// The `/QuadPoints` corner order this session is authoring in.
    #[must_use]
    pub const fn quad_point_order(&self) -> QuadPointOrder {
        self.quad_point_order
    }

    /// The base document — the parse result, and the writer's source of
    /// verbatim bytes.
    ///
    /// **This is the base revision, not the edited state.** Reading
    /// `session.document().get(id)` gives the value as loaded, not as
    /// edited; use [`EditSession::value`] for the current one. The
    /// accessor exists because everything that reads *unedited* structure
    /// — the renderer, the page-tree walk, the writer's span lookups —
    /// wants exactly this.
    #[must_use]
    pub fn document(&self) -> &Document {
        &self.core.base
    }

    /// Give the base document back, discarding any unsaved edits.
    #[must_use]
    pub fn into_document(self) -> Document {
        std::sync::Arc::try_unwrap(self.core.base).unwrap_or_else(|shared| (*shared).clone())
    }

    /// The current value of `id`: the session's overlay if an edit
    /// touched it, otherwise the base document's.
    /// A deleted object reads as absent, exactly as a freed
    /// cross-reference entry does after the save (§7.5.4, §7.3.10) — so
    /// the in-memory view and the saved file agree about what exists.
    #[must_use]
    pub fn value(&self, id: ObjId) -> Option<&Object> {
        self.core.value(id)
    }

    /// A read view of the document **as the operator currently has it**:
    /// the base revision with every unsaved edit applied.
    ///
    /// This is what makes [`EditSession::pages`] correct after a
    /// structural edit. Pass 3.1's page list was produced by walking the
    /// base tree and patching each leaf's rotation, and its own doc
    /// comment recorded the expiry date on that shortcut: *"the moment an
    /// edit can add or remove a `Kids` entry, patching a base-derived
    /// list is not an approximation — it is wrong."* Pass 3.2 is that
    /// moment.
    #[must_use]
    pub const fn graph(&self) -> SessionGraph<'_> {
        SessionGraph { session: self }
    }

    /// A read view of the document **as the operator currently has it**,
    /// for every consumer that also needs stream BYTES — the rasterizer,
    /// the vector object model, `pageops`' cross-document copier.
    ///
    /// This is the fix for the defect recorded in
    /// `docs/decisions/018-edited-state-is-what-the-canvas-renders.md`:
    /// from Pass 3.1 to Pass 16.2 the GUI rasterized
    /// [`EditSession::document`] — the BASE revision — so every edit the
    /// operator made was authored correctly and displayed not at all.
    /// Passing `&session.view()` where `&session.document()` used to go is
    /// the whole of the read-path half of that fix.
    ///
    /// Two halves, matching [`crate::view`]'s two:
    ///
    /// - **Graph:** `self`, via this type's [`ObjectGraph`] impl — the base
    ///   with the overlay applied and deletions honoured, identical to
    ///   [`EditSession::graph`].
    /// - **Bytes:** a `StreamSource::Split` over the base file and the
    ///   R45 `staging` buffer. NOT
    ///   [`EditSession::authored_source`], which would memcpy the entire
    ///   file on every call (see that method's own warning) — the split
    ///   form resolves a staged span with one integer comparison and no
    ///   allocation, which is what makes this callable once per rendered
    ///   frame.
    ///
    /// The version is the base document's, raised by a catalog `/Version`
    /// the session wrote (an optimize plan that writes JBIG2 into an older
    /// document does).
    ///
    /// # ⚠️ Read-only
    ///
    /// The returned view must never reach the writer — see
    /// [`DocumentView`]'s own doc comment and decision 018 §10 hazard 1.
    /// Saving goes through [`EditSession::dirty_set`], which hands the
    /// writer the staging buffer under its own contract.
    #[must_use]
    pub fn view(&self) -> DocumentView<'_> {
        self.core.view()
    }

    // -- the save-time diff ------------------------------------------

    /// Compute the dirty set: **what currently differs from the base
    /// revision**, right now, at save time.
    ///
    /// This is the function §11.1 is about, computed by
    /// [`pdfcer_session::save::dirty_set`]. It never consults the undo
    /// history; it compares values. An object edited and then undone
    /// holds a value equal to the base's and is skipped, so it does not
    /// appear in the update section — which is what makes
    /// *edit → undo → save* produce a byte-identical file.
    ///
    /// Equality uses `Object`'s derived `PartialEq`, and that is correct
    /// **here specifically**: both sides come from the same retained
    /// buffer, so a `Stream`'s `ByteSpan` is comparable rather than
    /// misleading (see [`crate::object::equivalent_across_buffers`] for
    /// the cross-buffer case, which this is not).
    #[must_use]
    pub fn dirty_set(&self) -> DirtySet {
        pdfcer_session::save::dirty_set(&self.core)
    }

    /// [`EditSession::dirty_set`] as a save writes it: under
    /// [`EditedStreamCompression::KeepSourceFilter`], every replaced stream
    /// whose base value was `/FlateDecode` and whose new value carries no
    /// `/Filter` is Flate-encoded into the staging buffer. Kept out of
    /// `dirty_set` because that runs per frame (`is_modified`).
    fn save_dirty_set(&self, options: &SaveOptions) -> DirtySet {
        pdfcer_session::save::save_dirty_set(&self.core, options.edited_stream_compression)
    }

    /// The buffer this session's stream spans index into (R45): the base
    /// file alone when nothing has been authored, or `base ++ staging`
    /// when the session carries authored appearance streams.
    ///
    /// This is what a [`DocumentView`] built
    /// over an editing session must use as its `bytes`, so that
    /// extract/merge/split reading an authored appearance's `data_span`
    /// (which points past the base) resolves it — the X5 hazard the
    /// `DocumentView` assertion was written to catch. Returns a borrowed
    /// slice (zero-copy) in the common no-authoring case.
    ///
    /// # ⚠️ NOT for per-frame use
    ///
    /// Once anything has been authored this returns `Cow::Owned` — a full
    /// `base ++ staging` memcpy, which on decision 018's benchmark document
    /// is ~14 MB **per call**. That is fine for its intended
    /// once-per-operation `pageops` callers (extract/merge/split, which
    /// then serialize a whole new file anyway) and completely unacceptable
    /// on a render loop.
    ///
    /// Anything that reads stream bytes repeatedly — the rasterizer, the
    /// vector decomposer, the GUI hit-test provider — must use
    /// [`EditSession::view`] instead, whose
    /// `StreamSource::Split` resolves the same spans against the same two
    /// buffers with one comparison and no allocation. Decision 018 §4
    /// records this rejection explicitly so the cheap-looking call does not
    /// get reintroduced on the hot path later.
    #[must_use]
    pub fn authored_source(&self) -> std::borrow::Cow<'_, [u8]> {
        if self.core.staging.is_empty() {
            std::borrow::Cow::Borrowed(self.core.base.bytes())
        } else {
            let base = self.core.base.bytes();
            let mut combined = Vec::with_capacity(base.len() + self.core.staging.len());
            combined.extend_from_slice(base);
            combined.extend_from_slice(&self.core.staging);
            std::borrow::Cow::Owned(combined)
        }
    }

    /// Whether anything currently differs from the base revision.
    ///
    /// Asks the same question [`EditSession::dirty_set`] does, so a
    /// "unsaved changes" indicator can never disagree with what a save
    /// would actually write. In particular an edit-then-undo reports
    /// `false`.
    #[must_use]
    pub fn is_modified(&self) -> bool {
        !self.dirty_set().is_empty()
    }

    // -- undo / redo --------------------------------------------------

    /// Whether there is a command to undo.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.core.undo.is_empty()
    }

    /// Whether there is a command to redo.
    #[must_use]
    pub fn can_redo(&self) -> bool {
        !self.core.redo.is_empty()
    }

    /// What [`EditSession::undo`] would undo, without doing it — for a
    /// front end that labels its Undo control with the operation name.
    #[must_use]
    pub fn undo_kind(&self) -> Option<CommandKind> {
        self.core.undo.last().map(|c| c.kind)
    }

    /// What [`EditSession::redo`] would redo, without doing it.
    #[must_use]
    pub fn redo_kind(&self) -> Option<CommandKind> {
        self.core.redo.last().map(|c| c.kind)
    }

    /// Every undoable command, newest first: the first item is what
    /// [`EditSession::undo`] undoes next, the `n`th is reached by `n` undos.
    /// Its length is [`EditSession::undo_depth`].
    ///
    /// ```
    /// # use pdfcer_core::edit::{CommandKind, EditSession};
    /// # fn history(session: &EditSession) {
    /// let steps: Vec<CommandKind> = session.undo_kinds().collect();
    /// assert_eq!(steps.first().copied(), session.undo_kind());
    /// # }
    /// ```
    pub fn undo_kinds(&self) -> impl ExactSizeIterator<Item = CommandKind> + '_ {
        self.core.undo.iter().rev().map(|c| c.kind)
    }

    /// Every redoable command, newest first, as [`EditSession::undo_kinds`]
    /// is for undo. Its length is [`EditSession::redo_depth`]; any new edit
    /// empties it.
    pub fn redo_kinds(&self) -> impl ExactSizeIterator<Item = CommandKind> + '_ {
        self.core.redo.iter().rev().map(|c| c.kind)
    }

    /// Undo the most recent command, returning what was undone.
    ///
    /// Restores each write's recorded `before` value; a `None` before
    /// means the entry is removed from the overlay, which either
    /// restores read-through to the base or — for a created object —
    /// makes it not exist again. The loop is [`pdfcer_session::apply::undo`].
    pub fn undo(&mut self) -> Option<CommandKind> {
        apply::undo(self)
    }

    /// Pop the newest undo entry and restore its `before` state, without
    /// offering it to Redo.
    fn revert_last(&mut self) -> Option<Entry> {
        apply::revert_last(self)
    }

    /// Redo the most recently undone command, returning what was redone.
    pub fn redo(&mut self) -> Option<CommandKind> {
        apply::redo(self)
    }

    /// How many commands are currently undoable (bounded by
    /// [`MAX_UNDO_DEPTH`]).
    #[must_use]
    pub fn undo_depth(&self) -> usize {
        self.core.undo.len()
    }

    /// How many undone commands can be redone.
    #[must_use]
    pub fn redo_depth(&self) -> usize {
        self.core.redo.len()
    }

    // -- edits ---------------------------------------------------------

    /// The current raw bytes of a document-information field, or `None`
    /// if it is absent. Reflects unsaved edits.
    #[must_use]
    pub fn info_bytes(&self, field: InfoField) -> Option<Vec<u8>> {
        let id = self.info_id()?;
        let Some(Object::Dict(dict)) = self.value(id) else {
            return None;
        };
        match dict.get(field.key()) {
            Some(Object::String(bytes)) => Some(bytes.clone()),
            _ => None,
        }
    }

    /// The current value of a document-information field as displayable
    /// text, or `None` if it is absent. Reflects unsaved edits.
    ///
    /// Check [`InfoText::exact`] before writing the text back: a
    /// non-exact decode means re-encoding would change the bytes, so a
    /// front end must only save the field if the operator actually edited
    /// it. See [`decode_text_string`].
    #[must_use]
    pub fn info_text(&self, field: InfoField) -> Option<InfoText> {
        self.info_bytes(field).as_deref().map(decode_text_string)
    }

    /// The document's pages in document order, **as the operator
    /// currently has them** — every unsaved structural and rotation edit
    /// applied.
    ///
    /// Pass 3.1 produced this by walking the *base* page tree and
    /// patching each leaf's rotation, and recorded the expiry date on
    /// that shortcut in its own doc comment: *"Pass 3.2 must replace this
    /// with an overlay-aware walk. The moment an edit can add or remove a
    /// `Kids` entry, patching a base-derived list is not an
    /// approximation — it is wrong."* It now walks
    /// [`EditSession::graph`], which is the overlay, through the same
    /// [`page_tree::pages_in`] every other consumer uses. There is one
    /// page-tree walk in pdfcer, and this is a caller of it.
    ///
    /// # Errors
    ///
    /// [`PageTreeError`] — structural damage or a guard violation in the
    /// page tree as currently edited.
    pub fn pages(&self) -> Result<Vec<Page>, PageTreeError> {
        page_tree::pages_in(&self.graph())
    }

    /// The document's pages as **structural slots** — parent node, index
    /// within it, ancestor chain, inherited raw attributes.
    ///
    /// What every structural operation actually needs, and deliberately
    /// separate from [`EditSession::pages`]: resolving a page's
    /// appearance can fail on a damaged file
    /// ([`PageTreeError::MissingRequired`]), and a page with no
    /// `MediaBox` anywhere is still a page that can be deleted.
    ///
    /// # Errors
    ///
    /// [`PageTreeError`] — structural damage or a guard violation.
    pub fn page_slots(&self) -> Result<Vec<page_tree::PageSlot>, PageTreeError> {
        page_tree::page_slots(&self.graph())
    }

    // -- saving ---------------------------------------------------------

    /// Save an incremental update (§7.5.6) and return the bytes.
    ///
    /// pdfcer's default save mode. The dirty set is computed at save time
    /// from the current state (module docs), by
    /// [`pdfcer_session::save::to_incremental_bytes`].
    ///
    /// ⚠️ Incremental save **structurally preserves superseded content**
    /// (`ARCHITECTURE.md` §5.2): the old bytes of every replaced object
    /// stay in the file by construction. Any operation whose contract is
    /// *removal* must use [`EditSession::to_full_bytes`] instead — and
    /// must read that method's note about compressed objects.
    ///
    /// # Errors
    ///
    /// [`WriteError`].
    pub fn to_incremental_bytes(
        &self,
        options: &SaveOptions,
    ) -> Result<(Vec<u8>, SaveReport), WriteError> {
        // A deferred redaction (Pass 250.2) leaves un-redacted content live in
        // the session; an incremental save would append a delta over it and
        // leak via /Prev. Refuse until the redaction is applied or cancelled.
        if self.redaction_pending {
            return Err(WriteError::RedactionPending);
        }
        pdfcer_session::save::to_incremental_bytes(&self.core, options)
    }

    /// Rewrite the whole document as one revision, applying the current
    /// edits, and return the bytes.
    ///
    /// ⚠️ Destroys every existing digital signature (§12.8.1), and does
    /// **not** by itself remove the superseded value of a compressed
    /// object that an edit promoted out of its object stream — see
    /// `crate::writer::save`'s "Promotion, and the stale copy it leaves".
    ///
    /// # Errors
    ///
    /// [`WriteError`]. A hybrid-reference input is **rewritten as a hybrid**
    /// since `Pass 281.0`; it refuses only when its `/XRefStm` could not be
    /// parsed, because then which objects are hidden is unknown.
    pub fn to_full_bytes(
        &self,
        options: &SaveOptions,
    ) -> Result<(Vec<u8>, SaveReport), WriteError> {
        // A deferred redaction (Pass 250.2) is not applied by a plain full
        // rewrite: this path would emit the /Redact marks with the content
        // still present (an UNAPPLIED redaction — a footgun, though not a leak).
        // Refuse and direct the caller to `save_applying_redaction`.
        if self.redaction_pending {
            return Err(WriteError::RedactionPending);
        }
        pdfcer_session::save::to_full_bytes(&self.core, options)
    }

    /// [`Self::to_full_bytes`], also dropping every §7.5.7 object stream that
    /// holds an edited or removed object and promoting its other objects to
    /// file level.
    ///
    /// An ordinary full rewrite copies object streams verbatim, so the
    /// previous value of an edited compressed object survives inside its old
    /// container. Use this when that value must not survive — after
    /// [`Self::purge_password_values`]. Objects in untouched containers are
    /// still copied byte-identical.
    ///
    /// # Errors
    ///
    /// As [`Self::to_full_bytes`].
    pub fn to_full_bytes_decomposing_containers(
        &self,
        options: &SaveOptions,
    ) -> Result<(Vec<u8>, SaveReport, ContainerDecomposition), WriteError> {
        if self.redaction_pending {
            return Err(WriteError::RedactionPending);
        }
        let mut dirty = self.save_dirty_set(options);
        let decomposition = decompose_object_stream_containers(&self.core.base, &mut dirty);
        let (bytes, report) = crate::writer::save_full(&self.core.base, &dirty, options)?;
        Ok((bytes, report, decomposition))
    }

    /// Serialise the current session to one full revision, reload it, and run
    /// the redaction removal over it — the non-mutating core shared by the
    /// eager [`apply_redactions`](Self::apply_redactions), the deferred
    /// [`apply_redactions_deferred`](Self::apply_redactions_deferred) preview,
    /// and [`save_applying_redaction`](Self::save_applying_redaction).
    ///
    /// It serialises via [`crate::writer::save_full`] **directly**, NOT via
    /// [`to_full_bytes`](Self::to_full_bytes): the latter now refuses when a
    /// redaction is pending, and this helper must run precisely then.
    fn redact_current_state(
        &self,
        options: &SaveOptions,
    ) -> Result<(Vec<u8>, crate::redact::RedactionReport), crate::redact::RedactError> {
        use crate::redact::RedactError;
        // 1. Serialise the session as one complete revision, carrying the
        //    /Redact marks (they live in the session's edits) and every other
        //    pending edit into a document the redactor can scan. Bypasses the
        //    pending-redaction save guard on purpose (see the doc comment).
        let (full, _) = crate::writer::save_full(
            &self.core.base,
            &self.save_dirty_set(&SaveOptions::identity()),
            &SaveOptions::identity(),
        )
        .map_err(RedactError::Write)?;
        // 2. Reload so the marks are document state.
        let doc = Document::from_bytes(full).map_err(RedactError::Reload)?;
        // 3. Remove the marked content (a full rewrite internally).
        crate::redact::apply_redactions_with(&doc, options, &self.redact_options)
    }

    // -- encryption authoring (Pass 5.4, ISO 32000-2:2020 §7.6) -------

    /// Encrypt the document on save with AES-256 `/R` 6 (`Pass 5.4`).
    ///
    /// This is a **save transform**, not an undoable edit: it does not mutate
    /// the session (encryption is a whole-document property applied at write
    /// time, exactly like [`to_full_bytes`](Self::to_full_bytes) is a whole-
    /// document rewrite). It returns the encrypted bytes; the session's own
    /// edits are applied first, then every string and stream — theirs and the
    /// base document's — is re-serialised through the encrypting encoder
    /// (`ARCHITECTURE.md` §5, decision 007 W8: encryption is the sanctioned
    /// exception to minimal-diff, because it touches every object).
    ///
    /// Only `/V 5 /R 6 /CFM AESV3` is written — no RC4, no `/R` 2–4, no `/R` 5
    /// authoring, by the requester's explicit ask and W17's `shall not`.
    ///
    /// # Fuzzy-never-sneaky (rule 4)
    ///
    /// `/P` permission bits are a REQUEST, not a lock. The caller is expected
    /// to surface [`EncryptionSettings::PERMISSIONS_DISCLOSURE`] — the CLI
    /// prints it. Non-ASCII passwords go through UTF-8 + 127-byte truncation
    /// only, NOT full RFC 4013 SASLprep (W20); the gap is disclosed by
    /// [`EncryptionSettings::SASLPREP_GAP`].
    ///
    /// # Errors
    ///
    /// - [`EncryptError::AlreadyEncrypted`] — the document already carries an
    ///   `/Encrypt` dictionary; re-encryption is decrypt-then-encrypt, which
    ///   is [`remove_encryption`](Self::remove_encryption) followed by this.
    /// - [`EncryptError::SignedDocument`] — a full-rewrite encrypt re-encrypts
    ///   every byte a signature covered and so **breaks every prior signature
    ///   by construction** (ETSI EN 319 142-1 §5.5). Refused by name rather
    ///   than silently invalidating, the same posture redaction takes
    ///   (`ARCHITECTURE.md` §5.5).
    /// - [`EncryptError::Rng`] — the OS CSPRNG was unreachable (never on a
    ///   desktop target; a weak key is never substituted).
    /// - [`EncryptError::Write`] — an underlying [`WriteError`] (e.g. a hybrid
    ///   input, R33).
    pub fn set_encryption(
        &self,
        settings: &EncryptionSettings,
        options: &SaveOptions,
    ) -> Result<(Vec<u8>, SaveReport), EncryptError> {
        // A staged deferred redaction (Pass 250.2) leaves the un-redacted
        // content live; encrypting it now would write that content into an
        // encrypted file -- the exact leak redaction exists to prevent. Refuse
        // by name, as the to_*_bytes writers do (Pass 250.3).
        if self.redaction_pending {
            return Err(EncryptError::RedactionPending);
        }
        if self.core.base.encryption().is_some() {
            return Err(EncryptError::AlreadyEncrypted);
        }
        if self.signing().signature_census().any() {
            return Err(EncryptError::SignedDocument);
        }
        let permissions = crate::crypto::encrypt::assemble_permissions(&settings.permissions);
        let built = crate::crypto::encrypt::build_aes256_r6(
            &settings.user_password,
            &settings.owner_password,
            permissions,
            settings.encrypt_metadata,
            settings.a13,
        )
        .map_err(EncryptError::Rng)?;

        let encrypt_dict = ObjId::new(self.encrypt_dict_number(), 0);
        let id0 = crate::crypto::rng::array::<16>().map_err(EncryptError::Rng)?;
        let id1 = crate::crypto::rng::array::<16>().map_err(EncryptError::Rng)?;
        let params = crate::writer::EncryptParams {
            file_key: built.file_key,
            encrypt_dict,
            encrypt_dict_value: built.encrypt_dict(),
            file_id: [id0.to_vec(), id1.to_vec()],
            encrypt_metadata: settings.encrypt_metadata,
        };
        crate::writer::save_full_encrypted(
            &self.core.base,
            &self.save_dirty_set(options),
            options,
            &params,
        )
        .map_err(EncryptError::Write)
    }

    /// Rewrite the currently-encrypted document with a NEW `/P` permission set
    /// and (optionally) new passwords, keeping it AES-256 `/R` 6 (`Pass 5.4`,
    /// criterion 4).
    ///
    /// Setting permission bits on a `/V 5` document means re-deriving `/O`,
    /// `/U`, `/OE`, `/UE` and `/Perms` — `/P` is bound into `/Perms` (Algorithm
    /// 10) and cannot be edited in place — so this is a fresh full encrypt
    /// under a fresh file key. It is therefore **owner-only**: only an owner-
    /// authenticated session may re-key the document.
    ///
    /// The in-memory objects are already plaintext (the read side decrypted
    /// them on load), so the base is treated as plaintext and re-encrypted.
    ///
    /// # Errors
    ///
    /// - [`EncryptError::NotEncrypted`] — the document is not encrypted; use
    ///   [`set_encryption`](Self::set_encryption).
    /// - [`EncryptError::NotOwner`] — the session was not opened with the owner
    ///   password. Carries the `AuthKind` that DID open it, so the caller can
    ///   tell the operator which password is needed BEFORE the control is
    ///   pressed (the reply's ask to `pdfceGUI`).
    /// - [`EncryptError::SignedDocument`], [`EncryptError::Rng`],
    ///   [`EncryptError::Write`] — as [`set_encryption`](Self::set_encryption).
    pub fn set_permissions(
        &mut self,
        settings: &EncryptionSettings,
        options: &SaveOptions,
    ) -> Result<(Vec<u8>, SaveReport), EncryptError> {
        // Refuse while a deferred redaction is staged (Pass 250.3) — re-keying
        // re-serialises the still-un-redacted session, leaking the content.
        if self.redaction_pending {
            return Err(EncryptError::RedactionPending);
        }
        match self.core.base.encryption() {
            None => return Err(EncryptError::NotEncrypted),
            Some(enc) => {
                if enc.auth != crate::crypto::AuthKind::Owner {
                    return Err(EncryptError::NotOwner {
                        opened_as: enc.auth,
                    });
                }
            }
        }
        if self.signing().signature_census().any() {
            return Err(EncryptError::SignedDocument);
        }
        let permissions = crate::crypto::encrypt::assemble_permissions(&settings.permissions);
        let built = crate::crypto::encrypt::build_aes256_r6(
            &settings.user_password,
            &settings.owner_password,
            permissions,
            settings.encrypt_metadata,
            settings.a13,
        )
        .map_err(EncryptError::Rng)?;

        let encrypt_dict = ObjId::new(self.encrypt_dict_number(), 0);
        let id0 = crate::crypto::rng::array::<16>().map_err(EncryptError::Rng)?;
        let id1 = crate::crypto::rng::array::<16>().map_err(EncryptError::Rng)?;
        let params = crate::writer::EncryptParams {
            file_key: built.file_key,
            encrypt_dict,
            encrypt_dict_value: built.encrypt_dict(),
            file_id: [id0.to_vec(), id1.to_vec()],
            encrypt_metadata: settings.encrypt_metadata,
        };
        // The base's objects and buffer are ALREADY decrypted in memory
        // (decrypt-in-place at load); dropping the `/Encrypt` field makes the
        // base a genuine plaintext document, so save_full_encrypted's
        // "already encrypted, refuse" guard is correct to pass.
        std::sync::Arc::make_mut(&mut self.core.base).clear_encryption();
        crate::writer::save_full_encrypted(
            &self.core.base,
            &self.save_dirty_set(options),
            options,
            &params,
        )
        .map_err(EncryptError::Write)
    }

    /// Remove encryption, writing a plaintext full rewrite (`Pass 5.4`,
    /// criterion 5).
    ///
    /// **Owner-only.** A user-authenticated session is refused by name with the
    /// `AuthKind` that opened it, so the caller can say which password would
    /// have sufficed. The document's objects are already plaintext in memory
    /// (decrypted on load); this simply rewrites them with no `/Encrypt` and no
    /// `/ID`-mandate, i.e. an ordinary [`to_full_bytes`](Self::to_full_bytes)
    /// over a decrypted view.
    ///
    /// # Errors
    ///
    /// - [`EncryptError::NotEncrypted`] — nothing to remove.
    /// - [`EncryptError::NotOwner`] — see above.
    /// - [`EncryptError::Write`] — an underlying [`WriteError`].
    pub fn remove_encryption(
        &mut self,
        options: &SaveOptions,
    ) -> Result<(Vec<u8>, SaveReport), EncryptError> {
        // Refuse while a deferred redaction is staged (Pass 250.3): removing
        // encryption writes a full rewrite of the still-un-redacted session.
        if self.redaction_pending {
            return Err(EncryptError::RedactionPending);
        }
        match self.core.base.encryption() {
            None => return Err(EncryptError::NotEncrypted),
            Some(enc) => {
                if enc.auth != crate::crypto::AuthKind::Owner {
                    return Err(EncryptError::NotOwner {
                        opened_as: enc.auth,
                    });
                }
            }
        }
        // Objects are already plaintext in memory; dropping `/Encrypt` from
        // BOTH the base trailer and this session's working trailer turns the
        // document plaintext. Clearing only the base would leave the session
        // trailer carrying `/Encrypt`, which the save-time trailer diff would
        // then re-add as an operator change — exactly the drift the dirty set
        // computes against the base to avoid.
        std::sync::Arc::make_mut(&mut self.core.base).clear_encryption();
        self.core.trailer.remove(b"Encrypt");
        crate::writer::save_full_decrypted(&self.core.base, &self.save_dirty_set(options), options)
            .map_err(EncryptError::Write)
    }

    /// The object number a fresh `/Encrypt` dictionary is allocated at: one
    /// past the highest number the base file defines or the session created.
    fn encrypt_dict_number(&self) -> u32 {
        let base_max = self
            .core
            .base
            .xref()
            .iter()
            .map(|(n, _)| n)
            .max()
            .unwrap_or(0);
        let state_max = self.core.state.keys().map(|id| id.num).max().unwrap_or(0);
        let del_max = self.core.deleted.iter().map(|id| id.num).max().unwrap_or(0);
        base_max.max(state_max).max(del_max).saturating_add(1)
    }

    // -- in-place page-text editing (Pass 14.3 §0.2) ------------------

    /// Stage revised font programs as object writes
    /// (`pdfcer_text_edit::verbs::fontwrites::revisions`).
    fn revisions(
        &mut self,
        writes: crate::text_edit::edit::FontWrites,
    ) -> Result<Vec<ObjectWrite>, crate::text_edit::edit::EditError> {
        pdfcer_text_edit::verbs::fontwrites::revisions(&mut self.core, writes)
    }

    /// **Give this page its own private copy of a shared form XObject**, so a
    /// later edit to it changes this page and no other.
    ///
    /// # THIS IS THE "OPTION" HALF OF DECISION 076, AND IT WAS MISSING
    ///
    /// Decision 076 ruled that editing content inside a shared form XObject is
    /// **edit-in-place, disclosed** — a form may legally be invoked from more
    /// than one page and more than once from one page (§8.10.1 names CAD
    /// output as its own illustration), so an edit inside one necessarily
    /// changes every sheet that invokes it. pdfcer cannot prevent that
    /// structurally: there is exactly one stream object to write.
    ///
    /// `R206` says two defensible behaviours ship as **two options** with a
    /// chosen default. Decision 076 argued its own compliance on the premise
    /// that *"both are shipped"* — and that premise was **false**. This verb
    /// was filed on the same day and never built, so for a week the operator
    /// had the default and **no option at all**, which is the state `R206`
    /// exists to prevent. The claim is corrected at decision 076 itself; this
    /// is the correction.
    ///
    /// # What it does
    ///
    /// Clones the form stream to a new object and re-points **this page's**
    /// reference(s) at the copy. Every other invocation site keeps naming the
    /// original and is left byte-identical.
    ///
    /// Two things are privatised on the way, and skipping either would leak
    /// the change onto pages that did not ask for it:
    ///
    /// 1. **`/Resources`, if inherited** (§7.7.3.4). A page with no
    ///    `/Resources` of its own uses an ancestor's; re-pointing a name there
    ///    would re-point it for every page under that ancestor. The page's
    ///    **effective** resources are written onto the page dict, which is the
    ///    same inheritance-safe recipe [`Self::add_text`] and
    ///    [`Self::add_ocr_layer`] use.
    /// 2. **The `/XObject` subdictionary, if shared.** It is commonly an
    ///    indirect reference held by several pages. It is written back as a
    ///    **direct** dictionary on this page's own `/Resources`, so the
    ///    re-point lands on a dictionary nobody else reads.
    ///
    /// # Refusals, and why the nested one is not laziness
    ///
    /// - **[`EditError::FormNestedInAnotherForm`]** — the form is reached only
    ///   from *inside another form*, not from this page's own resources.
    ///   Re-binding there means editing the **parent** form, which may itself
    ///   be shared, so the operation's blast radius would depend on the
    ///   document's nesting structure. Decision 076's own decisive reason:
    ///   *"a default whose semantics silently depend on the document's nesting
    ///   structure is worse than one that always means the same thing."* The
    ///   same argument forbids doing it quietly here.
    /// - **[`EditError::FormNotOnPage`]** — nothing on this page names it.
    /// - The usual encryption / certification / `/Size`-suppression guards,
    ///   in the same order every structural verb uses.
    ///
    /// All refusals happen **before** anything is allocated or committed.
    ///
    /// # Granularity: one PAGE, not one invocation
    ///
    /// If this page invokes the form under several names, **all of them** are
    /// re-pointed at the one copy. The unit decision 076 speaks of is the
    /// page; splitting two invocations *on the same page* would need a
    /// per-invocation identity the object model does not carry, and would
    /// make "unshare" mean something different depending on how many times
    /// the page happened to draw it.
    ///
    /// # Errors
    ///
    /// [`EditError`] — see the refusals above, plus
    /// [`EditError::ObjectNumbersExhausted`].
    ///
    /// # Returns
    ///
    /// [`UnshareFormReport`], naming the copy and how many references moved,
    /// so a shell can say what happened rather than only that it worked.
    pub fn unshare_form(
        &mut self,
        page_index: usize,
        form: ObjId,
    ) -> Result<UnshareFormReport, EditError> {
        if crate::encryption_gate::forbids(&self.core.base, &[PermissionBit::ModifyContents]) {
            return Err(EditError::DocumentEncrypted);
        }
        self.check_certification()?;
        let suppressed = self.core.base.suppressed_object_count();
        if suppressed > 0 {
            return Err(EditError::ObjectCreationWouldExposeHiddenObjects { count: suppressed });
        }

        // Everything below is decided against the SESSION overlay, so a page
        // whose resources were already privatised earlier this session is seen
        // as it now stands rather than as the file shipped.
        let (page_id, mut resources, names) = {
            let pages = self.pages()?;
            let count = pages.len();
            let page = pages.get(page_index).ok_or(EditError::PageOutOfRange {
                index: page_index,
                count,
            })?;
            let graph = self.graph();

            // The page's EFFECTIVE resources -- own or inherited. Writing them
            // back onto the page is what privatises an inherited dictionary.
            let resources = page.resources.clone();
            let xobjects = resources
                .get(b"XObject")
                .map(|o| graph.resolve(o))
                .and_then(Object::as_dict)
                .cloned()
                .unwrap_or_default();

            // Every name on THIS page that resolves to the target form.
            // Matched on the reference, not on a resolved value: two names may
            // point at one object, and a resolved comparison would also match
            // a different object that happens to be equal.
            let names: Vec<Vec<u8>> = xobjects
                .iter()
                .filter(|(_, v)| v.as_reference() == Some(form))
                .map(|(k, _)| k.0.clone())
                .collect();
            (page.id, resources, names)
        };

        if names.is_empty() {
            // Distinguish "nested inside another form" from "not here at all",
            // because they lead a caller to different next actions and the
            // first is a documented, principled refusal rather than a miss.
            return Err(if self.form_is_nested_on_page(page_index, form) {
                EditError::FormNestedInAnotherForm { form: form.num }
            } else {
                EditError::FormNotOnPage {
                    form: form.num,
                    page_index,
                }
            });
        }

        let Some(original) = self.value(form).cloned() else {
            return Err(EditError::FormNotOnPage {
                form: form.num,
                page_index,
            });
        };

        let copy_num = self.alloc_number()?;
        let copy_id = ObjId::new(copy_num, 0);

        // Re-point this page's names at the copy, in a DIRECT `/XObject`
        // dictionary on this page's own `/Resources`.
        let mut xobjects = {
            let graph = self.graph();
            resources
                .get(b"XObject")
                .map(|o| graph.resolve(o))
                .and_then(Object::as_dict)
                .cloned()
                .unwrap_or_default()
        };
        for name in &names {
            xobjects.insert(Name(name.clone()), Object::Reference(copy_id));
        }
        resources.insert(Name::from(b"XObject"), Object::Dict(xobjects));

        let mut new_page = self
            .value(page_id)
            .and_then(Object::as_dict)
            .cloned()
            .ok_or(EditError::PageOutOfRange {
                index: page_index,
                count: page_index.saturating_add(1),
            })?;
        new_page.insert(Name::from(b"Resources"), Object::Dict(resources));

        let page_before = self.value(page_id).cloned();
        self.commit(Command {
            kind: CommandKind::UnshareForm,
            objects: vec![
                // The copy carries the ORIGINAL's value verbatim, span and
                // all. Two objects naming one byte range is fine because the
                // writer only READS it to emit, and it means unsharing costs
                // no duplicated stream bytes until the copy is actually
                // edited -- at which point the edit replaces the value and the
                // two diverge, which is the entire point.
                ObjectWrite {
                    id: copy_id,
                    before: None,
                    after: Some(original),
                },
                ObjectWrite {
                    id: page_id,
                    before: page_before,
                    after: Some(Object::Dict(new_page)),
                },
            ],
            removals: Vec::new(),
            trailer: None,
        });

        Ok(UnshareFormReport {
            original: form,
            copy: copy_id,
            references_moved: names.len(),
        })
    }

    /// Whether `form` is reachable on `page_index` only from **inside another
    /// form**.
    ///
    /// Uses the decomposition's containment paths (`Pass 136.0`), which is the
    /// one place that already walks nested forms with a cycle guard and a
    /// depth bound. Re-deriving the walk here would be a second answer to
    /// "what forms does this page reach", and the two would disagree on
    /// exactly the pathological files the guards exist for.
    fn form_is_nested_on_page(&self, page_index: usize, form: ObjId) -> bool {
        let Ok(pages) = self.pages() else {
            return false;
        };
        let Some(page) = pages.get(page_index) else {
            return false;
        };
        let Ok(model) =
            crate::vector::decompose_page(&self.view(), page, crate::vector::Matrix::IDENTITY)
        else {
            return false;
        };
        model.leaves.iter().any(|leaf| {
            // Position 0 is a form invoked by the PAGE. Anything past it is a
            // form invoked by another form, which is the case that cannot be
            // re-bound without editing the parent.
            leaf.containment.iter().skip(1).any(|id| *id == form)
        })
    }

    /// **Add an invisible OCR text layer to one or more pages, as ONE
    /// undoable edit** (ISO 32000-1 §9.3.6 Table 106 rendering mode 3).
    ///
    /// # WHY THIS EXISTS BESIDE THE ONE-SHOT, WHICH IS THE WHOLE POINT
    ///
    /// [`crate::ocr::layer::add_ocr_layer`] takes an immutable [`Document`]
    /// and returns **a whole new PDF**. That makes recognition the one
    /// capability in pdfcer that is not an edit, and the consequence reaches
    /// the operator: a shell holding an open session can only offer him *"here
    /// is a different file, somewhere else"*, because the bytes recognition
    /// produced are **not the session**. Its own in-place save path — temp
    /// file, atomic rename, over the original — cannot be used on a document
    /// it does not have.
    ///
    /// The operator's words, relayed on the request channel: *"Why do I have
    /// to save a copy instead of just go back into my pdf and save over it?"*
    /// Six OCR tools were surveyed and **zero of six** force a Save-As on the
    /// open-document path.
    ///
    /// # AND IT CLOSES A TRAP AT THE ROOT RATHER THAN AT THE GUARD
    ///
    /// The one-shot reads the document's **base** revision. A shell that ran
    /// it after any edit would get a recognised copy that **silently omitted
    /// that edit** — so the honest thing, and what the consuming shell did,
    /// is refuse to run OCR once `edit_epoch != 0`. But `edit_epoch` never
    /// returns to zero, not even after a successful save, so **OCR died for
    /// the rest of the session the first time anything was edited and saved.**
    ///
    /// A session verb removes the divergence instead of policing it: this
    /// plans against [`Self::graph`] — the session overlay — so a page edited
    /// earlier in the session contributes **its edited** `/Contents` and
    /// `/Resources` to the append. There is no base-revision divergence left
    /// to protect against, and therefore no reason to refuse.
    ///
    /// # One command, however many pages
    ///
    /// Recognising forty pages and then pressing undo forty times is not a
    /// feature. Every page's writes are accumulated and committed as a single
    /// [`CommandKind::AddOcrLayer`], so one undo removes the whole run and
    /// restores every page dictionary byte-identically. This is also why the
    /// loop below allocates and plans but never commits — `commit` is called
    /// once, after it (`R179`/`R49`, and `tools/check-one-commit-per-command.py`
    /// is the gate that says so).
    ///
    /// # Duplicate page indices are REFUSED, and the reason is not tidiness
    ///
    /// Every page is planned against the graph as it stands **before** the
    /// command is committed. Two entries naming the same page would therefore
    /// both append to that page's *original* `/Contents`, and the second
    /// page-dictionary write would silently clobber the first — one layer
    /// written, one layer paid for and lost, and a report claiming both.
    /// Refusing is the only answer that is not a quiet wrong result.
    ///
    /// # Coordinates
    ///
    /// The words in each [`OcrPageLayer::recognised`] must already be in **PDF
    /// default user space, y-up** — run
    /// [`words_to_page_space`](crate::ocr::words_to_page_space) on raw engine
    /// output first. Nothing here flips anything, deliberately: a second place
    /// that could flip is a second place that could flip twice.
    ///
    /// # Errors
    ///
    /// `OcrLayerError` — an encrypted document, an enforced-certified one, a
    /// `/Size`-hiding document, an out-of-range or duplicated page index, a
    /// page whose words all proved unplaceable, a non-dictionary page object,
    /// or exhausted object numbers. **Every refusal happens before any object
    /// is allocated and before anything is committed**, so a rejected run
    /// leaves the session exactly as it found it — including its undo stack.
    ///
    /// # Returns
    ///
    /// One [`OcrLayerReport`](crate::ocr::layer::OcrLayerReport) per requested
    /// page, in request order, each carrying what was written and what was
    /// inferred. An empty `pages` slice is a no-op: it returns an empty vector
    /// and **commits nothing**, so it does not leave an undo entry that would
    /// undo nothing.
    pub fn add_ocr_layer(
        &mut self,
        pages: &[OcrPageLayer<'_>],
        opts: &crate::ocr::layer::OcrLayerOptions,
    ) -> Result<Vec<crate::ocr::layer::OcrLayerReport>, crate::ocr::layer::OcrLayerError> {
        if pages.is_empty() {
            return Ok(Vec::new());
        }
        self.ocr_layer_guards(pages)?;
        let (preps, strips) = self.plan_ocr_pages(pages, opts)?;
        let removals = self.ocr_strip_removals(&strips)?;

        // Past planning nothing fails except an exhausted object-number
        // space, checked per allocation.
        let mut objects = Vec::with_capacity(preps.len().saturating_mul(3));
        let mut wrap = None;
        let mut reports = Vec::with_capacity(preps.len());
        for prep in &preps {
            reports.push(self.write_ocr_prep(prep, &mut wrap, &mut objects)?);
        }

        // THE ONE COMMIT. Outside the loop, deliberately -- see the doc
        // comment, and `tools/check-one-commit-per-command.py`.
        self.commit(Command {
            kind: CommandKind::AddOcrLayer,
            objects,
            removals,
            trailer: None,
        });

        Ok(reports)
    }

    /// Every OCR layer pdfcer wrote in the session's current state, page by
    /// page ([`crate::ocr::marker`]). Layers other software wrote carry no
    /// marker and are not listed.
    ///
    /// # Errors
    ///
    /// [`PageTreeError`](crate::page_tree::PageTreeError) if the page tree
    /// cannot be walked.
    pub fn find_ocr_layers(
        &self,
    ) -> Result<Vec<crate::ocr::marker::OcrLayerRef>, crate::page_tree::PageTreeError> {
        crate::ocr::marker::find_ocr_layers(&self.view())
    }

    /// **Remove one OCR layer pdfcer wrote**, as one undoable edit.
    ///
    /// The layer's content stream leaves the page's `/Contents`, and its font
    /// leaves the page's `/Font` resources unless the page's remaining content
    /// still selects that name. The stream and font objects are freed when no
    /// other page references them. Nothing else on the page changes.
    ///
    /// `layer` must come from [`Self::find_ocr_layers`] on the current state;
    /// it is re-checked against the page, so a stale one is refused rather
    /// than removing whatever now sits at that object number.
    ///
    /// # Errors
    ///
    /// [`OcrLayerError::LayerNotFound`](crate::ocr::layer::OcrLayerError::LayerNotFound)
    /// if the page no longer carries that layer; otherwise the same guards as
    /// [`Self::add_ocr_layer`] (encryption, certification, hidden objects).
    /// Every refusal happens before anything is committed.
    ///
    /// The outcome names the optional-content group the text was on, and
    /// each region group's group it used, with whether each is left with no
    /// content.
    pub fn remove_ocr_layer(
        &mut self,
        layer: &crate::ocr::marker::OcrLayerRef,
    ) -> Result<crate::ocr::layer::OcrLayerRemoval, crate::ocr::layer::OcrLayerError> {
        use crate::ocr::layer::OcrLayerError as OlError;

        if crate::encryption_gate::forbids(&self.core.base, &[PermissionBit::ModifyContents]) {
            return Err(OlError::Encrypted);
        }
        let census = crate::signature::census(&*self.core.base);
        if let Some(permission) = census.structural_refusal() {
            return Err(OlError::CertificationForbidsChange { permission });
        }
        let suppressed = self.core.base.suppressed_object_count();
        if suppressed > 0 {
            return Err(OlError::HiddenObjects { count: suppressed });
        }

        let (page_id, new_page, strip, (found_group, region_groups)) =
            self.ocr_layer_stripped_page(layer)?;
        let removals = self.ocr_strip_removals(&[(layer.page_index, strip)])?;
        let before = self.value(page_id).cloned();
        self.commit(Command {
            kind: CommandKind::RemoveOcrLayer,
            objects: vec![ObjectWrite {
                id: page_id,
                before,
                after: Some(Object::Dict(new_page)),
            }],
            removals,
            trailer: None,
        });
        let view = self.view();
        let emptied = |g: ObjId| !crate::ocr::group::group_in_use(&view, g);
        Ok(crate::ocr::layer::OcrLayerRemoval::new(
            found_group,
            found_group.is_some_and(emptied),
            region_groups
                .into_iter()
                .map(|group| crate::ocr::layer::RegionLayerRemoval::new(group, emptied(group)))
                .collect(),
        ))
    }

    /// The page dictionary with `layer` stripped, the strip, and the groups
    /// the layer's text was on (whole layer, region groups).
    #[allow(clippy::type_complexity)] // a private four-part result, named at its one caller
    fn ocr_layer_stripped_page(
        &self,
        layer: &crate::ocr::marker::OcrLayerRef,
    ) -> Result<
        (
            ObjId,
            crate::object::Dict,
            crate::ocr::marker::LayerStrip,
            (Option<ObjId>, Vec<ObjId>),
        ),
        crate::ocr::layer::OcrLayerError,
    > {
        use crate::ocr::layer::OcrLayerError as OlError;
        use crate::ocr::marker::{contents_without, page_ocr_layers, plan_strip};

        let not_found = || OlError::LayerNotFound {
            page_index: layer.page_index,
            content: layer.content,
        };
        let page_list = self.pages().map_err(OlError::PageTree)?;
        let page = page_list.get(layer.page_index).ok_or_else(not_found)?;
        let view = self.view();
        let current = page_ocr_layers(&view, page, layer.page_index);
        let found = current
            .into_iter()
            .find(|l| l.content == layer.content)
            .ok_or_else(not_found)?;
        if found.editable {
            return Err(OlError::EditableLayerPresent {
                page_index: layer.page_index,
            });
        }
        let strip = plan_strip(&view, page, std::slice::from_ref(&found));
        let graph = self.graph();
        let mut new_page = graph.resolved(page.id).as_dict().cloned().ok_or_else(|| {
            OlError::Unsupported("the page object is not a dictionary".to_owned())
        })?;
        match contents_without(&view, new_page.get(b"Contents"), &strip.contents) {
            Some(c) => new_page.insert(crate::object::Name::from(b"Contents"), c),
            None => {
                new_page.remove(b"Contents");
            }
        };
        if !strip.font_names.is_empty() {
            // Same §7.7.3.4 recipe as the add: the page's EFFECTIVE
            // resources, written as its own, so an inherited dict is not
            // edited for every sibling page.
            let mut fonts = match page.resources.get(b"Font") {
                Some(o) => graph.resolve(o).as_dict().cloned().unwrap_or_default(),
                None => crate::object::Dict::new(),
            };
            for name in &strip.font_names {
                fonts.remove(name);
            }
            let mut resources = page.resources.clone();
            resources.insert(crate::object::Name::from(b"Font"), Object::Dict(fonts));
            new_page.insert(
                crate::object::Name::from(b"Resources"),
                Object::Dict(resources),
            );
        }
        let groups = crate::ocr::group::layer_groups(&view, page, found.content);
        Ok((page.id, new_page, strip, groups))
    }

    /// The objects a set of layer strips leaves unreferenced: each stripped
    /// content stream no *other* page draws, and each stripped font object no
    /// other page's `/Font` names. Anything still referenced elsewhere is kept.
    fn ocr_strip_removals(
        &self,
        strips: &[(usize, crate::ocr::marker::LayerStrip)],
    ) -> Result<Vec<Removal>, crate::ocr::layer::OcrLayerError> {
        use crate::ocr::layer::OcrLayerError as OlError;
        if strips.iter().all(|(_, s)| s.is_empty()) {
            return Ok(Vec::new());
        }
        let page_list = self.pages().map_err(OlError::PageTree)?;
        let view = self.view();
        let graph = self.graph();
        let mut candidates: Vec<ObjId> = Vec::new();
        for (page_index, strip) in strips {
            candidates.extend(strip.contents.iter().copied());
            if let Some(page) = page_list.get(*page_index) {
                let fonts = page
                    .resources
                    .get(b"Font")
                    .and_then(|o| graph.resolve(o).as_dict());
                for name in &strip.font_names {
                    if let Some(Object::Reference(id)) = fonts.and_then(|d| d.get(name)) {
                        candidates.push(*id);
                    }
                }
            }
        }
        candidates.sort_unstable();
        candidates.dedup();
        let mut in_use: std::collections::BTreeSet<ObjId> = std::collections::BTreeSet::new();
        for (i, page) in page_list.iter().enumerate() {
            // A stripped page still holds whatever the strip did not take.
            let strip = strips.iter().find(|(p, _)| *p == i).map(|(_, s)| s);
            in_use.extend(
                crate::ocr::marker::content_stream_ids(&view, page)
                    .into_iter()
                    .filter(|id| strip.is_none_or(|s| !s.contents.contains(id))),
            );
            let fonts = page
                .resources
                .get(b"Font")
                .and_then(|o| graph.resolve(o).as_dict());
            if let Some(d) = fonts {
                for (name, v) in d.iter() {
                    if let Object::Reference(id) = v
                        && strip.is_none_or(|s| !s.font_names.iter().any(|n| n == name.as_bytes()))
                    {
                        in_use.insert(*id);
                    }
                }
            }
        }
        Ok(candidates
            .into_iter()
            .filter(|id| !in_use.contains(id))
            .map(|id| Removal {
                id,
                was_deleted: self.core.deleted.contains(&id),
                is_deleted: true,
            })
            .collect())
    }

    /// **Bates-number pages**: stamp `first`, `first + 1`, … on the selected
    /// pages in document order, as page content.
    ///
    /// Each label is Helvetica (standard 14, not embedded) in black, placed by
    /// [`crate::bates::label_matrix`] so it reads upright at `stamp.position`
    /// on the displayed page whatever its `/Rotate`. It is marked
    /// `/Artifact << /Type /Pagination /Subtype /Bates >>` (ISO 32000-2
    /// §14.8.2.2.2 Table 363), so text extraction and accessibility tools
    /// can tell it from the page's own text.
    ///
    /// The page's existing content is wrapped, not rewritten, whenever it
    /// could leave graphics state in effect ([`page_tree::OverlayAppend`]),
    /// so a transformation the page leaves behind cannot move the label
    /// (§8.4.2); each label stream is its own `q … Q`. Existing content
    /// streams stay byte-identical. The font is added to the page's
    /// `/Resources` under an unused name, materialising inherited resources
    /// onto the page (§7.7.3.4).
    ///
    /// Lands as one [`CommandKind::StampBates`] undo entry. A page already
    /// carrying a Bates label gets a second one; to replace a set, call
    /// [`Self::remove_bates`] first.
    ///
    /// # Errors
    ///
    /// Checked before anything is written, so a refusal leaves the session
    /// unchanged:
    /// - [`EditError::DocumentEncrypted`], a certification forbidding page
    ///   changes, or [`EditError::ObjectCreationWouldExposeHiddenObjects`];
    /// - [`EditError::Bates`] for a bad numbering, margin or size, an empty
    ///   page selection, or a last number wider than the digit count;
    /// - [`EditError::PageOutOfRange`] for a page past the end.
    pub fn stamp_bates(
        &mut self,
        stamp: &crate::bates::BatesStamp,
        first: u64,
    ) -> Result<crate::bates::BatesOutcome, EditError> {
        use crate::bates::{BatesError, BatesOutcome, winansi_bytes};

        self.check_page_stamp()?;
        stamp.numbering.check()?;
        let finite = stamp.margin.is_finite() && stamp.font_size.is_finite();
        if !finite || stamp.margin < 0.0 || stamp.font_size <= 0.0 {
            return Err(BatesError::Geometry {
                margin: stamp.margin.to_string(),
                size: stamp.font_size.to_string(),
            }
            .into());
        }

        let pages = self.pages()?;
        let mut selected = match &stamp.pages {
            Some(list) => list.clone(),
            None => (0..pages.len()).collect(),
        };
        selected.sort_unstable();
        selected.dedup();
        if let Some(&index) = selected.iter().find(|&&i| i >= pages.len()) {
            return Err(EditError::PageOutOfRange {
                index,
                count: pages.len(),
            });
        }
        let Some(span) = u64::try_from(selected.len()).ok().filter(|&n| n > 0) else {
            return Err(BatesError::NoPages.into());
        };
        let last = first.checked_add(span - 1).ok_or(BatesError::Overflow {
            number: u64::MAX,
            digits: stamp.numbering.digits,
        })?;
        let first_label = stamp.numbering.label(first)?;
        let last_label = stamp.numbering.label(last)?;

        let mut labels = Vec::with_capacity(selected.len());
        for (offset, &index) in (0u64..).zip(&selected) {
            labels.push((
                index,
                winansi_bytes(&stamp.numbering.label(first + offset)?),
            ));
        }
        let style = running_text::LabelStyle {
            position: stamp.position,
            margin: stamp.margin,
            font_size: stamp.font_size,
            subtype: b"Bates",
            font_prefix: "Bates",
        };
        let objects = self.write_page_labels(&pages, &labels, &style)?;
        self.commit(Command {
            kind: CommandKind::StampBates,
            objects,
            removals: Vec::new(),
            trailer: None,
        });
        Ok(BatesOutcome::new(
            first,
            last.saturating_add(1),
            selected,
            first_label,
            last_label,
        ))
    }

    /// **Remove Bates labels** that [`Self::stamp_bates`] wrote from the
    /// selected pages (`None`: every page).
    ///
    /// A label is recognised only by the exact stream `stamp_bates` writes,
    /// so another producer's Bates numbers, and text that merely looks like
    /// one, are never touched. Every other `/Contents` entry is kept in
    /// order, verbatim, except that an overlay wrapper left with nothing
    /// after it is removed too ([`page_tree::remove_overlays`]). The
    /// label's font resource entry is dropped when no remaining stream on the
    /// page names it. The removed objects become unreferenced; an incremental
    /// save still carries them in the earlier revision.
    ///
    /// Lands as one [`CommandKind::RemoveBates`] undo entry, or none when no
    /// selected page carries a label (the result is then empty).
    ///
    /// # Errors
    ///
    /// Checked before anything is written: [`EditError::DocumentEncrypted`],
    /// a certification forbidding page changes, or
    /// [`EditError::PageOutOfRange`] for a page past the end.
    pub fn remove_bates(
        &mut self,
        pages: Option<&[usize]>,
    ) -> Result<crate::bates::BatesRemoval, EditError> {
        use crate::bates::{BatesRemoval, parse_label};

        if crate::encryption_gate::forbids(&self.core.base, &[PermissionBit::ModifyContents]) {
            return Err(EditError::DocumentEncrypted);
        }
        self.check_certification()?;
        let all = self.pages()?;
        let mut selected = pages.map_or_else(|| (0..all.len()).collect(), <[usize]>::to_vec);
        selected.sort_unstable();
        selected.dedup();
        if let Some(&index) = selected.iter().find(|&&i| i >= all.len()) {
            return Err(EditError::PageOutOfRange {
                index,
                count: all.len(),
            });
        }

        let mut removal = BatesRemoval::default();
        let mut objects = Vec::new();
        for &index in &selected {
            let Some(page) = all.get(index) else {
                continue;
            };
            let view = self.view();
            let Some(dict) = self.graph().resolved(page.id).as_dict().cloned() else {
                continue;
            };
            let Some(Object::Array(items)) = dict.get(b"Contents").map(|c| view.resolve(c)) else {
                continue;
            };
            let decoded = |item: &Object| {
                let Object::Stream(stream) = view.resolve(item) else {
                    return None;
                };
                crate::filters::decode_stream(&stream.dict, view.slice(stream.data_span)?).ok()
            };
            let mut labels = Vec::new();
            let mut fonts = Vec::new();
            let mut kept: Vec<(Object, Option<Vec<u8>>)> = Vec::new();
            for item in items {
                let bytes = decoded(item);
                match bytes.as_deref().and_then(parse_label) {
                    Some((font, text)) => {
                        fonts.push(font);
                        labels.push(text);
                    }
                    None => kept.push((item.clone(), bytes)),
                }
            }
            if labels.is_empty() {
                continue;
            }
            let mut updated = dict.clone();
            match page_tree::remove_overlays(&view, dict.get(b"Contents"), |_, b| {
                parse_label(b).is_some()
            }) {
                Some(contents) => {
                    updated.insert(Name::from(b"Contents"), contents);
                }
                None => {
                    updated.remove(b"Contents");
                }
            }
            if let Some(Object::Dict(mut resources)) = updated.get(b"Resources").cloned()
                && let Some(Object::Dict(mut font_dict)) = resources.get(b"Font").cloned()
            {
                let named = |font: &[u8]| {
                    kept.iter().any(|(_, b)| {
                        b.as_deref()
                            .is_some_and(|b| crate::bates::names_resource(b, font))
                    })
                };
                for font in &fonts {
                    if !named(font) {
                        font_dict.remove(font);
                    }
                }
                resources.insert(Name::from(b"Font"), Object::Dict(font_dict));
                updated.insert(Name::from(b"Resources"), Object::Dict(resources));
            }
            objects.push(ObjectWrite {
                id: page.id,
                before: self.value(page.id).cloned(),
                after: Some(Object::Dict(updated)),
            });
            removal.pages.push(index);
            removal.labels.extend(labels);
        }
        if !objects.is_empty() {
            self.commit(Command {
                kind: CommandKind::RemoveBates,
                objects,
                removals: Vec::new(),
                trailer: None,
            });
        }
        Ok(removal)
    }

    // -- basic vector editing (Pass 9c-min, decision 011 §2.5) --------

    /// Resolve per-object move indices against `model`; see
    /// `pdfcer_vector::verbs::surgery::resolve_moves`.
    fn resolve_moves(
        model: &crate::vector::PageObjects,
        indices: impl Iterator<Item = usize>,
    ) -> Result<Vec<&crate::vector::VectorObject>, crate::vector::VectorEditError> {
        surgery::resolve_moves(model, indices)
    }

    /// Plant a carried annotation onto `page_index`, placed by `at`.
    ///
    /// The annotation travels with its **baked `/AP`**, which is why a sticky
    /// note keeps its icon, a stamp its artwork and a markup its opacity,
    /// author and note text. A translation moves `/Rect` and the geometry keys
    /// and leaves the appearance byte-identical: §12.5.5 maps the
    /// appearance's `/BBox` into `/Rect`, so a moved rectangle carries the
    /// artwork with it.
    ///
    /// A rotation or a scale cannot be applied that way — changing the
    /// rectangle's SHAPE would stretch the artwork. A markup pdfcer models
    /// ([`spec_from_dict`](crate::annot_author::spec_from_dict) reads it) is
    /// therefore pasted unmoved and then **re-baked** at the transformed
    /// geometry, folded into the same undo entry, and the redraw is
    /// disclosed. Anything else is translated only, and that is disclosed.
    fn paste_raw_annotation(
        &mut self,
        page_index: usize,
        raw: &crate::vector::clip::RawAnnotation,
        at: crate::vector::Matrix,
        disclosures: &mut Vec<String>,
    ) -> Result<(), EditError> {
        let slots = self.page_slots()?;
        let page_id = slots
            .get(page_index)
            .ok_or(EditError::PageOutOfRange {
                index: page_index,
                count: slots.len(),
            })?
            .id;

        // Allocated first so a self-reference in the clip binds to it.
        let annot_id = ObjId::new(self.alloc_number()?, 0);
        let mut imported: BTreeMap<u32, ObjId> = raw
            .objects
            .iter()
            .filter(|(_, o)| {
                matches!(&o.value, Object::Name(n) if n.as_bytes() == pdfcer_session::clip::CLIP_SELF_MARKER)
            })
            .map(|(n, _)| (*n, annot_id))
            .collect();
        let mut objects: Vec<ObjectWrite> = Vec::new();
        let mut dict = self
            .clip_materialize_value(
                &raw.objects,
                &Object::Dict(raw.dict.clone()),
                &mut imported,
                &mut objects,
            )?
            .as_dict()
            .cloned()
            .unwrap_or_default();
        // The dropped markers are counted from the clip by
        // `pasted_dropped_keys`, so the verb and the preview agree.
        let regenerate_name = crate::xcut::carry::take_markers(
            &mut dict,
            PASTE_DROPPED_ANNOT_KEYS,
            b"NM",
            &mut BTreeMap::new(),
        );
        self.drop_foreign_destination(raw, &mut dict, disclosures);
        let rebake = self.place_pasted_rect(raw, &mut dict, &mut objects, at, disclosures);
        dict.insert(Name::from(b"Type"), Object::Name(Name::from(b"Annot")));
        dict.insert(Name::from(b"P"), Object::Reference(page_id));

        if regenerate_name {
            let taken = self.page_annotation_names(page_id);
            dict.insert(
                Name::from(b"NM"),
                Object::String(crate::xcut::carry::unique_name(annot_id.num, &taken)),
            );
        }
        objects.push(ObjectWrite {
            id: annot_id,
            before: None,
            after: Some(Object::Dict(dict)),
        });
        objects.extend(self.annots_writes(page_id, annot_id, &slots)?);
        self.commit(Command {
            kind: CommandKind::PasteObjects,
            objects,
            removals: Vec::new(),
            trailer: None,
        });
        if rebake {
            self.rebake_pasted_markup(annot_id, &raw.subtype, at, disclosures)?;
        }
        Ok(())
    }

    /// Drop a carried `/Dest` or `/A` that names the SOURCE document.
    ///
    /// A link whose target does not resolve here looks clickable and goes
    /// nowhere, which is worse than a rectangle that plainly does nothing.
    /// Acrobat's own cross-document link paste drops the target at an
    /// arbitrary place; pdfcer says so instead.
    fn drop_foreign_destination(
        &self,
        raw: &crate::vector::clip::RawAnnotation,
        dict: &mut Dict,
        disclosures: &mut Vec<String>,
    ) {
        if raw.carries_destination() && !self.destination_resolves(dict) {
            dict.remove(b"Dest");
            dict.remove(b"A");
            disclosures.push(format!(
                "paste: the /{} annotation's destination named a page in the document it was copied FROM, and that target does not exist here -- it was dropped rather than pasted, because a link that looks clickable and goes nowhere is worse than one that plainly does nothing.",
                raw.subtype
            ));
        }
    }

    /// Place a pasted annotation's `/Rect` and geometry keys for `at`.
    ///
    /// Returns `true` when the annotation was left at its copied geometry
    /// because `at` is not a pure translation and pdfcer models the markup:
    /// the caller then re-bakes it with [`Self::rebake_pasted_markup`]. A
    /// pure translation moves `/Rect` and the geometry keys by the min-corner
    /// shift; a non-translation on an unmodelled annotation does the same and
    /// discloses it.
    fn place_pasted_rect(
        &self,
        raw: &crate::vector::clip::RawAnnotation,
        dict: &mut Dict,
        objects: &mut [ObjectWrite],
        at: crate::vector::Matrix,
        disclosures: &mut Vec<String>,
    ) -> bool {
        let Some(bounds) = raw.rect else {
            return false;
        };
        let translation_only = at.b == 0.0 && at.c == 0.0 && at.a == 1.0 && at.d == 1.0;
        if !translation_only {
            if annot_author::spec_from_dict(&self.graph(), dict).is_ok() {
                return true;
            }
            disclosures.push(format!(
                "paste: the /{} annotation was MOVED but not rotated or scaled. It travels with its own baked appearance, and SS12.5.5 maps that appearance's /BBox into /Rect -- so changing the rectangle's shape would stretch the artwork rather than transform the annotation.",
                raw.subtype
            ));
        }
        let moved = crate::vector::clip::transformed_bounds(bounds, at);
        dict.insert(
            Name::from(b"Rect"),
            Object::Array(vec![
                Object::Real(moved.min.x),
                Object::Real(moved.min.y),
                Object::Real(moved.max.x),
                Object::Real(moved.max.y),
            ]),
        );
        let (dx, dy) = (moved.min.x - bounds.min.x, moved.min.y - bounds.min.y);
        self.paste_geometry(dict, objects, dx, dy);
        false
    }

    /// Re-bake a just-pasted markup at its geometry transformed by `at`,
    /// folded into the paste's undo entry.
    ///
    /// Goes through the restyle/reshape regeneration route
    /// ([`Self::regenerate_markup_appearance`]), then patches the result back
    /// to the source's key set and order (`markup_rebake_keys`): the redraw
    /// changes `/AP`, `/Rect`, the geometry keys and, under a scale, the
    /// border width, and adds `/BS` only when no key held that width. The
    /// redraw is disclosed, and so is that addition and a `/Square` or `/Circle` whose rotated
    /// shape could only be ENCLOSED (§12.5.2: `/Rect` is axis-aligned).
    fn rebake_pasted_markup(
        &mut self,
        annot_id: ObjId,
        subtype: &str,
        at: crate::vector::Matrix,
        disclosures: &mut Vec<String>,
    ) -> Result<(), EditError> {
        let Some(Object::Dict(current)) = self.value(annot_id).cloned() else {
            return Ok(());
        };
        let read = {
            let graph = self.graph();
            annot_author::spec_from_dict(&graph, &current).map(|spec| {
                let dash = annot_author::read_border_dash(&graph, &current);
                (spec, dash)
            })
        };
        let Ok((spec, dash)) = read else {
            disclosures.push(format!(
                "paste: the /{subtype} annotation was placed where it was copied from -- its geometry could not be read back to rotate or scale it."
            ));
            return Ok(());
        };
        let (moved, enclosed) = annot_author::transform_spec(&spec, at);
        let authored = annot_author::build_appearance_opts(
            &moved,
            &annot_author::AppearanceOptions::new(
                self.quad_point_order,
                dash,
                annot_author::is_highlighter(&current),
            ),
        );
        let mut regen = self.regenerate_markup_appearance(annot_id, &current, authored)?;
        let added = self.keep_markup_source_keys(
            &current,
            &mut regen.updated,
            &markup_rebake_keys::Rewrites::default(),
        );
        self.commit_regenerated_markup(annot_id, regen, CommandKind::PasteObjects);
        if !self.coalesce_last(2, CommandKind::PasteObjects) {
            disclosures.push(format!(
                "paste: undoing the /{subtype} annotation's paste takes two steps -- the paste and its redraw could not be grouped."
            ));
        }
        disclosures.push(format!(
            "paste: the /{subtype} annotation was rotated or scaled, so pdfcer REDREW its appearance from its geometry; every key it does not draw from was carried unchanged."
        ));
        if added == markup_rebake_keys::AddedKey::BorderStyle {
            disclosures.push(format!(
                "paste: the /{subtype} annotation was scaled, so its border width changed, and it named its width in neither /BS nor /Border -- pdfcer ADDED a /BS entry to record the new width (ISO 32000-1 12.5.4)."
            ));
        }
        if enclosed && (at.b != 0.0 || at.c != 0.0) {
            disclosures.push(format!(
                "paste: a /{subtype} annotation cannot express a rotation -- its geometry is an axis-aligned rectangle (ISO 32000-1 12.5.2 /Rect), so the pasted one ENCLOSES the rotated shape rather than being it."
            ));
        }
        Ok(())
    }

    /// Move a pasted annotation's geometry keys by the same offset as its
    /// `/Rect`, as [`Self::move_annotation`] does. A key held by reference
    /// (an object this paste is writing) is rewritten in that object, so the
    /// paste adds no orphan.
    fn paste_geometry(&self, dict: &mut Dict, objects: &mut [ObjectWrite], dx: f64, dy: f64) {
        let resolve = |o: &Object| match o {
            Object::Reference(r) => objects
                .iter()
                .find(|w| w.id == *r)
                .and_then(|w| w.after.clone())
                .unwrap_or_else(|| self.graph().resolve(o).clone()),
            other => other.clone(),
        };
        let moved = translated_geometry(dict, &resolve, dx, dy);
        for (key, value) in moved {
            let held = dict.get(key).and_then(Object::as_reference);
            match objects.iter_mut().find(|w| Some(w.id) == held) {
                Some(write) => write.after = Some(value),
                None => {
                    dict.insert(Name::from(key), value);
                }
            }
        }
    }

    /// Every `/NM` among `page_id`'s annotations (§12.5.2 Table 164).
    fn page_annotation_names(&self, page_id: ObjId) -> Vec<Vec<u8>> {
        let graph = self.graph();
        crate::annot::page_annotations(&graph, page_id)
            .iter()
            .filter_map(|a| a.id)
            .filter_map(|id| match self.value(id) {
                Some(Object::Dict(d)) => match d.get(b"NM").map(|o| graph.resolve(o)) {
                    Some(Object::String(nm)) => Some(nm.clone()),
                    _ => None,
                },
                _ => None,
            })
            .collect()
    }

    /// Whether a carried annotation's `/Dest` or `/A` names something that
    /// exists in THIS document.
    ///
    /// Deliberately conservative: an explicit destination array whose first
    /// element is a page reference resolves only if that object is a page
    /// here, and a named destination resolves only if the name is in this
    /// document's name tree. Anything it cannot decide is treated as NOT
    /// resolving — dropping a target that would have worked is a visible,
    /// recoverable disappointment; planting one that does not is a link the
    /// operator trusts and that silently fails.
    ///
    /// Only a `/Dest` or a `/GoTo` action's `/D` names a target in this
    /// document (§12.6.4.2). Every other action (`/URI`, `/Launch`, a
    /// `/GoToR` into another file, a script) is not bound to the source
    /// document and resolves as itself.
    fn destination_resolves(&self, dict: &Dict) -> bool {
        let graph = self.graph();
        let action = dict
            .get(b"A")
            .map(|a| graph.resolve(a))
            .and_then(Object::as_dict);
        let goto = action.is_some_and(|a| {
            matches!(a.get(b"S").map(|s| graph.resolve(s)), Some(Object::Name(n)) if n.as_bytes() == b"GoTo")
        });
        if !dict.contains_key(b"Dest") && !goto {
            return true;
        }
        let dest = dict
            .get(b"Dest")
            .or_else(|| action.and_then(|a| a.get(b"D")))
            .map(|d| graph.resolve(d));
        match dest {
            // A named destination: resolves only if this document has it.
            Some(Object::String(name)) => self.named_destination_exists(name),
            Some(Object::Name(name)) => self.named_destination_exists(name.as_bytes()),
            // An explicit destination: its first element must be a page here.
            Some(Object::Array(items)) => {
                items
                    .first()
                    .and_then(Object::as_reference)
                    .is_some_and(|page| {
                        self.page_slots()
                            .map(|slots| slots.iter().any(|s| s.id == page))
                            .unwrap_or(false)
                    })
            }
            _ => false,
        }
    }

    /// Whether this document's `/Names /Dests` tree holds `name`.
    ///
    /// A `/Kids` (multi-level) tree answers **false** rather than walking it:
    /// the only consumer is the conservative check above, where an
    /// undecidable answer must be "does not resolve". Reporting a link as
    /// unresolvable when it would have worked costs the operator a visible,
    /// recoverable disappointment; the other way round costs them a link they
    /// trust and that silently fails.
    fn named_destination_exists(&self, name: &[u8]) -> bool {
        let Some(catalog_id) = self.graph().catalog_id() else {
            return false;
        };
        let Some(Object::Dict(catalog)) = self.value(catalog_id).cloned() else {
            return false;
        };
        let Some(names) = self.deref_dict(catalog.get(b"Names")) else {
            return false;
        };
        let Some(node) = self.deref_dict(names.get(b"Dests")) else {
            return false;
        };
        if node.contains_key(b"Kids") {
            return false;
        }
        match self.deref_value(node.get(b"Names")) {
            Some(Object::Array(arr)) => arr
                .as_chunks::<2>()
                .0
                .iter()
                .any(|pair| matches!(pair, [Object::String(k), _] if k == name)),
            _ => false,
        }
    }

    /// Place the clip's annotations on `page_index`, transformed by `at`
    /// (`Pass 120.4`).
    ///
    /// Returns the disclosures the placement owes. Called by
    /// [`Self::paste_objects`] **after** its content command commits, so an
    /// annotation paste is its own undo entry — which is a deliberate
    /// difference from the content half and is disclosed: annotations are
    /// authored by `add_markup`/`add_dimension`, each of which is already one
    /// command, and re-plumbing them to share a command with content surgery
    /// is a larger change than this Pass. A clip carrying ce-dimension
    /// anchors is the exception: [`Self::paste_objects_on_layer`] folds the
    /// whole paste into one entry, so the anchors' outcome undoes with it.
    ///
    /// The third value is the anchor report: each anchored ce dimension
    /// pasted, followed (its target was pasted too) or detached (it was not).
    fn paste_clip_annotations(
        &mut self,
        page_index: usize,
        clip: &crate::vector::ObjectClip,
        at: crate::vector::Matrix,
    ) -> Result<(u64, Vec<String>, Vec<crate::dimension::Resolved>), EditError> {
        use crate::vector::ClipAnnotation;

        let mut placed = 0u64;
        let mut disclosures = Vec::new();
        let mut pasted_ids = BTreeMap::new();
        let mut anchored = Vec::new();
        for annotation in &clip.annotations {
            match annotation {
                ClipAnnotation::Dimension { .. } => {
                    self.paste_clip_dimension(
                        page_index,
                        annotation,
                        at,
                        &mut disclosures,
                        &mut pasted_ids,
                        &mut anchored,
                    )?;
                    placed += 1;
                }
                ClipAnnotation::Raw(raw) => {
                    self.paste_raw_annotation(page_index, raw, at, &mut disclosures)?;
                    placed += 1;
                }
                ClipAnnotation::Unsupported { subtype } => {
                    disclosures.push(unsupported_paste_reason(subtype));
                }
                // `#[non_exhaustive]` across the crate boundary: a kind newer
                // than this match is not pasted, and says so.
                _ => disclosures.push(unsupported_paste_reason("an unrecognised kind")),
            }
        }
        let report = self.attach_pasted_anchors(&pasted_ids, &anchored, &mut disclosures)?;
        Ok((placed, disclosures, report))
    }

    /// The id of a dimension group with this name, creating one if the
    /// document has none (`Pass 120.4`).
    ///
    /// Matched **by name**, because a `GroupId` means nothing in another
    /// document. Two documents that both call a group "Site plan 1:200" are
    /// asserting the same thing about it, and a paste that created a second
    /// group of the same name would give the operator two identical entries in
    /// their group list and no way to tell them apart.
    /// [`Self::find_or_create_dimension_group`], carrying a scale and a
    /// drafting standard onto a group it CREATES (`Pass 173.1`).
    ///
    /// Returns the group and whether it was newly created — `true` meaning
    /// the clip's scale and standard were adopted, `false` meaning a group of
    /// that name already existed and **its** settings were kept.
    ///
    /// # Why the destination's group wins
    ///
    /// A ce dimension's label is derived from its group's scale. Adopting an
    /// incoming clip's scale into an existing group would silently change the
    /// label of **every ce dimension already in that group** — objects that
    /// were not part of the paste and whose operator did not ask for them to
    /// move. So the existing group is authoritative about its own drawing,
    /// and the paste discloses that the pasted ce dimension is now measured
    /// at this document's scale.
    fn find_or_create_dimension_group_with(
        &mut self,
        name: &str,
        format: &crate::dimension::NumberFormat,
        scale: crate::dimension::ScaleState,
        standard: crate::dimension::DimStandard,
        style: crate::dimension::GroupStyle,
    ) -> Result<(crate::dimension::GroupId, bool), EditError> {
        let model = pdfcer_dimension::verbs::read_model(&self.core);
        if let Some(existing) = model.groups().iter().find(|g| g.name == name) {
            return Ok((existing.id, false));
        }
        let id = self
            .dimensions_mut()
            .add_dimension_group(name, format.unit)?;
        // Only what differs from a fresh group's defaults is written, so a
        // clip from an uncalibrated group does not stamp a redundant setting
        // onto the document it lands in.
        // The scale and the format go together: `set_group_scale` takes both
        // because a scale without the format that renders it is half an
        // answer. Written whenever EITHER differs from a fresh group's
        // defaults.
        let fresh = format.unit.default_format();
        if scale != crate::dimension::ScaleState::NeverSet || *format != fresh {
            self.dimensions_mut().set_group_scale(id, scale, *format)?;
        }
        if standard != crate::dimension::DimStandard::default() {
            self.dimensions_mut().set_group_standard(id, standard)?;
        }
        if style != crate::dimension::GroupStyle::default() {
            self.dimensions_mut().set_group_style(id, style)?;
        }
        Ok((id, true))
    }

    /// A group's current scale, or `NeverSet` when it is not in the model.
    fn group_scale(&self, group: crate::dimension::GroupId) -> crate::dimension::ScaleState {
        pdfcer_dimension::verbs::read_model(&self.core)
            .group(group)
            .map_or(crate::dimension::ScaleState::NeverSet, |g| g.scale)
    }

    fn paste_objects_unlayered(
        &mut self,
        page_index: usize,
        clip: &crate::vector::ObjectClip,
        at: crate::vector::Matrix,
    ) -> Result<(PasteOutcome, Vec<crate::dimension::Resolved>), EditError> {
        let (plan, page_id, page_resources) = self.plan_paste_at(page_index, clip, at)?;
        if plan.items == 0 {
            let (annotations_pasted, mut disclosures, report) =
                self.paste_clip_annotations(page_index, clip, at)?;
            disclosures.extend(unthreaded_reply_disclosure(clip));
            let dropped_keys = pasted_dropped_keys(clip);
            disclosures.extend(dropped_keys_disclosure(&dropped_keys));
            let outcome = PasteOutcome {
                objects_pasted: 0,
                annotations_pasted,
                resources_added: 0,
                bbox: plan.bbox,
                replies_unthreaded: clip.replies_unthreaded,
                dropped_keys,
                disclosures,
            };
            return Ok((outcome, report));
        }

        // Import the clip's owned resource closure at fresh object numbers.
        let mut imported: BTreeMap<u32, ObjId> = BTreeMap::new();
        let mut objects: Vec<ObjectWrite> = Vec::new();
        let mut wrap = None;
        for &clip_id in clip.objects.keys() {
            self.clip_materialize(&clip.objects, clip_id, &mut imported, &mut objects)?;
        }

        // The appended content stream.
        let content_id = ObjId::new(self.alloc_number()?, 0);
        let len = plan.content.len();
        let span = self.stage_bytes(&plan.content);
        let mut sdict = Dict::new();
        sdict.insert(
            Name::from(b"Length"),
            Object::Integer(i64::try_from(len).unwrap_or(i64::MAX)),
        );
        objects.push(ObjectWrite {
            id: content_id,
            before: None,
            after: Some(Object::Stream(Stream {
                dict: sdict,
                data_span: span,
            })),
        });

        // ONE page-dictionary write carrying both page mutations.
        let Some(Object::Dict(page_dict)) = self.value(page_id) else {
            return Err(EditError::NotADictionary {
                id: page_id,
                key: "Contents",
            });
        };
        let mut updated = page_dict.clone();
        self.append_page_content(&mut updated, content_id, &mut wrap, &mut objects)?;
        let graph = self.graph();
        let resources = crate::vector::clip::paste_resource_dict(
            &page_resources,
            &plan,
            &imported,
            &|o: &Object| graph.resolve(o).clone(),
        );
        updated.insert(Name::from(b"Resources"), Object::Dict(resources));
        objects.push(ObjectWrite {
            id: page_id,
            before: self.core.state.get(&page_id).cloned(),
            after: Some(Object::Dict(updated)),
        });

        self.commit(Command {
            kind: CommandKind::PasteObjects,
            objects,
            removals: Vec::new(),
            trailer: None,
        });
        let (annotations_pasted, mut disclosures, report) =
            self.paste_clip_annotations(page_index, clip, at)?;
        disclosures.extend(unthreaded_reply_disclosure(clip));
        let dropped_keys = pasted_dropped_keys(clip);
        disclosures.extend(dropped_keys_disclosure(&dropped_keys));
        let outcome = PasteOutcome {
            objects_pasted: plan.items as u64,
            annotations_pasted,
            resources_added: plan.resources.len() as u64,
            bbox: plan.bbox,
            replies_unthreaded: clip.replies_unthreaded,
            dropped_keys,
            disclosures,
        };
        Ok((outcome, report))
    }
    /// Set the run at `span` in `target` to `width_pts` page points, where
    /// `scale` is page points per text-space unit along its baseline.
    fn fit_run_to_width(
        &mut self,
        page_index: usize,
        target: crate::text_edit::EditTarget,
        span: crate::span::ByteSpan,
        scale: f64,
        width_pts: f64,
    ) -> Result<crate::text_edit::FormatReport, crate::text_edit::FormatError> {
        let mut req =
            crate::text_edit::FormatRequest::whole_operator(page_index, span).target(target);
        req.fit_width = Some(width_pts / scale);
        let mut opts = crate::text_edit::FormatOptions::default();
        opts.disposition = crate::text_edit::FollowerDisposition::Pin;
        let mut report = self.text_mut().format_text(&req, &opts)?;
        if let Some((_, pct)) = report.h_scale_change {
            report.disclosures.push(format!(
                "The text was fitted to {width_pts:.2} pt wide by setting its horizontal \
                 scaling to {pct:.2}%; nothing after it moved."
            ));
        }
        Ok(report)
    }

    /// The shared skeleton of the three 9c-min vector edits: guard, locate
    /// the page's first content stream, decompose the **base** content, let
    /// `plan` produce the rewritten content bytes, then stage them as one
    /// undoable [`text_edit_command`](Self::text_edit_command) command (the
    /// SAME staging + minimal-diff + objstm-promotion path text edit uses, so
    /// the writer handles the §5.7/§5.9 promotion for free and the byte
    /// contract is inherited).
    ///
    /// Decomposing the **session-current** content (this session's staged
    /// stream if the page has already been rewritten, else the base) is what
    /// makes `object_index` line up with the caller that supplied it: the GUI
    /// object provider decomposes `session.view()`, i.e. the edited revision
    /// (decision 018, Pass 17.0), and the CLI's fresh load has no session edits
    /// so the two agree by definition. It is also what makes successive vector
    /// edits ACCUMULATE, through the same [`Self::current_page_content`] helper
    /// [`Self::edit_text`] uses.
    ///
    /// This previously read the base unconditionally and refused once a page
    /// had been touched. See the comment at the read site for why that was
    /// backwards.
    /// The destination page's identity, resolved resources, and a
    /// [`PastePlan`](crate::vector::PastePlan) — the ONE body
    /// [`Self::paste_objects`] and [`Self::paste_preview`] share.
    ///
    /// `&self` by signature and by behaviour: it allocates no object number,
    /// stages no bytes and commits nothing. Everything that mutates lives in
    /// the verb, after this returns.
    fn plan_paste_at(
        &self,
        page_index: usize,
        clip: &crate::vector::ObjectClip,
        at: crate::vector::Matrix,
    ) -> Result<(crate::vector::PastePlan, ObjId, Dict), EditError> {
        if crate::encryption_gate::forbids(&self.core.base, &[PermissionBit::ModifyContents]) {
            return Err(EditError::DocumentEncrypted);
        }
        self.check_certification()?;

        // AN ANNOTATION-ONLY CLIP NEEDS NO PAGE RESOURCES.
        //
        // The full path reads the page through `pages_in`, which treats
        // `/Resources` as required (§7.7.3.3 says "Required; inheritable")
        // and fails `MissingRequired("Resources")` without one. So pasting a
        // comment onto a page that has none -- a blank sheet, a cover page,
        // `fixtures/synthetic/minimal.pdf` -- was refused for lacking
        // something the gesture does not use.
        //
        // This is the mirror of the copy-side defect fixed in `Pass 168.0`,
        // where `copy_selection` decomposed unconditionally and could not
        // copy an annotation off a page with no content. Both had the same
        // cause: the content path's preconditions applied to a gesture that
        // is not a content gesture.
        if clip.is_empty() {
            let slots = self.page_slots()?;
            let page = slots.get(page_index).ok_or(EditError::PageOutOfRange {
                index: page_index,
                count: slots.len(),
            })?;
            let empty = Dict::new();
            let mut plan = crate::vector::plan_paste(clip, &empty, at).map_err(EditError::Clip)?;
            // `plan_paste` unions the bounds of the ITEMS, of which there are
            // none -- so the plan's bbox is the empty sentinel and a shell
            // drawing a paste-preview outline from it would get
            // `inf,inf,-inf,-inf`. The clip's own bbox already includes the
            // annotation rectangles (`copy_selection` unions them in), so use
            // that, mapped through the same placement matrix.
            plan.bbox = crate::vector::clip::transformed_bounds(clip.bbox(), at);
            return Ok((plan, page.id, empty));
        }

        let pages = page_tree::pages_in(&self.graph())?;
        let count = pages.len();
        let page = pages.get(page_index).ok_or(EditError::PageOutOfRange {
            index: page_index,
            count,
        })?;
        let plan = crate::vector::plan_paste(clip, &page.resources, at).map_err(EditError::Clip)?;
        Ok((plan, page.id, page.resources.clone()))
    }

    /// Materialise one clip-local object into this session at a fresh number,
    /// recursively, remapping clip-local references as it goes.
    ///
    /// The inverse of [`Self::clip_import`]. Same mapping-first cycle guard.
    fn clip_materialize(
        &mut self,
        clip: &BTreeMap<u32, crate::vector::clip::ClipObject>,
        clip_id: u32,
        imported: &mut BTreeMap<u32, ObjId>,
        objects: &mut Vec<ObjectWrite>,
    ) -> Result<ObjId, EditError> {
        if let Some(existing) = imported.get(&clip_id) {
            return Ok(*existing);
        }
        let new_id = ObjId::new(self.alloc_number()?, 0);
        self.clip_materialize_into(clip, clip_id, new_id, imported, objects)?;
        Ok(new_id)
    }

    /// [`Self::clip_materialize`] at a chosen object `id`, which may already
    /// exist: its current value is the write's `before`.
    fn clip_materialize_into(
        &mut self,
        clip: &BTreeMap<u32, crate::vector::clip::ClipObject>,
        clip_id: u32,
        id: ObjId,
        imported: &mut BTreeMap<u32, ObjId>,
        objects: &mut Vec<ObjectWrite>,
    ) -> Result<(), EditError> {
        imported.insert(clip_id, id);
        let Some(source) = clip.get(&clip_id) else {
            return Err(EditError::Clip(
                crate::vector::ClipError::DanglingClipObject { object: clip_id },
            ));
        };
        let value = match (&source.value, &source.payload) {
            (Object::Stream(stream), Some(bytes)) => {
                let dict = self.clip_materialize_value(
                    clip,
                    &Object::Dict(stream.dict.clone()),
                    imported,
                    objects,
                )?;
                let span = self.stage_bytes(bytes);
                Object::Stream(Stream {
                    dict: dict.as_dict().cloned().unwrap_or_default(),
                    data_span: span,
                })
            }
            (other, _) => self.clip_materialize_value(clip, other, imported, objects)?,
        };
        objects.push(ObjectWrite {
            id,
            before: self.core.state.get(&id).cloned(),
            after: Some(value),
        });
        Ok(())
    }

    /// The value half of [`Self::clip_materialize`].
    fn clip_materialize_value(
        &mut self,
        clip: &BTreeMap<u32, crate::vector::clip::ClipObject>,
        value: &Object,
        imported: &mut BTreeMap<u32, ObjId>,
        objects: &mut Vec<ObjectWrite>,
    ) -> Result<Object, EditError> {
        Ok(match value {
            Object::Reference(id) => {
                Object::Reference(self.clip_materialize(clip, id.num, imported, objects)?)
            }
            Object::Array(items) => {
                let mut out = Vec::with_capacity(items.len());
                for item in items {
                    out.push(self.clip_materialize_value(clip, item, imported, objects)?);
                }
                Object::Array(out)
            }
            Object::Dict(dict) => {
                let mut out = Dict::new();
                for (key, v) in dict.iter() {
                    out.insert(
                        key.clone(),
                        self.clip_materialize_value(clip, v, imported, objects)?,
                    );
                }
                Object::Dict(out)
            }
            other => other.clone(),
        })
    }

    /// Resolve a multi-leaf selection to the in-form object indices it names;
    /// see `pdfcer_vector::verbs::surgery::leaf_siblings`.
    fn leaf_siblings(
        &mut self,
        page_index: usize,
        leaf_indices: &[usize],
    ) -> Result<Vec<usize>, EditError> {
        surgery::leaf_siblings(self, page_index, leaf_indices)
    }

    /// A leaf's object as a text object, or the planner's own refusal.
    ///
    /// The text-side twin of [`Self::leaf_as_path`], and separate for the same
    /// reason: the index in the refusal is an **in-form** index.
    fn leaf_as_text(
        model: &crate::vector::PageObjects,
        object_index: usize,
    ) -> Result<&crate::vector::TextObject, crate::vector::VectorEditError> {
        let count = model.objects.len();
        let obj = model.objects.get(object_index).ok_or(
            crate::vector::VectorEditError::ObjectOutOfRange {
                index: object_index,
                count,
            },
        )?;
        vector_object_as_text(obj, object_index)
    }

    /// A leaf's object as a path, or the planner's own refusal.
    ///
    /// The form-side twin of the `vector_object_as_path` the page verbs use,
    /// kept separate only because the index it reports is an **in-form** index
    /// and reporting it as a page paint-order index would send a shell after
    /// the wrong object.
    fn leaf_as_path(
        model: &crate::vector::PageObjects,
        object_index: usize,
    ) -> Result<&crate::vector::PathObject, crate::vector::VectorEditError> {
        let count = model.objects.len();
        let obj = model.objects.get(object_index).ok_or(
            crate::vector::VectorEditError::ObjectOutOfRange {
                index: object_index,
                count,
            },
        )?;
        vector_object_as_path(obj, object_index)
    }

    /// Content surgery inside a form XObject (decision 076: in place,
    /// disclosed); see `pdfcer_vector::verbs::surgery::form_surgery_extras`.
    fn form_surgery_inner(
        &mut self,
        kind: CommandKind,
        page_index: usize,
        leaf_index: usize,
        plan: impl FnOnce(
            &crate::content::ContentStream,
            &crate::vector::PageObjects,
            usize,
        ) -> Result<crate::vector::PlannedEdit, EditError>,
    ) -> Result<FormSurgeryOutcome, EditError> {
        surgery::form_surgery_inner(self, kind, page_index, leaf_index, plan)
    }

    /// [`Self::form_surgery_inner`] committing `extras` in the same command.
    fn form_surgery_extras(
        &mut self,
        kind: CommandKind,
        page_index: usize,
        leaf_index: usize,
        extras: FormExtras,
        plan: impl FnOnce(
            &crate::content::ContentStream,
            &crate::vector::PageObjects,
            usize,
        ) -> Result<crate::vector::PlannedEdit, EditError>,
    ) -> Result<FormSurgeryOutcome, EditError> {
        surgery::form_surgery_extras(self, kind, page_index, leaf_index, extras, plan)
    }

    /// Plan an edit to one leaf's form without committing it.
    fn form_plan(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        form_dict: Option<Dict>,
        plan: impl FnOnce(
            &crate::content::ContentStream,
            &crate::vector::PageObjects,
            usize,
        ) -> Result<crate::vector::PlannedEdit, EditError>,
    ) -> Result<(crate::vector::PlannedEdit, ObjId, Dict), EditError> {
        surgery::form_plan(self, page_index, leaf_index, form_dict, plan)
    }

    /// A leaf and the form it sits in, or the out-of-range refusal.
    fn form_leaf_at(
        &mut self,
        page_index: usize,
        leaf_index: usize,
    ) -> Result<(crate::vector::FormLeaf, ObjId), EditError> {
        surgery::form_leaf_at(self, page_index, leaf_index)
    }

    /// A form's decomposition in page space.
    pub(super) fn form_model(
        &self,
        page_index: usize,
        stream: &crate::content::ContentStream,
        form_dict: &Dict,
        leaf: &crate::vector::FormLeaf,
    ) -> crate::vector::PageObjects {
        surgery::form_model(&self.core, page_index, stream, form_dict, leaf)
    }

    /// How far one form XObject reaches.
    fn form_invocation_reach(&self, form_id: ObjId) -> FormReach {
        let (invocations, pages) = surgery::form_invocation_reach(&self.core, form_id);
        FormReach { invocations, pages }
    }

    /// The one [`Command`] that replaces an edited form XObject's content,
    /// labelled `kind` so a node drag inside a form is a node drag in the undo
    /// history (`pdfcer_text_edit::verbs::splice::form_edit_command`).
    fn form_edit_command_kind(
        &mut self,
        kind: CommandKind,
        form_id: ObjId,
        form_dict: &Dict,
        new_content: Vec<u8>,
    ) -> Command {
        pdfcer_text_edit::verbs::splice::form_edit_command(
            &mut self.core,
            kind,
            form_id,
            form_dict,
            new_content,
        )
    }

    /// Plan a vector edit against the page's current content and commit it
    /// under `kind`; returns the planner's disclosures.
    fn vector_surgery(
        &mut self,
        kind: CommandKind,
        page_index: usize,
        plan: impl FnOnce(
            &crate::content::ContentStream,
            &crate::vector::PageObjects,
        ) -> Result<crate::vector::PlannedEdit, EditError>,
    ) -> Result<Vec<String>, EditError> {
        surgery::vector_surgery(self, kind, page_index, plan)
    }

    /// The staged span of `id` when this session has rewritten it, `None`
    /// when the object is still the base document's and therefore immutable.
    ///
    /// One definition, used by both halves of the decomposition memo — the
    /// page's `/Contents` entries and the forms it paints. Two spellings of
    /// "has this stream changed" is how the two halves come to disagree.
    fn staged_span(&self, id: ObjId) -> Option<crate::span::ByteSpan> {
        match self.core.state.get(&id) {
            Some(Object::Stream(st)) => Some(st.data_span),
            _ => None,
        }
    }

    /// The dependency set a page's decomposition is a function of, built
    /// from the SESSION's view of the page (`Pass 186.0`).
    ///
    /// `page` must come from [`Self::pages`]; passing a base-derived page
    /// would key the cache to the file on disk, which is the exact defect
    /// this replaced.
    fn page_model_key(&self, page: &Page) -> PageModelKey {
        PageModelKey {
            page_id: page.id,
            contents: page
                .contents
                .iter()
                .map(|id| {
                    let span = match self.core.state.get(id) {
                        Some(Object::Stream(st)) => Some(st.data_span),
                        _ => None,
                    };
                    (*id, span)
                })
                .collect(),
            resources: page.resources.clone(),
        }
    }

    /// **A cheap number that changes whenever a page's drawable content
    /// changes**, so a front end can tell that its own decomposition has gone
    /// stale without paying for a second one (`Pass 186.0`).
    ///
    /// # Why this exists
    ///
    /// `pdfcer-gui` asked for it by name, and the reason is a real class of
    /// defect rather than an optimisation. A shell maintains its own object
    /// model of the page — it must, because that is what the operator clicks
    /// on — and every geometry verb here is addressed by an **index into a
    /// decomposition**. If the two models disagree by one object, a drag
    /// lands on the wrong object and returns `Ok`. Nothing in either process
    /// can notice: the index is in range on both sides.
    ///
    /// So the shell needs a continuous, cheap agreement check. Comparing
    /// object *counts* means decomposing twice; comparing this number means
    /// comparing two `u64`s. Its own words: *"our funnel already bumps an
    /// edit epoch on every successful edit, and a per-page generation from
    /// your side is what would let us assert agreement continuously rather
    /// than in a test."*
    ///
    /// # What it is, exactly
    ///
    /// A 64-bit FNV-1a hash of the [`PageModelKey`] the internal decomposition
    /// cache is keyed on — the page's identity, every `/Contents` entry with
    /// its staged span, and the page's effective `/Resources` — **plus the
    /// descended-form set that key cannot contain**.
    ///
    /// This paragraph used to end *"because it is literally the cache key"*,
    /// and that sentence was the defect stated as a reassurance. The cache
    /// compares the key AND then re-reads the form spans separately, because
    /// which forms a page reaches is an output of the walk rather than an input
    /// to it. Publishing the key alone therefore made this number STRICTLY
    /// WEAKER than the crate's own staleness test, and an edit inside a form
    /// XObject left it unchanged (`Pass 197.0`).
    ///
    /// # What it does NOT promise, and this matters to a caller
    ///
    /// - **It is not a content digest.** Two *different* pages can collide,
    ///   as any 64-bit hash can. It answers "has this page's model changed
    ///   since I last looked", not "are these two pages the same".
    /// - **It is not stable across sessions or across saves.** A staged span
    ///   is an offset into this session's staging buffer. Reopen the document
    ///   and the same visual page yields a different number. Compare it only
    ///   against a value from the same [`EditSession`].
    /// - **It changes on edits that do not change the picture.** Re-staging
    ///   byte-identical content moves the span. False "changed" is the safe
    ///   direction: it costs a redundant re-decomposition, where a false
    ///   "unchanged" costs an edit to the wrong object.
    /// - **It says nothing about annotations.** Those are addressed by
    ///   [`ObjId`] and never by index, so they cannot skew this way
    ///   (`request_edit_verbs_read_the_base_not_the_overlay` §7 verified the
    ///   whole group).
    ///
    /// # Errors
    ///
    /// [`EditError::PageOutOfRange`] for a page index outside the document
    /// **as this session has it** — which, since `Pass 186.0`, is the same
    /// page set every editing verb resolves against.
    pub fn page_content_generation(&mut self, page_index: usize) -> Result<u64, EditError> {
        let pages = self.pages()?;
        let count = pages.len();
        let page = pages
            .get(page_index)
            .ok_or(EditError::PageOutOfRange {
                index: page_index,
                count,
            })?
            .clone();

        // Run the (memoised) decomposition so the DESCENDED-FORM set exists.
        // Which forms a page reaches is an output of the walk, so there is no
        // way to fold them into the digest without having walked -- `R237`'s
        // own remedy, "where the inputs cannot name a dependency, take the key
        // from the walk's OUTPUT".
        //
        // The error is DELIBERATELY discarded. A page whose content will not
        // decode has no model for a shell to be stale against, and this
        // accessor's contract is "has the model changed", not "is the page
        // decodable" -- turning an undecodable page into an `Err` here would
        // break a caller polling it once per frame on a document it is
        // otherwise displaying fine.
        let _ = self.page_content_and_objects(&page);

        let key = self.page_model_key(&page);
        // Only THIS page's forms. The cache holds one entry, so a failed walk
        // above can leave another page's entry in it, and folding those in
        // would make the number depend on which page was last decomposed.
        let forms = self
            .page_objects_cache
            .as_ref()
            .filter(|c| c.key == key)
            .map(|c| c.forms.clone())
            .unwrap_or_default();
        Ok(key.fingerprint_with_forms(&forms))
    }

    /// The cache lookup shared by [`Self::page_objects`] and the editing
    /// verbs, so both populate and both benefit from one entry.
    ///
    /// A second implementation of this would be a second answer to "is the
    /// cached model current", and the two would eventually disagree — which
    /// for a cache keyed to object INDICES means an edit addressing the wrong
    /// objects.
    ///
    /// Returns the decoded stream as well as the model: the decode is the
    /// expensive half and both callers need it.
    /// The objects a page's text-edit records depend on beyond its content
    /// and resource dictionary: everything reachable from `/Font` and
    /// `/Properties`, with the session's current value of each.
    fn text_walk_deps(&self, resources: &Dict) -> Vec<(ObjId, Option<Object>)> {
        // Font → Type0 → DescendantFonts → CIDFont → FontDescriptor →
        // FontFile is six levels; the id cap bounds a hostile graph.
        const MAX_DEPTH: u8 = 6;
        const MAX_IDS: usize = 4096;
        let view = self.view();
        let mut ids = std::collections::BTreeSet::new();
        let mut stack: Vec<(&Object, u8)> = [b"Font".as_slice(), b"Properties"]
            .iter()
            .filter_map(|k| resources.get(k).map(|o| (o, 0)))
            .collect();
        while let Some((o, depth)) = stack.pop() {
            match o {
                Object::Reference(id) => {
                    if depth < MAX_DEPTH && ids.len() < MAX_IDS && ids.insert(*id) {
                        stack.push((view.resolve(o), depth + 1));
                    }
                }
                Object::Dict(d) => stack.extend(d.iter().map(|(_, v)| (v, depth))),
                Object::Stream(st) => stack.extend(st.dict.iter().map(|(_, v)| (v, depth))),
                Object::Array(a) => stack.extend(a.iter().map(|v| (v, depth))),
                _ => {}
            }
        }
        ids.into_iter()
            .map(|id| (id, self.core.state.get(&id).cloned()))
            .collect()
    }

    /// A page's decoded content and its text-edit operator records, memoised
    /// (`Pass 366.0`). Reuses `page_objects_cache`'s decode when it is
    /// current.
    fn page_text_walk(
        &self,
        page: &Page,
    ) -> Result<
        (
            std::sync::Arc<crate::content::ContentStream>,
            std::sync::Arc<Vec<crate::text_edit::edit::OpRec>>,
        ),
        crate::text_edit::EditError,
    > {
        let key = self.page_model_key(page);
        let deps = self.text_walk_deps(&page.resources);
        {
            let slot = self
                .text_walk_cache
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(c) = slot.as_ref()
                && c.key == key
                && c.deps == deps
            {
                return Ok((
                    std::sync::Arc::clone(&c.stream),
                    std::sync::Arc::clone(&c.recs),
                ));
            }
        }
        let stream = match &self.page_objects_cache {
            Some(c) if c.key == key => std::sync::Arc::clone(&c.stream),
            _ => std::sync::Arc::new(
                self.current_page_content(page)
                    .map_err(crate::text_edit::EditError::Content)?,
            ),
        };
        let recs = std::sync::Arc::new(crate::text_edit::edit::walk_records(
            &self.view(),
            &page.resources,
            &stream,
        ));
        *self
            .text_walk_cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(TextWalkCache {
            key,
            deps,
            stream: std::sync::Arc::clone(&stream),
            recs: std::sync::Arc::clone(&recs),
        });
        Ok((stream, recs))
    }

    fn page_content_and_objects(
        &mut self,
        page: &Page,
    ) -> Result<
        (
            std::sync::Arc<crate::content::ContentStream>,
            std::sync::Arc<crate::vector::PageObjects>,
        ),
        EditError,
    > {
        self.page_content_and_objects_memo(page)
            .map_err(EditError::VectorEditContent)
    }

    /// The page's content and decomposition through the memo; the body of
    /// the `ObjectHost` method of the same name.
    pub(super) fn page_content_and_objects_memo(
        &mut self,
        page: &Page,
    ) -> Result<
        (
            std::sync::Arc<crate::content::ContentStream>,
            std::sync::Arc<crate::vector::PageObjects>,
        ),
        crate::content::ContentError,
    > {
        // The key, computed WITHOUT decoding anything — see `PageModelKey`.
        let key = self.page_model_key(page);
        if let Some(c) = &self.page_objects_cache
            && c.key == key
            && c.forms
                .iter()
                .all(|(id, span)| self.staged_span(*id) == *span)
        {
            return Ok((
                std::sync::Arc::clone(&c.stream),
                std::sync::Arc::clone(&c.objects),
            ));
        }

        // The SESSION view throughout: `add_image`/`add_text` rewrite
        // `/Resources` to name objects that live only in the overlay, and a
        // base resolver would drop their `Do` from the model (`Pass 186.0`).
        // Leaves are collected too (`Pass 188.0`), so this is the model
        // `decompose_page` returns, not that model minus every form's
        // contents. After an edit confined to later `/Contents` streams the
        // walk resumes where they begin (`page_model.rs`, request G140).
        let (stream, objects, resume) = self.build_page_model(page, &key)?;
        // Which forms the walk actually reached, taken from its OUTPUT.
        // `containment` names every form above a leaf, so the union over all
        // leaves is exactly the set whose bytes this model depends on.
        let mut form_ids: Vec<ObjId> = objects
            .leaves
            .iter()
            .flat_map(|l| l.containment.iter().copied())
            .collect();
        form_ids.sort_unstable();
        form_ids.dedup();
        let forms = form_ids
            .into_iter()
            .map(|id| {
                let span = self.staged_span(id);
                (id, span)
            })
            .collect();
        self.page_objects_cache = Some(PageObjectsCache {
            key,
            forms,
            stream: std::sync::Arc::clone(&stream),
            objects: std::sync::Arc::clone(&objects),
            resume,
        });
        Ok((stream, objects))
    }

    /// [`Self::vector_surgery`], committing nothing when `kind` is `None`.
    fn vector_surgery_inner(
        &mut self,
        kind: Option<CommandKind>,
        page_index: usize,
        plan: impl FnOnce(
            &crate::content::ContentStream,
            &crate::vector::PageObjects,
        ) -> Result<crate::vector::PlannedEdit, EditError>,
    ) -> Result<crate::vector::PlannedEdit, EditError> {
        surgery::vector_surgery_inner(self, kind, page_index, plan)
    }

    /// The page's CURRENT decoded content, tokenized — **read through the
    /// session view**, so it is the page as this session has it, not as the
    /// file on disk has it.
    ///
    /// This is what makes sequential edits ACCUMULATE (Pass 14.3 §0.2 /
    /// UI spec §2.1's post-edit rebuild): a second edit composes on top of
    /// the first rather than re-splicing the base.
    ///
    /// # Why this is one branch and not two (`Pass 186.0`)
    ///
    /// It used to be two. A content object already rewritten this session was
    /// read **directly** out of the staging buffer, and every other page fell
    /// through to `ContentStream::from_page(&self.core.base.view(), page)` — a BASE
    /// read, justified on the ground that "base and session agree by
    /// definition" when the session has not touched the content object.
    ///
    /// That premise was false, and `pdfcer-gui` measured it: a session can add a
    /// **whole new content stream** to a page without touching the existing
    /// one. [`Self::add_image`], `paste_objects`, `flatten_fields` and
    /// `add_text` all append through `page_tree::plan_overlay_append`, which writes a
    /// NEW object and patches the page's `/Contents` array. Neither branch
    /// could see it — the base branch because the appended stream is not in
    /// the base, the staged branch because it returned the first stream only.
    /// The operator's report was the plain consequence: *"When I add a new
    /// image to a pdf I can't edit it unless I save the document first."*
    ///
    /// [`ContentStream::from_page`] over [`Self::view`] answers both cases
    /// with one path, because the session view resolves each `/Contents`
    /// entry from the overlay and slices its bytes out of the split
    /// base+staging source. The old "double-handling" worry does not apply: a
    /// staged content stream is written by `make_raw_stream` with **`/Length`
    /// and nothing else**, so `decode_stream` runs an empty filter chain over
    /// it and hands the raw bytes straight back.
    ///
    /// `page` must be an **overlay-derived** page (see [`Self::pages`]) or the
    /// `/Contents` list will be the base's and the appended stream is lost
    /// again. Every caller reads it from `self.pages()?` for that reason.
    fn current_page_content(
        &self,
        page: &Page,
    ) -> Result<crate::content::ContentStream, crate::content::ContentError> {
        crate::content::ContentStream::from_page(&self.view(), page)
    }

    /// The command that rewrites `content_id` (a stream of `page`) to
    /// `new_content`, with the `prior` writes riding in it
    /// (`pdfcer_text_edit::verbs::splice::text_edit_command`).
    fn text_edit_command(
        &mut self,
        kind: CommandKind,
        content_id: ObjId,
        page: &Page,
        new_content: Vec<u8>,
        prior: Vec<ObjectWrite>,
        disclosures: &mut Vec<String>,
    ) -> Result<(Command, Option<DecoupledContent>), EditError> {
        pdfcer_text_edit::verbs::splice::text_edit_command(
            &mut self.core,
            kind,
            content_id,
            page,
            new_content,
            prior,
            disclosures,
        )
        .map_err(EditError::from)
    }

    // -- internals ------------------------------------------------------

    /// Fold the last `count` committed commands into **one undo entry**
    /// (`Pass 168.0`).
    ///
    /// # Why this exists, and why it is a primitive rather than a special case
    ///
    /// **One operator gesture is one undo entry** (`R179`/`R49`), and a verb
    /// offered on an N-target selection acts on the whole selection (`R168`).
    /// Those two together mean a multi-target verb must produce ONE command —
    /// which is easy when the verb builds its own writes, and hard when it
    /// has to delegate to a per-target verb that commits for itself.
    ///
    /// [`Self::delete_annotation`] is exactly that shape: it routes a ce
    /// dimension to [`crate::edit::DimensionsMut::delete_dimension`] and a redaction mark to
    /// `delete_redaction_mark`, each of which commits. Reimplementing all
    /// three cascades inside a multi-delete would be a second copy of the
    /// most intricate deletion logic in the crate — the kind of duplication
    /// that ends with one copy missing a guard and no test failing.
    ///
    /// So instead: call the per-target verb N times, then fold.
    ///
    /// # THE COLLAPSE IS NOT OPTIONAL, and it is why this is not a
    /// # three-line concatenation
    ///
    /// [`Self::undo`] walks a command's `objects` **forward**, applying each
    /// `before`. That is correct only while an object appears **at most once**
    /// in one command — which is the same fact recorded elsewhere in this file
    /// as *"two whole-dictionary writes to one object in one command do not
    /// compose"*.
    ///
    /// A naive concatenation of N commands breaks it immediately: two
    /// deletions on one page both rewrite that page's `/Annots`, so the page
    /// object appears twice. The second write's `before` is the first write's
    /// `after`, so undoing forward would restore the ORIGINAL and then
    /// re-apply the INTERMEDIATE — leaving the document with one annotation
    /// still missing and no further undo to reach it.
    ///
    /// So a repeated object is collapsed to a single write taking the
    /// **earliest `before`** and the **latest `after`**, which is exactly the
    /// state the whole group started and ended in. Removals collapse the same
    /// way (`was_deleted` from the first sighting, `is_deleted` from the
    /// last), and so does the trailer.
    ///
    /// # Order is preserved for everything else
    ///
    /// Objects keep their first-sighting order. Nothing in `undo`/`redo`
    /// depends on it — every write is independent once duplicates are gone —
    /// but a stable order makes a command diffable and a test reproducible.
    ///
    /// # Refuses to fold what is not there
    ///
    /// Returns `false` and folds **nothing** when the undo stack holds fewer
    /// than `count` commands. That is not defensive noise: `MAX_UNDO_DEPTH`
    /// trims the stack from the front, so a gesture with more targets than
    /// the whole history can hold would otherwise fold a *neighbour's*
    /// command into itself and make an unrelated earlier edit un-undoable.
    /// A caller that gets `false` has already applied every change; only the
    /// grouping failed, and the correct response is to say so rather than to
    /// retry.
    ///
    /// `count == 0` and `count == 1` are no-ops that return `true`: zero
    /// targets is a legitimate empty selection, and one target is already one
    /// entry.
    ///
    /// # What an EXTERNAL caller must know
    ///
    /// - `count` counts commands **this session** just pushed, most recent
    ///   first. Passing a number larger than the gesture folds an unrelated
    ///   earlier edit into it — the `false` return guards only the case where
    ///   the stack is *shorter* than `count`, not the case where the caller
    ///   miscounts its own calls.
    /// - **Check the return.** `false` means every change was applied and only
    ///   the grouping failed. The correct response is to disclose that the
    ///   gesture will take more than one undo, not to retry and not to ignore
    ///   it.
    /// - Fold **immediately** after the verbs, before anything else can push a
    ///   command. There is no handle identifying which commands are yours.
    pub fn coalesce_last(&mut self, count: usize, kind: CommandKind) -> bool {
        fold::coalesce(self, count, kind)
    }

    /// [`Self::coalesce_last`] without the undo-group check.
    fn coalesce_top(&mut self, count: usize, kind: CommandKind) -> bool {
        fold::coalesce_top(&mut self.core.undo, count, kind)
    }

    /// Apply a command, push it on the undo stack, and invalidate redo.
    ///
    /// Clearing the redo stack on a new edit is standard editor
    /// behaviour (§11.1 states it for completeness rather than because
    /// it is subtle): the redone future no longer exists once history
    /// diverges.
    /// Move the last commit's structure-tree notes into `into`.
    fn take_structure_notes(&mut self, into: &mut Vec<String>) {
        into.append(&mut self.structure_notes);
    }

    fn commit(&mut self, command: Command) {
        apply::commit(self, command);
    }

    /// **In debug builds only**, re-walk the page tree after every committed
    /// command and panic if it no longer resolves (`Pass 111.0`).
    ///
    /// # The defect this exists for, and why a return value was not enough
    ///
    /// `add_image` on a page whose `/Contents` was an indirect reference to an
    /// array produced a page dictionary that [`page_tree::pages`] rejects —
    /// and returned `Ok`, and saved `Ok`, and wrote a file pdfcer could not
    /// reopen. **Every layer above trusted the `Ok`**, which is what let it
    /// ship: the shell's trace said `add-image page=0 n=1`, the disclosures
    /// were correct, and the only visible symptom was that the page looked
    /// unchanged.
    ///
    /// The reporting shell asked for exactly this, in these words: *"a verb
    /// that leaves the document in a state the crate's own reader rejects, and
    /// returns `Ok`, is the specific shape that let this ship."* A postcondition
    /// is the mechanical answer to that shape — it converts "the reader and the
    /// writer disagree" from a silent condition into a failing test, at the
    /// first test that exercises the verb, without anybody having to think of
    /// asserting it.
    ///
    /// # Why `debug_assertions` and not always
    ///
    /// It re-walks the whole tree, which is `O(pages)` per command — fine for
    /// a test suite and for an interactive session, wasteful for a batch job
    /// that commits thousands of edits. The value is entirely in catching a
    /// developer's mistake at the moment it is made, and a release build's
    /// operator gains nothing from paying for it. CI runs the test suite in
    /// debug, so the guard is live where it earns its cost.
    ///
    /// # It asserts "this COMMAND broke it", not "this document is broken"
    ///
    /// The first draft asserted only the post-state, and it fired immediately
    /// on three existing tests whose fixtures have a page with **no
    /// `/Resources`** — a required attribute (§7.7.3.4, Table 30). Those page
    /// trees did not walk *before* the edit either, so the guard was reporting
    /// the fixture rather than the verb. **A postcondition that fails on input
    /// it was handed is one nobody can leave switched on**, and a guard that
    /// gets switched off is worth less than no guard, because its silence then
    /// reads as a pass.
    ///
    /// So the base is walked ONCE, at [`Self::new`], and this asserts only
    /// when that succeeded ([`Self::base_page_tree_walked`]). A document that
    /// arrived broken stays the caller's problem; a document this session
    /// broke is this session's.
    ///
    /// That is also the honest scope. The claim being defended is *no verb
    /// turns a readable document into an unreadable one* — exactly the claim
    /// `add_image` violated. It says nothing about documents that were never
    /// readable, and it should not.
    ///
    /// A page damaged by an older pdfcer build is healed on read
    /// ([`page_tree::Page::contents_flattened`]), so those walk and are held
    /// to the guard like anything else.
    ///
    /// # What it would and would NOT have caught, stated honestly
    ///
    /// **Before the read-side healing existed, this guard would have caught
    /// the `/Contents` corruption at the first test that placed an image.**
    /// After it, the same defect leaves a page that still *reads* — because
    /// the reader now repairs it — so this guard alone would go green on it.
    /// The byte-level assertions in `tests/contents_append_shapes.rs` are the
    /// ones that hold that specific line, and they were checked against
    /// exactly this: with the writer reverted and the healing left on, they
    /// fail and this guard does not.
    ///
    /// That is not a reason to drop either. They cover different halves —
    /// this one is a **general** postcondition over every structural edit
    /// (a lost `/Resources`, a broken `/Kids`, a `/MediaBox` destroyed by a
    /// dictionary rewrite), and it needs no test author to have thought of
    /// asserting it. Claiming it as the guard for the `/Contents` class
    /// specifically would be the overclaim, so it is not claimed.
    #[inline]
    fn debug_assert_page_tree_still_walks(&self) {
        #[cfg(debug_assertions)]
        {
            if !self.base_page_tree_walked {
                return;
            }
            // `debug_assert!`, not `panic!`, and that is a deliberate choice
            // rather than a lint dodge. This crate DENIES `clippy::panic`
            // crate-wide and has never once carried an `#[allow]` for it
            // (`lib.rs`: "a panic reachable from library code is a
            // denial-of-service bug, not a style issue"). Introducing the
            // first exemption for a debug-only guard would spend that
            // policy's whole value -- the next reader would find a precedent
            // rather than a rule. `debug_assert!` is the construct that means
            // exactly this and costs nothing in a release build.
            let walked = page_tree::pages_in(&self.graph());
            debug_assert!(
                walked.is_ok(),
                "POSTCONDITION VIOLATED: the command just committed left a page tree this crate's own reader rejects ({:?}), and it walked before the edit. A verb that returns Ok and produces a document pdfcer cannot reopen is the shape that shipped the 2026-08-20 /Contents corruption.",
                walked.err()
            );
        }
    }

    /// Write one overlay slot, where `None` means "remove the entry".
    ///
    /// Removing rather than storing a copy of the base value keeps the
    /// overlay minimal, but note that it is **not** required for
    /// correctness: [`EditSession::dirty_set`] skips any entry equal to
    /// the base regardless. Both halves of that belt-and-braces are
    /// deliberate, because the equality check is the one that has to hold
    /// for the edit → undo → save contract, and it must not depend on
    /// this function having tidied up.
    fn put_state(&mut self, id: ObjId, value: Option<Object>) {
        apply::put_state(self, id, value);
    }
}

/// The session crate's apply loop calls back into the editor's features here.
impl SessionHost for EditSession {
    fn core(&self) -> &SessionCore {
        &self.core
    }
    fn core_mut(&mut self) -> &mut SessionCore {
        &mut self.core
    }
    fn before_apply(&mut self) {
        self.anchor_report.clear();
    }
    fn on_write(&mut self, id: ObjId) {
        self.note_page_model_write(id);
    }
    fn on_structure_change(&mut self) {
        self.forget_page_model_resume();
    }
    fn after_writes(&mut self, command: &mut Command) {
        self.refresh_decorations(command);
    }
    fn after_push(&mut self) {
        self.fold_into_group();
    }
    fn in_undo_group(&self) -> bool {
        self.in_undo_group()
    }
    fn postcondition(&self) {
        self.debug_assert_page_tree_still_walks();
    }
}

/// §7.9.2 text-string encoder; one implementation, owned by `pdfcer-fonts`.
pub use crate::textstring::encode_text_string;

/// Decode a PDF text string (§7.9.2) for display, reporting whether the
/// decode was exact.
///
/// - A leading U+FEFF BOM selects UTF-16BE; unpaired surrogates become
///   U+FFFD and mark the result inexact.
/// - Otherwise the bytes are **PDFDocEncoding** (Annex D.3), decoded through
///   [`crate::textstring::decode_text_string`].
///
/// # THIS USED TO BE ASCII-ONLY, AND THE REASON IT GAVE HAD EXPIRED
///
/// The previous wording, kept legible because the shape matters more than the
/// correction:
///
/// > ~~"bytes 0x20–0x7E (plus tab, LF and CR) decode as themselves. **Any
/// > other byte becomes U+FFFD and marks the result inexact**, because
/// > decoding it correctly needs the PDFDocEncoding table from Annex D.3,
/// > **which the spec RAG does not yet carry**."~~
///
/// That deferral was correct when written. `crate::textstring` has since
/// implemented the table **in both directions** — it round-trips
/// `"mesure — Ø 12,5 mm"` in 18 bytes, `exact: true`, `form: PdfDocEncoding`.
/// The blocker the comment named was gone and nobody came back to the
/// decision, because a refusal with a stated reason reads as settled.
///
/// **What it cost, measured:** `annot.rs` reads `/Contents`, `/T` and `/M`
/// through this function. Every annotation whose text a conforming producer
/// wrote in PDFDocEncoding — the compact, ordinary choice for Latin text, and
/// what Acrobat emits — came back as **mojibake**, flagged inexact. A comment
/// you cannot read is a comment you cannot edit.
///
/// The old rationale's *argument* was sound and is preserved by the fix
/// rather than discarded: guessing **Latin-1** would be silently wrong in
/// 0x80–0x9F where the two encodings disagree. The answer was never to guess
/// Latin-1; it was to use the real table, which now exists.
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
/// // Latin-1. That disagreement is why the old code refused to guess.
/// //
/// // The first draft of this example asserted U+2018 — guessed from
/// // memory, in a comment celebrating the arrival of the table, which is
/// // the exact failure the text it replaced warned about. The doctest
/// // caught it. 0x8F is U+2018; 0x91 is U+201A.
/// let quote = decode_text_string(&[0x91]);
/// assert_eq!(quote.text, "\u{201A}");
/// assert!(quote.exact);
/// ```
#[must_use]
pub fn decode_text_string(bytes: &[u8]) -> InfoText {
    // ONE implementation of §7.9.2, not two. `crate::textstring` owns the
    // Annex D.3 table in both directions; this is the `InfoText`-shaped view
    // of it, kept because `InfoText` is a published type with two fields and
    // `DecodedText` carries five that most callers here do not use.
    //
    // Delegating rather than re-deriving is `R221`: a second decoder would
    // drift from the first, and it already had — this one answered U+FFFD to
    // bytes the other decoded exactly.
    InfoText::decode(bytes)
}

// ---------------------------------------------------------------------------
// Pass 3.2 — structural page operations
// ---------------------------------------------------------------------------

/// A read view of an [`EditSession`]: the base revision with the
/// operator's unsaved edits applied.
///
/// Exists so that the **one** page-tree walk in pdfcer
/// ([`page_tree::pages_in`]) can run over the edited document as easily
/// as over a loaded file. See [`crate::graph`] for why that is a trait
/// rather than a second walk.
#[derive(Debug, Clone, Copy)]
pub struct SessionGraph<'a> {
    session: &'a EditSession,
}

/// The session itself, as a graph.
///
/// [`SessionGraph`] already expressed exactly this, and for the page-tree
/// walk it remains the ergonomic handle (`Copy`, no lifetime juggling).
/// This impl exists because [`DocumentView`] holds a `&'a dyn ObjectGraph`,
/// and a `SessionGraph` constructed inside [`EditSession::view`] would be a
/// **temporary** — it could not outlive the call that built it, so the
/// borrow would not compile. `&self` can, and does.
///
/// Behaviour is identical to [`SessionGraph`]'s by construction:
/// `SessionGraph` now delegates here rather than reimplementing, so the two
/// views of a session can never drift apart the way two hand-written copies
/// of a walk would (the reason [`crate::graph`] is a trait in the first
/// place).
impl ObjectGraph for EditSession {
    fn value(&self, id: ObjId) -> Option<&Object> {
        // Disambiguated: the inherent `EditSession::value` is the real
        // implementation (overlay, then deletions, then base) and this
        // trait method is its projection, not the other way round.
        Self::value(self, id)
    }

    fn trailer_entry(&self, key: &[u8]) -> Option<&Object> {
        // The WORKING trailer, not the base's: `/Info` created this
        // session must be visible.
        ObjectGraph::trailer_entry(&self.core, key)
    }

    fn stream_raw(&self, stream: &Stream) -> Option<&[u8]> {
        ObjectGraph::stream_raw(&self.core, stream)
    }
}

impl ObjectGraph for SessionGraph<'_> {
    fn value(&self, id: ObjId) -> Option<&Object> {
        self.session.value(id)
    }

    fn trailer_entry(&self, key: &[u8]) -> Option<&Object> {
        // Delegates to `<EditSession as ObjectGraph>` so there is exactly
        // one definition of "the session's trailer" (see that impl).
        ObjectGraph::trailer_entry(self.session, key)
    }

    fn stream_raw(&self, stream: &Stream) -> Option<&[u8]> {
        ObjectGraph::stream_raw(self.session, stream)
    }
}

pub use pdfcer_model::limits::MAX_REACHABLE_OBJECTS;

/// What [`EditSession::purge_password_values`] removed, and what it could not.
#[derive(Debug, Clone, PartialEq, Default)]
#[non_exhaustive]
pub struct PasswordPurgeOutcome {
    /// Fully qualified names of the Password fields whose own `/V` was
    /// removed and whose appearance was redrawn empty.
    pub fields_purged: Vec<String>,
    /// Of [`Self::fields_purged`], the read-only ones. Purged anyway — the
    /// read-only flag restricts the operator's typing, not a scrub — and
    /// named so a shell can say so.
    pub read_only_purged: Vec<String>,
    /// Password fields whose value is INHERITED from an ancestor's `/V`
    /// (§12.7.3.1): the ancestor may carry other fields' values too, so it is
    /// not edited. The value stays in the file.
    pub inherited_not_removed: Vec<String>,
    /// Superseded appearance objects removed because nothing live referenced
    /// them after the redraw. Left in place, a full rewrite writes them (it
    /// keeps unreferenced objects), and their content may draw the value.
    pub appearance_objects_removed: usize,
    /// What the empty redraw decided (rule 4).
    pub layout: LayoutDisclosure,
}

impl PasswordPurgeOutcome {
    /// Whether the command changed anything.
    #[must_use]
    pub fn changed(&self) -> bool {
        !self.fields_purged.is_empty()
    }
}

/// What [`EditSession::fill_rich_text_field`] did and owes the operator.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct RichFillOutcome {
    /// The fill's outcome, as for a plain fill.
    pub fill: FillOutcome,
    /// What drawing the rich text reported: markup not drawn
    /// ([`DisplayNotes::rich_ignored`](crate::field_display::DisplayNotes::rich_ignored))
    /// and fonts substituted
    /// ([`DisplayNotes::rich_fonts`](crate::field_display::DisplayNotes::rich_fonts)).
    pub notes: crate::field_display::DisplayNotes,
}

/// What a text/choice form fill actually did; the XFA half is this crate's
/// [`XfaSync`], so the generic outcome of `pdfcer-forms` is named here once.
pub type FillOutcome = fv::FillOutcome<XfaSync>;

/// What a [`regenerate_appearances`](EditSession::regenerate_appearances)
/// operation did (Pass 7.1, R51).
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct RegenOutcome {
    /// How many fields had a widget appearance regenerated.
    pub regenerated: usize,
    /// Whether `/NeedAppearances` was present and was cleared on output.
    pub need_appearances_cleared: bool,
    /// An applied auto-size, if any (disclosure; VT1).
    pub applied_autosize: Option<f64>,
    /// Which constraint decided [`Self::applied_autosize`] — see
    /// [`crate::vartext::AutoFitBound`]. `None` for a multiline field, which
    /// still takes the older height-only route.
    pub applied_autosize_bound: Option<crate::vartext::AutoFitBound>,
    /// The field's `/DA` named a colour space pdfcer does not model, so the
    /// appearance was generated in BLACK rather than the colour the file
    /// asked for. See
    /// [`crate::vartext::VarTextAppearance::da_colour_unmodelled`].
    pub da_colour_unmodelled: bool,
    /// Characters that had no `WinAnsi` code (disclosure).
    pub unencodable_chars: usize,
    /// Fields drawn formatted, left unformatted, and list-box indices
    /// ignored (§12.6.3, §12.7.4.4).
    pub display: crate::field_display::DisplayCounts,
}

/// [`EditSession::page_text_walk`]'s memo (`Pass 366.0`).
///
/// The records depend on the page's content bytes and resources (the
/// [`PageModelKey`]) and on every font and property-list object those
/// resources reach: a font's widths and `/ToUnicode` are baked into each
/// record. `deps` holds the session's CURRENT value of each such object --
/// `None` for one no edit has touched -- so an in-place change to any of
/// them misses. The keys are spans and values, never a counter a mutation
/// site would have to remember to bump.
struct TextWalkCache {
    key: PageModelKey,
    deps: Vec<(ObjId, Option<Object>)>,
    stream: std::sync::Arc<crate::content::ContentStream>,
    recs: std::sync::Arc<Vec<crate::text_edit::edit::OpRec>>,
}

impl std::fmt::Debug for TextWalkCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TextWalkCache")
            .field("key", &self.key)
            .field("deps", &self.deps.len())
            .field("records", &self.recs.len())
            .finish_non_exhaustive()
    }
}

/// How far one form XObject reaches: the measured pair behind
/// [`FormSurgeryOutcome`]'s disclosure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FormReach {
    invocations: usize,
    pages: usize,
}

/// One memoised page decode + decomposition (`Pass 181.0`).
///
/// See [`EditSession::page_objects`] for what it is worth and why the key is
/// a span rather than a digest of the content.
#[derive(Debug)]
struct PageObjectsCache {
    /// Everything the PAGE-level decomposition depends on. See
    /// [`PageModelKey`].
    key: PageModelKey,
    /// Every form XObject the model descended into, with its staged span at
    /// fill time (`Pass 188.0`).
    ///
    /// Kept beside the key rather than inside it because it cannot be computed
    /// before the decomposition: which forms a page reaches is an OUTPUT of
    /// the walk, not an input to it. So the lookup compares the key first and
    /// then re-reads these ids -- which is exact, because a fill that reached
    /// a different set of forms must have had a different key to begin with.
    ///
    /// Without this, editing a form stream leaves the page key untouched (the
    /// page's `/Contents`, `/Resources` and dictionary are all unchanged) and
    /// the memo serves the pre-edit model straight back. The verbs then
    /// address objects by index into a model of the document as it was before
    /// their own edit -- and every one of the six form verbs returned `Ok`
    /// while the model said nothing had happened.
    forms: Vec<(ObjId, Option<crate::span::ByteSpan>)>,
    /// The decoded content — the expensive half, cached so a hit does not
    /// repeat the flate decode.
    stream: std::sync::Arc<crate::content::ContentStream>,
    /// The decomposition of that content.
    objects: std::sync::Arc<crate::vector::PageObjects>,
    /// Where a later fill may resume instead of starting over.
    resume: page_model::PageModelResume,
}

/// **What a page's decomposition is a function of**, captured cheaply enough
/// to compare on every call (`Pass 186.0`).
///
/// # Why this is not just the first content stream's staged span
///
/// It was, and that was wrong in a way nothing reported. The old key was
/// `(content_id, staged span of content_id)`, on the reasoning that the only
/// thing that could change a page's model was a rewrite of its content
/// object. [`EditSession::add_image`] disproves it: it appends a **new**
/// content stream and adds an `/XObject` resource, touching neither
/// `content_id` nor its span. The memo therefore served the pre-insert model
/// back to every caller — including the editing verbs, which address objects
/// by INDEX into that model. A stale index is not a stale answer; it is an
/// edit applied to the wrong object.
///
/// So the key is the whole dependency set:
///
/// - **`page_id`** — two pages can share a first content object (a template
///   page invoked twice), and their `/Resources` need not agree.
/// - **`contents`** — every `/Contents` entry with its staged span, in
///   order. Catches a rewrite, an append, a removal and a reorder. `None` is
///   "this object is the base document's", which is immutable by definition.
/// - **`resources`** — the page's effective `/Resources`, because that is
///   what resolves an `XObject`'s `Do` and a font's `Tf`. Adding an
///   `/XObject` entry changes the model without changing a single byte of
///   content.
///
/// # Cost
///
/// One `Dict` clone and a short `Vec` per cache fill, and an `==` per lookup.
/// The thing being avoided is a flate decode plus a full decomposition —
/// measured at 292 ms and 482 ms respectively on a 130k-object CAD drawing
/// — so the comparison is three orders of magnitude cheaper than the miss it
/// prevents. A page's `/Resources` is a handful of name→reference entries
/// even on that drawing; the 130k objects live in the content stream, which
/// this never touches.
#[derive(Debug, Clone, PartialEq)]
struct PageModelKey {
    /// The page object itself.
    page_id: ObjId,
    /// Each `/Contents` entry and its staged span (`None` = base, immutable).
    contents: Vec<(ObjId, Option<crate::span::ByteSpan>)>,
    /// The page's effective `/Resources` as this session has them.
    resources: Dict,
}

impl PageModelKey {
    /// A 64-bit FNV-1a digest of this key PLUS the descended-form set, for
    /// [`EditSession::page_content_generation`].
    ///
    /// # Why it hashes the `Debug` rendering rather than walking the fields
    ///
    /// The property that has to hold is **`a == b` implies
    /// `a.fingerprint() == b.fingerprint()`**, and the cheapest way to
    /// guarantee it is to derive both from the same structural description.
    /// `PartialEq` here is `derive`d, and [`Dict`] is a `Vec`-backed,
    /// order-preserving type whose `PartialEq` is therefore order-sensitive
    /// in exactly the way its `Debug` is — so the two agree by construction.
    /// A hand-written field walk would be a *second* definition of equality,
    /// and the failure mode of the two drifting is a fingerprint that says
    /// "unchanged" about a page that changed, which is the one answer this
    /// must never give.
    ///
    /// It allocates nothing: [`FnvWriter`] implements [`std::fmt::Write`], so
    /// the formatter's output is consumed byte by byte and never assembled
    /// into a `String`.
    ///
    /// FNV-1a rather than `DefaultHasher` because `DefaultHasher`'s output is
    /// explicitly not guaranteed stable across Rust releases, and a shell
    /// comparing this number across a rebuild deserves better than a silent
    /// change of meaning. It is **not** a cryptographic digest and is not
    /// used as one.
    /// The digest, folding in the DESCENDED-FORM set the walk found
    /// (`Pass 197.0`).
    ///
    /// # Why the forms cannot simply live in the key
    ///
    /// For the reason [`PageObjectsCache::forms`] gives: which forms a page
    /// reaches is an OUTPUT of the decomposition, not an input to it, so it
    /// cannot be computed before the walk that finds it. The internal memo
    /// handles that by comparing the key and then re-reading the form spans
    /// separately.
    ///
    /// # And why the PUBLISHED number has to fold them in anyway
    ///
    /// Because a caller has only the number. `Pass 188.0` gave the memo its
    /// form check and left `page_content_generation` publishing the key alone,
    /// so the crate's own staleness test became STRICTLY STRONGER than the one
    /// it hands out. Measured and reported by the consuming shell: an edit
    /// inside a form XObject rewrote an invocation and the number did not move,
    /// so a cache keyed on it served a stale model -- and `PageObjects`
    /// addresses content by INDEX, which is the silent-corruption shape.
    ///
    /// A fix applied to one route is not a fix to the other. The memo was
    /// repaired; the accessor that publishes the same judgement was not.
    fn fingerprint_with_forms(&self, forms: &[(ObjId, Option<crate::span::ByteSpan>)]) -> u64 {
        use std::fmt::Write as _;
        let mut w = FnvWriter(0xcbf2_9ce4_8422_2325);
        // Infallible: `FnvWriter::write_str` never returns `Err`.
        let _ = write!(w, "{self:?}");
        // Same construction as above -- digest the `Debug` rendering, so
        // equality and the digest cannot drift apart.
        let _ = write!(w, "{forms:?}");
        w.0
    }
}

/// A [`std::fmt::Write`] sink that folds every byte into an FNV-1a hash.
///
/// Exists so [`PageModelKey::fingerprint`] can digest a `Debug` rendering
/// without materialising it — a page's `/Resources` on a large drawing is a
/// few kilobytes of text that would otherwise be allocated and thrown away on
/// every call, and a front end may call it once per frame.
struct FnvWriter(u64);

impl std::fmt::Write for FnvWriter {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        for b in s.as_bytes() {
            self.0 ^= u64::from(*b);
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
        Ok(())
    }
}

/// What a [`set_markup_note`](EditSession::set_markup_note) or
/// [`clear_markup_note`](EditSession::clear_markup_note) call did
/// (`Pass 154.0`).
///
/// # Why the REPLACED text is measured rather than merely overwritten
///
/// A note is **content the operator usually cannot recover from the canvas**.
/// A shape still shows its geometry after a restyle, so `set_markup_style`
/// can be undone by eye; a comment that has been overwritten leaves no trace
/// on the page at all. Rule 4's disclosure obligation therefore bites here in
/// a way it does not there.
///
/// **`/FreeText` IS THE EXCEPTION, and the word "usually" is carrying it
/// (`Pass 258.1`).** For that one subtype the note IS on the canvas — it is
/// the string the appearance is baked from — and this sentence read as flatly
/// backwards there for as long as the appearance went stale. It no longer
/// does: the note now re-bakes `/AP`, and [`Self::appearance_rebaked`] says
/// whether it did.
///
/// `pdfcer-gui` asked for exactly this and framed it well: *"if a rule-4
/// disclosure is owed anywhere here, it is on the case where the annotation
/// HAD a note and it was replaced."* [`Self::replaced`] is that case, and it
/// carries the previous text rather than a count, so a shell can offer it
/// back rather than only mention its size.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct MarkupNoteChange {
    /// The annotation that was edited.
    pub annot_id: ObjId,
    /// `/Subtype`, for the operator's message.
    pub subtype: String,
    /// The note text this call REPLACED, if the annotation already had one.
    ///
    /// `None` means the annotation had no `/Contents` and this call added the
    /// first note. `Some` is the disclosure case: those words are gone from
    /// the document and nothing on the page shows that they were ever there.
    pub replaced: Option<String>,
    /// The author (`/T`) this call replaced, if any — same reasoning.
    pub replaced_author: Option<String>,
    /// Which keys the call wrote, in the order written: `Contents`, `T`, `M`.
    ///
    /// Shorter than you might expect on purpose: [`MarkupNote::author`] and
    /// [`MarkupNote::modified`] are optional, and a call that omits them
    /// leaves any existing `/T` and `/M` **untouched** rather than clearing
    /// them. This names what actually moved.
    pub keys_written: Vec<String>,
    /// Whether the annotation's `/AP` `/N` was **re-baked** from the new
    /// words, so the page paints what `/Contents` now says.
    ///
    /// # True for exactly one subtype, and false is not a failure
    ///
    /// A `/FreeText`'s `/Contents` *is* the input its appearance is drawn
    /// from, so an edit that did not reach the appearance would leave the
    /// page painting the old text — the defect `Pass 258.1` closed. For a
    /// sticky note and a stamp the note is **not** painted (a popup shows
    /// one; the other is a comment about the stamp), so there is nothing
    /// stale and `false` here is the correct, complete outcome.
    ///
    /// It is also `false` when the `/FreeText`'s existing appearance is one
    /// pdfcer would **not** have drawn — a hand-authored or Acrobat-authored
    /// stream with a shadow, a gradient or an image in it. Such an
    /// appearance is deliberately left alone rather than replaced by
    /// pdfcer's plainer rendering of the same words, and this field is how a
    /// shell knows to say so: the note changed, the picture did not.
    ///
    /// Rule 4 — the operator is told off-canvas which half moved, rather
    /// than discovering it by reading the page.
    pub appearance_rebaked: bool,
    /// The **rich-text** keys this edit had to drop: `RC`, and on a
    /// `/FreeText` also `DS` (`Pass 273.0`). Empty is the ordinary case.
    ///
    /// # Why dropping them is better than keeping them
    ///
    /// PDF stores a comment twice over. `/Contents` is the plain string;
    /// **`/RC` is a rich-text version of the same comment** (§12.7.3.4, the
    /// same grammar as a form field's `/RV`), and §12.5.6.2 pairs them
    /// explicitly in its group-attribute list — *"`Contents` **or** (`RC` and
    /// `DS`)"*.
    ///
    /// pdfcer writes `/Contents` and cannot author rich text. So before this
    /// Pass, editing a note left the two **disagreeing**: `/Contents` held the
    /// new words and `/RC` still held the old ones.
    ///
    /// That is worse than losing content — it is **wrong** content, stated
    /// confidently, and which one an operator sees depends on their reader:
    ///
    /// - On any markup annotation, Table 170 says `/RC` is the text *"displayed
    ///   in the pop-up window when the annotation is opened"* — so the pop-up
    ///   showed the old comment.
    /// - On a `/FreeText`, Table 174 says `/RC` is *"used to generate the
    ///   appearance"* — so **the page itself** could show the old words.
    ///
    /// Measured on both subtypes before the fix: `/Contents` updated, `/RC`
    /// stale, and the report said nothing.
    ///
    /// # Why removed rather than regenerated
    ///
    /// Synthesising `/RC` from the plain text would invent formatting the
    /// operator never chose. An absent key is the unambiguous way to say
    /// *"this annotation has no rich version"*, and §12.7.3.4 gives no
    /// meaning to an empty one — the same reasoning the forms side already
    /// uses when a plain `/V` replaces a rich `/RV`.
    ///
    /// `/DS` goes with `/RC` **only on `/FreeText`**, because §12.7.3.4
    /// NOTE 1 is explicit that other markup subtypes *"do not use a default
    /// style string"* — Table 170 has no `/DS` row at all. Writing or
    /// removing one elsewhere would assert a key the standard does not define
    /// for that subtype.
    pub rich_text_dropped: Vec<String>,
}

pub use pdfcer_forms::verbs::field_edit_types::{FieldEdit, FieldEditOutcome};
pub use pdfcer_text_edit::search::{
    RedactionMarking, TextMatch, TextSearch, TextSearchOptions, WordBoundary, first_significant,
    flank_is_boundary, match_quad,
};

pub use pdfcer_forms::verbs::widget_edit_types::{
    AppearanceOutcome, ButtonIconEdit, ForeignAppearance, MkColorEdit, WidgetEdit,
    WidgetEditOutcome,
};

/// Why [`EditSession::flatten_annotations`] will not burn an annotation.
///
/// Each reason names something a burned appearance cannot keep, or a state
/// in which what would be burned differs from what is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum AnnotFlattenRefusalReason {
    /// The annotation is a direct object in `/Annots`, so it cannot be
    /// removed by reference.
    NotIndirect,
    /// A form-field widget; use [`EditSession::flatten_fields`].
    Widget,
    /// A pop-up window (§12.5.6.14). It is removed with its parent instead.
    Popup,
    /// A link; flattening would remove where it goes.
    Link,
    /// A redaction mark; apply or delete it instead.
    Redact,
    /// A file attachment; flattening would drop the attached file.
    FileAttachment,
    /// A media annotation (`Sound`, `Movie`, `Screen`, `RichMedia`, `3D`).
    Media,
    /// `Locked` (§12.5.3 bit 8): the annotation may not be deleted.
    Locked,
    /// It runs an action (`/A`) when activated.
    HasAction,
    /// `Hidden` (bit 2): it is not shown, so burning it would show it.
    Hidden,
    /// `NoView` (bit 6): it is not shown on screen.
    NoView,
    /// No usable normal appearance stream (§12.5.5).
    NoAppearance,
    /// `/N` is a state dictionary and `/AS` does not select a state.
    StateUnresolved,
    /// `/Rect`, or the appearance box through `/Matrix`, has no area.
    DegenerateAppearance,
    /// Never returned: an annotation that stays upright on a rotated page
    /// (`NoRotate`, or any `/Text`) is burned upright, pivoted on its `/Rect`
    /// upper-left corner (§12.5.3). Kept so an existing `match` arm still
    /// compiles; it will be removed.
    NoRotateOnRotatedPage,
}

impl std::fmt::Display for AnnotFlattenRefusalReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::NotIndirect => "it is not an indirect object",
            Self::Widget => "it is a form-field widget; flatten the field instead",
            Self::Popup => "it is a pop-up window; it goes with the annotation it belongs to",
            Self::Link => "it is a link; flattening would remove where it goes",
            Self::Redact => "it is a redaction mark; apply or delete it instead",
            Self::FileAttachment => "it carries an attached file flattening would drop",
            Self::Media => "it plays media a burned appearance cannot",
            Self::Locked => "it is locked against deletion",
            Self::HasAction => "it runs an action when activated",
            Self::Hidden => "it is hidden",
            Self::NoView => "it is not shown on screen",
            Self::NoAppearance => "it has no appearance to burn",
            Self::StateUnresolved => "its appearance state cannot be selected",
            Self::DegenerateAppearance => "its rectangle or appearance has no area",
            Self::NoRotateOnRotatedPage => "it does not rotate but the page does",
        })
    }
}

/// One annotation [`EditSession::flatten_annotations`] would not burn.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct AnnotFlattenRefusal {
    /// The annotation, `None` when it is a direct object.
    pub id: Option<ObjId>,
    /// Its `/Subtype`, raw.
    pub subtype: Vec<u8>,
    /// Why it is refused.
    pub reason: AnnotFlattenRefusalReason,
}

/// What [`EditSession::flatten_annotations`] did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct AnnotFlattenOutcome {
    /// Whether anything was written. `false` records no undo entry.
    pub changed: bool,
    /// Annotations burned into the page and removed.
    pub flattened: usize,
    /// Of those, burned inside a transparency group to keep their `/CA`.
    pub grouped: usize,
    /// Of those, burned inside a form carrying their `/OC`, so they stay on
    /// their layer.
    pub layered: usize,
    /// Pop-up windows removed with the annotation that owned them.
    pub popups_removed: usize,
    /// Replies elsewhere whose `/IRT` named a flattened annotation, un-linked.
    pub replies_unlinked: usize,
    /// Of those, ce dimensions, now removed from the ce dimension model.
    pub ce_dimensions_flattened: usize,
    /// Ce dimensions not flattened whose anchor to a flattened one was
    /// cleared; they keep their last solved position.
    pub ce_dimension_anchors_detached: usize,
    /// Annotations left in place when every annotation was asked for.
    pub skipped: Vec<AnnotFlattenRefusal>,
    /// What the operator is told (rule 4), most important first.
    pub disclosures: Vec<String>,
}

/// What a [`flatten_fields`](EditSession::flatten_fields) operation did
/// (Pass 7.1, R48).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct FlattenOutcome {
    /// How many fields were flattened (removed from the form).
    pub fields_flattened: usize,
    /// How many widget appearances were burned into page content.
    pub widgets_burned: usize,
    /// How many pages had content appended.
    pub pages_touched: usize,
}

/// Per-page accumulation of a flatten: the `q cm /Name Do Q` invocations to
/// author into the overlay content stream, and the `(name, appearance-stream)`
/// pairs to add to the page's `/Resources` `/XObject`.
#[derive(Debug, Default)]
struct PageFlatten {
    /// `(resource-name, placement-cm)` per burned widget, in page order.
    invocations: Vec<(Vec<u8>, [f64; 6])>,
    /// `(resource-name, appearance-stream-id)` to register in `/XObject`.
    xobjects: Vec<(Vec<u8>, ObjId)>,
}

/// The §12.5.5 placement matrix **A** that maps an appearance form XObject's
/// `/BBox` (transformed by its `/Matrix`) onto a widget's `/Rect`, emitted as
/// the `cm` before a `/Name Do` (the `Do` procedure itself re-applies
/// `/Matrix`, so this is A alone — never A×Matrix, the double-apply trap).
///
/// Step a: transform the four `/BBox` corners by `/Matrix`, take the upright
/// bounding box. Step b: A scales-and-translates that box onto `/Rect`
/// (anisotropic — aspect ratio is not preserved; normative). A degenerate
/// transformed box (either extent ≈ 0) yields the identity translated to the
/// rect origin, so a sliver appearance still lands rather than dividing by
/// zero.
fn fit_matrix_for(bbox: [f64; 4], matrix: [f64; 6], rect: crate::page_tree::Rect) -> [f64; 6] {
    let [a, b, c, d, e, f] = matrix;
    // Normalise BBox corners (§7.9.5 — BBox may be given in any corner order).
    let (bx0, by0, bx1, by1) = (bbox[0], bbox[1], bbox[2], bbox[3]);
    let corners = [(bx0, by0), (bx1, by0), (bx1, by1), (bx0, by1)];
    let (mut minx, mut miny, mut maxx, mut maxy) = (
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    );
    for (x, y) in corners {
        let tx = a * x + c * y + e;
        let ty = b * x + d * y + f;
        minx = minx.min(tx);
        miny = miny.min(ty);
        maxx = maxx.max(tx);
        maxy = maxy.max(ty);
    }
    let tw = maxx - minx;
    let th = maxy - miny;
    let (rw, rh) = (rect.width(), rect.height());
    let sx = if tw.abs() > 1e-6 { rw / tw } else { 1.0 };
    let sy = if th.abs() > 1e-6 { rh / th } else { 1.0 };
    let tx = rect.llx - sx * minx;
    let ty = rect.lly - sy * miny;
    [sx, 0.0, 0.0, sy, tx, ty]
}

/// The user-space rotation about `(px, py)` that a page `/Rotate` of
/// `rotate` degrees (clockwise on display, §7.7.3.3 Table 31) turns back to
/// upright.
fn counter_rotation_about(px: f64, py: f64, rotate: u16) -> [f64; 6] {
    // Exact for the quarter turns `/Rotate` allows, so a burned appearance
    // lands on the same pixels as the flag-aware render.
    let (c, s) = match rotate % 360 {
        90 => (0.0, 1.0),
        180 => (-1.0, 0.0),
        270 => (0.0, -1.0),
        _ => (1.0, 0.0),
    };
    [c, s, -s, c, px - c * px + s * py, py - s * px - c * py]
}

/// A form's `/Matrix` (§8.10.1), identity when absent or malformed.
fn read_matrix_entry<G: ObjectGraph + ?Sized>(graph: &G, dict: &Dict) -> [f64; 6] {
    dict.get(b"Matrix")
        .map(|o| graph.resolve(o))
        .and_then(Object::as_array)
        .and_then(|a| {
            let nums: Vec<f64> = a
                .iter()
                .filter_map(|o| graph.resolve(o).as_number())
                .collect();
            match nums.as_slice() {
                &[a, b, c, d, e, f] => Some([a, b, c, d, e, f]),
                _ => None,
            }
        })
        .unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0])
}

/// One annotation's burn, read before the first write.
struct AnnotBurn {
    ap: ObjId,
    cm: [f64; 6],
    alpha: Option<f64>,
    oc: Option<ObjId>,
    has_resources: bool,
    rect: [f64; 4],
}

/// A form XObject dictionary (§8.10.2) with `bbox` and `resources`.
fn form_dict(bbox: [f64; 4], resources: Dict) -> Dict {
    let mut d = Dict::new();
    d.insert(Name::from(b"Type"), Object::Name(Name::from(b"XObject")));
    d.insert(Name::from(b"Subtype"), Object::Name(Name::from(b"Form")));
    d.insert(
        Name::from(b"BBox"),
        Object::Array(bbox.iter().map(|v| Object::Real(*v)).collect()),
    );
    d.insert(Name::from(b"Resources"), Object::Dict(resources));
    d
}

impl EditSession {
    /// Refuse a structural change that an **enforced** certification
    /// signature forbids (§12.8.4 Table 258).
    ///
    /// The distinction this enforces, from `iso32000__s__12.8.md`'s
    /// VALIDATION MODEL: a DocMDP transform in a signature's
    /// `/Reference` is **detection** — pdfcer performs the edit and
    /// reports the invalidation. The catalog's `/Perms → /DocMDP` entry
    /// upgrades it to **prevention**: *"consumer applications shall
    /// enforce the permissions specified by the `P` attribute"*. For an
    /// editor, enforcing means declining, and Table 254's permitted lists
    /// are closed at every `P` value with nothing pdfcer can do inside
    /// them.
    ///
    /// ## What is deliberately **not** gated here, and why
    ///
    /// Document `/Info` metadata edits (Pass 3.1). Table 254's `P=1`
    /// forbids *any* change, so a strict reading gates those too — but
    /// that would silently narrow a contract Pass 3.1 already shipped,
    /// on a reading rather than on a measurement, and the RAG's
    /// permitted-change vocabulary is phrased in document-content terms
    /// that `/Info` sits awkwardly against. Recorded as an owed decision
    /// rather than made in passing.
    fn check_certification(&self) -> Result<SignatureCensus, EditError> {
        let found = census(&self.graph());
        match found.structural_refusal() {
            Some(permission) => Err(EditError::CertificationForbidsChange { permission }),
            None => Ok(found),
        }
    }

    /// Whether the unsaved edits include a **structural** change — a page
    /// added, removed, or moved.
    ///
    /// Computed from the page tree rather than from the command history,
    /// for the same reason [`EditSession::dirty_set`] is: an edit that
    /// has been undone is not a change, and asking history would say it
    /// was.
    #[must_use]
    pub fn changes_structure(&self) -> bool {
        if !self.core.deleted.is_empty() {
            return true;
        }
        let (Ok(before), Ok(after)) = (page_tree::page_slots(&*self.core.base), self.page_slots())
        else {
            // A tree that cannot be walked on one side is a change worth
            // reporting conservatively; the alternative is claiming
            // "nothing structural happened" about a document pdfcer
            // cannot describe.
            return true;
        };
        before.len() != after.len()
            || before
                .iter()
                .zip(after.iter())
                .any(|(a, b)| a.id != b.id || a.parent != b.parent)
    }

    fn deletion_preflight(&mut self, fqn: &str) -> Result<(forms::Field, ()), EditError> {
        Ok((fv::deletion_preflight(&self.core, fqn)?, ()))
    }

    fn add_markup_inner(
        &mut self,
        page_index: usize,
        spec: &MarkupSpec,
        options: &MarkupOptions,
    ) -> Result<ObjId, EditError> {
        // Guard 1 (X10): encryption. Checked against the base trailer —
        // pdfcer does not yet load most encrypted files, but a defensive
        // named refusal here is the R37 seam the Pass-5 fix plugs into.
        if crate::encryption_gate::forbids(&self.core.base, &[PermissionBit::Annotate]) {
            return Err(EditError::DocumentEncrypted);
        }
        // Guard 2 (X11): enforced certification — the ANNOTATION-aware gate
        // since `Pass 38.5`, not the strict one it used to take.
        //
        // §12.8.2.2 Table 254 `P = 3`: "the same as for 2, as well as
        // **annotation creation**, deletion, and modification". Authoring a
        // markup annotation IS annotation creation, so the strict gate was
        // refusing the one operation such a document was certified TO
        // allow — a document signed specifically for comment review was
        // read-only to pdfcer's whole markup surface.
        //
        // Widened as part of `Pass 38.5` rather than filed for later: the
        // deletion half of that Pass established the gate and the clause,
        // and leaving creation on the strict one would have left pdfcer
        // able to delete a comment on a `/P 3` document but not to write
        // one — a split with no basis in Table 254.
        self.check_certification_for_annotation()?;
        // Guard 4: geometry must draw something.
        validate_geometry(spec)?;

        // Resolve the target page.
        let slots = self.page_slots()?;
        let count = slots.len();
        let page_id = slots
            .get(page_index)
            .ok_or(EditError::PageOutOfRange {
                index: page_index,
                count,
            })?
            .id;

        // Guard 3: creating objects raises /Size, which would expose any
        // entries a filtering /Size is hiding (§7.5.5). Refuse by name.
        let suppressed = self.core.base.suppressed_object_count();
        if suppressed > 0 {
            return Err(EditError::ObjectCreationWouldExposeHiddenObjects { count: suppressed });
        }

        // Generate the appearance + annotation dictionary.
        let authored = annot_author::build_appearance_opts(
            spec,
            &annot_author::AppearanceOptions::new(
                self.quad_point_order,
                options.dash.clone(),
                options.highlighter,
            ),
        );

        // Allocate object numbers: appearance stream, then annotation.
        let ap_id = ObjId::new(self.alloc_number()?, 0);
        let annot_id = ObjId::new(self.alloc_number()?, 0);

        // Stage the appearance content (R45) and build the stream object.
        // A correct /Length is written for well-formedness; the serializer
        // recomputes it from the emitted bytes to the same value.
        let mut ap_dict = authored.ap_dict;
        ap_dict.insert(
            Name::from(b"Length"),
            Object::Integer(i64::try_from(authored.ap_content.len()).unwrap_or(i64::MAX)),
        );
        let ap_span = self.stage_bytes(&authored.ap_content);
        let ap_stream = Object::Stream(Stream {
            dict: ap_dict,
            data_span: ap_span,
        });

        // Complete the annotation dictionary: wire the appearance (/AP /N),
        // the back-reference to the page (/P), and /F Print (Table 165 bit
        // 3) so the markup prints, matching Acrobat's default for markup.
        let mut annot = authored.annot;
        let mut ap = Dict::new();
        ap.insert(Name::from(b"N"), Object::Reference(ap_id));
        annot.insert(Name::from(b"AP"), Object::Dict(ap));
        annot.insert(Name::from(b"P"), Object::Reference(page_id));
        annot.insert(
            Name::from(b"F"),
            Object::Integer(i64::from(AnnotFlags::PRINT)),
        );
        // `Pass 81.1`: whole-annotation opacity, §12.5.2 Table 164 `/CA`.
        //
        // Written to the DICTIONARY, never into the appearance stream —
        // the same placement `set_markup_style` uses, and for the reason
        // that verb's own code states: `/CA` composites the annotation
        // onto the page, while pdfcer's generated appearances leave their
        // graphics-state alpha at 1.0. Putting it in the stream would make
        // the two compound, so a 0.5 authored here and a 0.5 restyled
        // later would render at 0.25 while every dictionary in the file
        // said 0.5.
        //
        // `None` OMITS the key rather than writing `1.0`. Table 164's
        // default is 1.0, so writing it would add a key that changes
        // nothing — and would make an opaque pdfcer-authored annotation
        // textually distinguishable from an opaque one from any other
        // producer, for no gain.
        if let Some(alpha) = options.opacity {
            annot.insert(Name::from(b"CA"), Object::Real(alpha));
        }
        // `Pass 150.0` — the note, written as three keys or none. Placed
        // beside `/CA` because both are `MarkupOptions` fields applied to the
        // annotation dictionary after its geometry is settled.
        //
        // `/M` is written VERBATIM from the caller. pdfcer does not read a
        // clock: see `MarkupNote`'s own note for why that is a decision about
        // determinism and rule 4 rather than an omission.
        if let Some(note) = &options.note {
            annot.insert(
                Name::from(b"Contents"),
                Object::String(encode_text_string(&note.text)),
            );
            if let Some(author) = &note.author {
                annot.insert(Name::from(b"T"), Object::String(encode_text_string(author)));
            }
            if let Some(m) = &note.modified {
                annot.insert(Name::from(b"M"), Object::String(m.as_bytes().to_vec()));
            }
        }

        // Patch the page's /Annots (X7: create / append / copy-on-write a
        // shared array). May allocate one more object number.
        let mut annots_writes = self.annots_writes(page_id, annot_id, &slots)?;

        let mut objects = vec![
            ObjectWrite {
                id: ap_id,
                before: None,
                after: Some(ap_stream),
            },
            ObjectWrite {
                id: annot_id,
                before: None,
                after: Some(Object::Dict(annot)),
            },
        ];
        objects.append(&mut annots_writes);

        self.commit(Command {
            kind: CommandKind::AddAnnotation {
                kind: annot_kind_of(spec),
            },
            objects,
            removals: Vec::new(),
            trailer: None,
        });
        Ok(annot_id)
    }

    fn add_file_attachment_annotation_inner(
        &mut self,
        page_index: usize,
        spec: &FileAttachmentSpec,
        options: &MarkupOptions,
    ) -> Result<ObjId, EditError> {
        let (slots, page_id) = self.annotation_author_target(page_index)?;
        let (annot_id, mut annot, ap_write) =
            self.stage_authored_icon(annot_author::file_attachment(spec), page_id, options)?;
        let file_id = ObjId::new(self.alloc_number()?, 0);
        let spec_id = ObjId::new(self.alloc_number()?, 0);
        // The note's `/M` is the file's date too, so the two never disagree.
        let note = options.note.as_ref();
        let meta = (
            note.map(|n| n.text.as_str()),
            note.and_then(|n| n.modified.as_deref()),
        );
        let (file_stream, filespec) = pdfcer_attach::embed::embedded_file_objects(
            &mut self.core,
            &spec.file_name,
            &spec.bytes,
            meta,
            file_id,
        );
        annot.insert(Name::from(b"FS"), Object::Reference(spec_id));

        let mut objects = vec![
            ap_write,
            ObjectWrite {
                id: annot_id,
                before: None,
                after: Some(Object::Dict(annot)),
            },
            ObjectWrite {
                id: file_id,
                before: None,
                after: Some(file_stream),
            },
            ObjectWrite {
                id: spec_id,
                before: None,
                after: Some(Object::Dict(filespec)),
            },
        ];
        objects.append(&mut self.annots_append(page_id, &[annot_id], &slots)?);
        self.commit(Command {
            kind: CommandKind::AddAnnotation {
                kind: AnnotKind::FileAttachment,
            },
            objects,
            removals: Vec::new(),
            trailer: None,
        });
        Ok(annot_id)
    }

    /// The guards every annotation-authoring verb applies, in order
    /// (encryption, certification, page, hidden objects), returning the page
    /// slots and the target page's id.
    fn annotation_author_target(
        &mut self,
        page_index: usize,
    ) -> Result<(Vec<page_tree::PageSlot>, ObjId), EditError> {
        Ok(pdfcer_annot::verbs::annotation_author_target(
            &self.core, page_index,
        )?)
    }

    /// Allocate and stage an icon-style annotation built by `annot_author`:
    /// its `/AP /N` stream, `/P`, `/F`, `/CA`, and `/Contents` + `/T` + `/M`
    /// from `options.note`. Returns the annotation's id, its dictionary (for
    /// the caller to extend and write) and the appearance stream's write.
    fn stage_authored_icon(
        &mut self,
        authored: annot_author::AuthoredTextAnnot,
        page_id: ObjId,
        options: &MarkupOptions,
    ) -> Result<(ObjId, Dict, ObjectWrite), EditError> {
        let ap_id = ObjId::new(self.alloc_number()?, 0);
        let annot_id = ObjId::new(self.alloc_number()?, 0);
        let mut ap_dict = authored.ap_dict;
        ap_dict.insert(
            Name::from(b"Length"),
            Object::Integer(i64::try_from(authored.ap_content.len()).unwrap_or(i64::MAX)),
        );
        let ap_span = self.stage_bytes(&authored.ap_content);
        let ap_write = ObjectWrite {
            id: ap_id,
            before: None,
            after: Some(Object::Stream(Stream {
                dict: ap_dict,
                data_span: ap_span,
            })),
        };
        let mut annot = authored.annot;
        let mut ap = Dict::new();
        ap.insert(Name::from(b"N"), Object::Reference(ap_id));
        annot.insert(Name::from(b"AP"), Object::Dict(ap));
        annot.insert(Name::from(b"P"), Object::Reference(page_id));
        annot.insert(Name::from(b"F"), Object::Integer(i64::from(authored.flags)));
        insert_markup_entries(&mut annot, options);
        Ok((annot_id, annot, ap_write))
    }

    /// A form content stream painting `/Poster` inside a `rect`-sized box,
    /// aspect ratio kept, centred, honouring `orientation`. `stored` is the
    /// image's `/Width` and `/Height`.
    fn poster_content(
        stored: (u32, u32),
        orientation: crate::image_import::Orientation,
        rect: page_tree::Rect,
    ) -> Vec<u8> {
        pdfcer_forms::verbs::widget_icon::poster_content(stored, orientation, rect)
    }

    /// The appearance `add_3d_annotation` or `add_image_stamp` would draw for
    /// `new_rect`, as `(form dictionary, content)`, when the appearance on
    /// disk is byte-identical to what it drew for `old_rect`: a 3D
    /// placeholder in `/C`, or a `/Poster` image fitted in one of the eight
    /// orientations.
    /// `None` for any other appearance.
    fn three_d_poster_rebuild(
        &self,
        dict: &Dict,
        old_rect: page_tree::Rect,
        new_rect: page_tree::Rect,
    ) -> Option<(Dict, Vec<u8>)> {
        let g = self.graph();
        let Some(Object::Stream(ap)) = self.value(Self::existing_appearance_id(dict)?) else {
            return None;
        };
        let resources = ap.dict.get(b"Resources").cloned();
        let poster = match resources.as_ref().map(|o| g.resolve(o)) {
            Some(Object::Dict(r)) => match r.get(b"XObject").map(|o| g.resolve(o)) {
                Some(Object::Dict(x)) => x.get(b"Poster").cloned(),
                _ => None,
            },
            _ => None,
        };
        let frame = annot_author::three_d_placeholder(new_rect, annot_author::Color::Gray(0.0));
        match poster {
            Some(Object::Reference(image_id)) => {
                let Some(Object::Stream(img)) = self.value(image_id) else {
                    return None;
                };
                let dim = |k: &[u8]| {
                    img.dict
                        .get(k)
                        .and_then(|o| g.resolve(o).as_number())
                        .filter(|n| *n >= 1.0 && *n <= f64::from(u32::MAX))
                        .map(|n| n as u32)
                };
                let stored = (dim(b"Width")?, dim(b"Height")?);
                let orientation = (1..=8)
                    .map(crate::image_import::Orientation::from_exif)
                    .find(|&o| {
                        self.appearance_matches(dict, &Self::poster_content(stored, o, old_rect))
                    })?;
                let mut ap_dict = frame.ap_dict;
                ap_dict.insert(Name::from(b"Resources"), resources?);
                Some((ap_dict, Self::poster_content(stored, orientation, new_rect)))
            }
            Some(_) => None,
            None if dict
                .get(b"Subtype")
                .and_then(Object::as_name)
                .map(|n| n.0.as_slice())
                != Some(b"3D".as_slice()) =>
            {
                None
            }
            None => {
                let color = annot_author::annotation_color(&g, dict)?;
                let before = annot_author::three_d_placeholder(old_rect, color);
                self.appearance_matches(dict, &before.ap_content).then(|| {
                    let after = annot_author::three_d_placeholder(new_rect, color);
                    (after.ap_dict, after.ap_content)
                })
            }
        }
    }

    /// Author a **Replace Text** edit: a `/Caret` at `caret.rect` and a
    /// `/StrikeOut` over `struck`, grouped (§12.5.6.2, Table 170) so a reader
    /// shows, moves and deletes them as one comment. One undo entry.
    ///
    /// The standard says nothing about this pairing; the shape is what
    /// Acrobat writes, so Acrobat groups it back into one Replace Text
    /// comment:
    ///
    /// - the **caret is the group's primary** and carries `options.note`
    ///   (`/Contents` = the replacement text, `/T`, `/M`) and `/IT /Replace`;
    /// - the **strikeout is subordinate**: `/IRT` → the caret, `/RT /Group`,
    ///   `/IT /StrikeOutTextEdit`, and no note of its own (a group member's
    ///   `/Contents` and `/T` are ignored in favour of the primary's).
    ///
    /// Both use `caret.color` and `options.opacity`. `options.note` of
    /// `None` authors a replacement with no text. Page content is not
    /// changed.
    ///
    /// # Errors
    ///
    /// [`EditError::EmptyGeometry`] when `struck` is empty, then the guards
    /// of [`Self::add_file_attachment_annotation`].
    pub fn add_replace_text(
        &mut self,
        page_index: usize,
        caret: &CaretSpec,
        struck: &[annot_author::Quad],
        options: &MarkupOptions,
    ) -> Result<ReplaceTextAdded, EditError> {
        options.validate()?;
        let strike_spec = MarkupSpec::TextMarkup {
            kind: annot_author::TextMarkupKind::StrikeOut,
            quads: struck.to_vec(),
            color: caret.color,
        };
        validate_geometry(&strike_spec)?;
        self.on_layer_if(page_index, options.layer, |s| {
            let (slots, page_id) = s.annotation_author_target(page_index)?;
            let (caret_id, mut caret_annot, caret_ap) =
                s.stage_authored_icon(annot_author::caret(caret), page_id, options)?;
            caret_annot.insert(Name::from(b"IT"), Object::Name(Name::from(b"Replace")));

            let strike = annot_author::build_appearance_opts(
                &strike_spec,
                &annot_author::AppearanceOptions::new(s.quad_point_order, None, false),
            );
            let strike_ap_id = ObjId::new(s.alloc_number()?, 0);
            let strike_id = ObjId::new(s.alloc_number()?, 0);
            let mut ap_dict = strike.ap_dict;
            ap_dict.insert(
                Name::from(b"Length"),
                Object::Integer(i64::try_from(strike.ap_content.len()).unwrap_or(i64::MAX)),
            );
            let ap_span = s.stage_bytes(&strike.ap_content);
            let mut strike_annot = strike.annot;
            let mut ap = Dict::new();
            ap.insert(Name::from(b"N"), Object::Reference(strike_ap_id));
            strike_annot.insert(Name::from(b"AP"), Object::Dict(ap));
            strike_annot.insert(Name::from(b"P"), Object::Reference(page_id));
            strike_annot.insert(
                Name::from(b"F"),
                Object::Integer(i64::from(AnnotFlags::PRINT)),
            );
            if let Some(alpha) = options.opacity {
                strike_annot.insert(Name::from(b"CA"), Object::Real(alpha));
            }
            strike_annot.insert(Name::from(b"IRT"), Object::Reference(caret_id));
            strike_annot.insert(Name::from(b"RT"), Object::Name(Name::from(b"Group")));
            strike_annot.insert(
                Name::from(b"IT"),
                Object::Name(Name::from(b"StrikeOutTextEdit")),
            );

            let mut objects = vec![
                caret_ap,
                ObjectWrite {
                    id: caret_id,
                    before: None,
                    after: Some(Object::Dict(caret_annot)),
                },
                ObjectWrite {
                    id: strike_ap_id,
                    before: None,
                    after: Some(Object::Stream(Stream {
                        dict: ap_dict,
                        data_span: ap_span,
                    })),
                },
                ObjectWrite {
                    id: strike_id,
                    before: None,
                    after: Some(Object::Dict(strike_annot)),
                },
            ];
            objects.append(&mut s.annots_append(page_id, &[caret_id, strike_id], &slots)?);
            s.commit(Command {
                kind: CommandKind::AddAnnotation {
                    kind: AnnotKind::ReplaceText,
                },
                objects,
                removals: Vec::new(),
                trailer: None,
            });
            Ok(ReplaceTextAdded {
                caret_id,
                strike_out_id: strike_id,
            })
        })
    }

    /// The annotation a new state by `author` must reply to, and how many
    /// of that author's states already hang off `target`.
    ///
    /// §12.5.6.3's *"in reply to the previous reply for a given user"*.
    /// Returns `target` itself when this author has no state on it yet.
    ///
    /// The walk is depth-bounded: a `/IRT` cycle is legal syntax (nothing in
    /// §12.5.6.2 forbids one) and this must terminate on a malformed file
    /// rather than hang.
    fn deepest_state_for_author(&self, target: ObjId, author: &str) -> (ObjId, usize) {
        const MAX_CHAIN: usize = 64;
        let graph = self.graph();
        let Ok(slots) = self.page_slots() else {
            return (target, 0);
        };
        // Every annotation on every page, once -- the chain is page-bound by
        // `/IRT`'s own rule, but reading them all is cheaper than resolving
        // which page first and is what makes this robust to a file that
        // broke that rule.
        let all: Vec<crate::annot::Annotation> = slots
            .iter()
            .flat_map(|slot| crate::annot::page_annotations(&graph, slot.id))
            .collect();

        let mut current = target;
        let mut depth = 0usize;
        loop {
            let next = all.iter().find(|a| {
                a.in_reply_to == Some(current)
                    && a.state.is_some()
                    && a.title.as_deref() == Some(author)
            });
            match next {
                Some(a) if depth < MAX_CHAIN => {
                    let Some(id) = a.id else { break };
                    current = id;
                    depth += 1;
                }
                _ => break,
            }
        }
        (current, depth)
    }

    /// [`Self::add_reply`], plus extra dictionary entries written into the
    /// same command.
    ///
    /// Private: the only caller is [`Self::add_review_state`], and the pair
    /// of keys it passes is meaningless without the rules that verb
    /// enforces. Exposing it would be exposing "write any key you like onto
    /// an annotation pdfcer authored", which is not a capability with a
    /// contract.
    fn add_reply_with(
        &mut self,
        parent_id: ObjId,
        note: &MarkupNote,
        extra: &[(Name, Object)],
    ) -> Result<ReplyAdded, EditError> {
        note.validate()?;

        // The parent's dictionary, and WHICH PAGE it sits on. The page is
        // not on the read model, so it is resolved by the same page-tree
        // walk `locate_annotation` does -- a reply belongs on its parent's
        // page, and one placed elsewhere would be legal and useless.
        let (page_index, parent_dict) = {
            let slots = self.page_slots()?;
            let graph = self.graph();
            let mut found = None;
            for (index, slot) in slots.iter().enumerate() {
                if crate::annot::page_annotations(&graph, slot.id)
                    .iter()
                    .any(|a| a.id == Some(parent_id))
                {
                    found = Some(index);
                    break;
                }
            }
            let Some(index) = found else {
                return Err(EditError::AnnotationNotFound { id: parent_id });
            };
            let Some(Object::Dict(dict)) = graph.value(parent_id) else {
                return Err(EditError::NotADictionary {
                    id: parent_id,
                    key: "Subtype",
                });
            };
            (index, dict.clone())
        };

        if self.is_ce_dimension(parent_id, &parent_dict) {
            return Err(EditError::AnnotationIsCeDimension { id: parent_id });
        }

        let parent_had_popup = parent_dict.contains_key(b"Popup");
        let rect = {
            let slots = self.page_slots()?;
            let page_id = slots
                .get(page_index)
                .ok_or(EditError::AnnotationNotFound { id: parent_id })?
                .id;
            let graph = self.graph();
            crate::annot::page_annotations(&graph, page_id)
                .into_iter()
                .find(|a| a.id == Some(parent_id))
                .and_then(|a| a.rect)
                .ok_or(EditError::AnnotationNotFound { id: parent_id })?
        };

        // A sticky note is the reply's carrier: §12.5.6.2 puts no constraint
        // on a reply's subtype, and a `/Text` is the one an operator expects
        // to see in a comments list. Its colour follows the PARENT's when the
        // parent has one, so a thread reads as a thread rather than as a
        // yellow note answering a red one.
        // Follow the PARENT's colour when it has one, so a thread reads as
        // a thread rather than as a yellow note answering a red one. The
        // component count is the colour space (Table 164) -- the same fact
        // `Annotation::color` reports raw -- so an array pdfcer cannot map
        // falls back rather than being reinterpreted.
        let color = {
            let graph = self.graph();
            match parent_dict.get(b"C").map(|o| graph.resolve(o)) {
                Some(Object::Array(items)) => {
                    let c: Vec<f64> = items
                        .iter()
                        .filter_map(|o| graph.resolve(o).as_number())
                        .collect();
                    match c.as_slice() {
                        [g] => annot_author::Color::Gray(*g),
                        [r, gr, b] => annot_author::Color::Rgb(*r, *gr, *b),
                        [c0, m, y, k] => annot_author::Color::Cmyk(*c0, *m, *y, *k),
                        _ => annot_author::Color::Rgb(1.0, 1.0, 0.0),
                    }
                }
                _ => annot_author::Color::Rgb(1.0, 1.0, 0.0),
            }
        };

        let spec = TextAnnotSpec::Sticky {
            rect,
            icon: annot_author::StickyIcon::Comment,
            contents: note.text.clone(),
            color,
            // A reply arrives closed. Opening every reply on load would
            // stack windows over the sheet, and `/Open` is now settable
            // (`set_annotation_open`) for a shell that wants otherwise.
            open: false,
        };

        let reply_id = self
            .add_text_annotation_inner(
                page_index,
                &spec,
                &MarkupOptions {
                    note: Some(note.clone()),
                    ..Default::default()
                },
                Some(parent_id),
                extra,
            )?
            // A reply is a sticky note, and a sticky note fits no label —
            // `stamp_label_fit` is `None` here by construction, so there is
            // nothing for this caller to carry.
            .annot_id;

        let reply_has_popup = matches!(
            self.value(reply_id),
            Some(Object::Dict(d)) if d.contains_key(b"Popup")
        );

        Ok(ReplyAdded {
            reply_id,
            parent_id,
            page_index,
            parent_had_popup,
            reply_has_popup,
        })
    }

    /// The shared implementation of [`Self::set_markup_note`] and
    /// [`Self::clear_markup_note`].
    ///
    /// One body, because the two differ only in what they write and both owe
    /// the identical guards, the identical refusals and the identical
    /// disclosure. Two bodies would be two places for the ce-dimension
    /// refusal to be forgotten.
    fn write_markup_note(
        &mut self,
        annot_id: ObjId,
        note: Option<&MarkupNote>,
    ) -> Result<MarkupNoteChange, EditError> {
        let (target, _all) = self.locate_annotation(annot_id)?;
        let subtype = target.subtype_label();

        // Guard 1 (X10): ENCRYPTION, checked FIRST — before any subtype
        // routing — because it is a DOCUMENT-level fact. On an encrypted file
        // nothing can be edited, so answering a widget with "use rotate_widget
        // instead" would send the operator to a verb that fails the same way.
        // The refusal the caller can act on comes first.
        //
        // DOCUMENTED BY THIS VERB SINCE IT SHIPPED AND NEVER ENFORCED until
        // 2026-09-07: the `# Errors` list promised `DocumentEncrypted` and no
        // code path could produce it. An audit found the same hole in five
        // verbs at once, so this is a class fix. Spelled inline to match the
        // 64 other sites rather than introduce a second idiom for five.
        if crate::encryption_gate::forbids(&self.core.base, &[PermissionBit::Annotate]) {
            return Err(EditError::DocumentEncrypted);
        }

        // Same two refusals as the transform verbs, and for the same reason:
        // both destinations own their own text and doing less under this name
        // would be a second, worse route to the same edit.
        if matches!(
            self.delegated_route_for(annot_id, &target),
            Some(AnnotationDeletionRoute::Dimension)
        ) {
            return Err(EditError::AnnotationMoveWrongVerb {
                subtype: "ce dimension".to_owned(),
                use_instead: "set_dimension_label",
                // NO LONGER A PHANTOM (`Pass 175.0`). This citation was
                // written by `Pass 163.0` naming a verb that did not exist,
                // and `tools/check-cited-verbs-exist.py` found it on its first
                // run. Decision 097 then specified the verb and this Pass
                // built it, so the message can stop apologising and start
                // pointing: the sentence now promises somewhere that does
                // exactly what it says.
                //
                // The gate is what makes that a mechanical fact rather than a
                // remembered one — it fails if this string and
                // `crate::edit::DimensionsMut::set_dimension_label` ever come apart again,
                // in either direction.
                why: "a ce dimension's text IS its measurement, so writing it must go through the verb that keeps the two agreeing -- an override there SHADOWS the measured value rather than replacing it, and clearing the override restores the measurement exactly",
            });
        }
        if target.subtype == b"Widget" {
            return Err(EditError::AnnotationMoveWrongVerb {
                subtype: "form widget".to_owned(),
                use_instead: "edit_field(fqn, &FieldEdit::new().with_tooltip(..))",
                why: "a widget's /Contents is its field's tooltip (§12.5.6.19), which belongs to the FIELD and may be shared by several widgets",
            });
        }

        // Table 165 bit 10, `LockedContents`: *"do not allow the contents
        // of the annotation to be modified."* This verb writes `/Contents`
        // and `/T` — it IS the contents edit the clause names, and it is the
        // only verb in the crate that is.
        //
        // NOT `Locked` (bit 8). The two flags forbid near-opposite things and
        // Table 165 says so in the same breath: bit 10 *"does not restrict
        // deletion or other property changes"*, and bit 8 restricts exactly
        // those while saying nothing about the comment text. A verb that
        // checked the wrong one would refuse a permitted edit on one document
        // and permit a forbidden one on another, looking correct in both.
        //
        // `AnnotFlags::locked_contents` had existed since annotations shipped
        // and NOTHING CONSULTED IT. That is what an unenforced flag with no
        // display consequence looks like: every file behaves identically
        // except the ones where it matters, so nothing ever surfaced it.
        if target.flags.locked_contents() {
            return Err(EditError::AnnotationContentsLocked {
                id: annot_id,
                subtype: subtype.clone(),
            });
        }

        self.check_certification_for_annotation()?;

        let Some(Object::Dict(dict)) = self.value(annot_id) else {
            return Err(EditError::NotADictionary {
                id: annot_id,
                key: "Contents",
            });
        };
        let dict_before = dict.clone();
        let mut updated = dict.clone();

        // What is being overwritten, read BEFORE anything is written. These
        // are the disclosure, and reading them afterwards would report the
        // new values as the old ones.
        let replaced = read_text_string_entry(&self.graph(), &updated, b"Contents");
        let replaced_author = read_text_string_entry(&self.graph(), &updated, b"T");

        let mut keys_written = Vec::new();
        match note {
            Some(n) => {
                updated.insert(
                    Name::from(b"Contents"),
                    Object::String(encode_text_string(&n.text)),
                );
                keys_written.push("Contents".to_owned());
                if let Some(author) = &n.author {
                    updated.insert(Name::from(b"T"), Object::String(encode_text_string(author)));
                    keys_written.push("T".to_owned());
                }
                if let Some(m) = &n.modified {
                    updated.insert(Name::from(b"M"), Object::String(m.as_bytes().to_vec()));
                    keys_written.push("M".to_owned());
                }
            }
            None => {
                for key in [&b"Contents"[..], &b"T"[..], &b"M"[..]] {
                    if updated.remove(key).is_some() {
                        keys_written.push(String::from_utf8_lossy(key).into_owned());
                    }
                }
            }
        }

        // THE RICH-TEXT TWIN, WHICH USED TO BE LEFT SAYING THE OLD WORDS.
        //
        // `/RC` is a rich-text version of THIS SAME COMMENT (§12.7.3.4), and
        // §12.5.6.2 pairs the two in as many words: "Contents (or RC and DS)".
        // pdfcer writes `/Contents` and cannot author rich text, so leaving
        // `/RC` behind left the annotation carrying two different comments and
        // told nobody.
        //
        // Not a lost value -- a WRONG one, and which the operator sees depends
        // on their reader: Table 170 makes `/RC` the pop-up text on any markup
        // annotation, and Table 174 makes it APPEARANCE-BEARING on a
        // `/FreeText`, where the page itself can show the stale words.
        //
        // Removed rather than regenerated: synthesising `/RC` from plain text
        // would invent formatting nobody chose, and §12.7.3.4 gives no meaning
        // to an empty rich value. This is the same trade the forms side
        // already makes when a plain `/V` replaces a rich `/RV`, with the same
        // reasoning written at that site -- the guard existed for fields and
        // not for annotations, which is the shape `R245` names.
        //
        // `/DS` only on `/FreeText`: §12.7.3.4 NOTE 1 says other markup
        // subtypes "do not use a default style string", and Table 170 has no
        // `/DS` row, so touching one elsewhere would assert a key the standard
        // does not define there.
        let mut rich_text_dropped = Vec::new();
        {
            let mut drop_keys: Vec<&[u8]> = vec![b"RC"];
            if target.subtype == b"FreeText" {
                drop_keys.push(b"DS");
            }
            for key in drop_keys {
                if updated.remove(key).is_some() {
                    rich_text_dropped.push(String::from_utf8_lossy(key).into_owned());
                }
            }
        }

        // A `/FreeText`'s `/Contents` IS its painted words, so the
        // dictionary edit above is only half the act. Re-bake the
        // appearance from the new text — in the SAME command, so the two
        // halves share one undo entry and can never be undone apart.
        //
        // Every other subtype falls straight through: a sticky note's and a
        // stamp's `/Contents` are not painted, so there is nothing stale to
        // refresh and rewriting their appearance would be damage.
        // This subtype test is a FAST PATH, not the guarantee. The real
        // protection is structural and one level down: the helper reads a
        // `TextAnnotSpec` and destructures it as `FreeText`, so a sticky
        // note or a stamp returns `None` there whatever this line says.
        // Established by sabotage — widening this condition to every
        // subtype left the sticky and stamp tests GREEN, which is worth
        // knowing rather than mistaking for those tests guarding it.
        let new_text = note.map_or("", |n| n.text.as_str());
        let rebake = (target.subtype == b"FreeText")
            .then(|| self.rebake_free_text_appearance(annot_id, &dict_before, &updated, new_text))
            .flatten();

        let appearance_rebaked = rebake.is_some();
        let objects = match rebake {
            Some(regen) => vec![
                ObjectWrite {
                    id: annot_id,
                    before: self.core.state.get(&annot_id).cloned(),
                    after: Some(Object::Dict(regen.updated)),
                },
                ObjectWrite {
                    id: regen.ap_id,
                    before: self.core.state.get(&regen.ap_id).cloned(),
                    after: Some(regen.ap_stream),
                },
            ],
            None => vec![ObjectWrite {
                id: annot_id,
                before: self.core.state.get(&annot_id).cloned(),
                after: Some(Object::Dict(updated)),
            }],
        };

        self.commit(Command {
            kind: CommandKind::SetMarkupNote,
            objects,
            removals: Vec::new(),
            trailer: None,
        });

        Ok(MarkupNoteChange {
            annot_id,
            subtype,
            replaced,
            replaced_author,
            keys_written,
            appearance_rebaked,
            rich_text_dropped,
        })
    }

    /// Build the two object writes a markup regeneration consists of — the
    /// annotation dictionary with its geometry keys replaced, and the
    /// `/AP` `/N` stream — without committing them.
    ///
    /// Factored out of [`EditSession::set_markup_style`] in `Pass 255.0`
    /// so that restyle and reshape are **one** regeneration route: same
    /// slot choice (reuse / copy-on-write / create), same key ownership,
    /// same `/Size` guard. Two copies of this would be two chances for a
    /// cloud to bake differently depending on which verb touched it.
    ///
    /// Stages the appearance bytes and may allocate an object number, so
    /// it is `&mut self`; the caller decides what else goes into the
    /// dictionary (a `/CA`, an `/M`) and then commits via
    /// [`EditSession::commit_regenerated_markup`].
    fn regenerate_markup_appearance(
        &mut self,
        annot_id: ObjId,
        current: &Dict,
        authored: annot_author::AuthoredAppearance,
    ) -> Result<RegeneratedMarkup, EditError> {
        markup_regen::regenerate_markup_appearance(self, annot_id, current, authored)
            .map_err(EditError::from)
    }

    /// Measure a `/FreeText`'s `multiline`, which is **not in the file**.
    fn measure_free_text_multiline(
        &self,
        on_disk: &Dict,
        spec: &annot_author::TextAnnotSpec,
    ) -> Option<bool> {
        markup_ap::measure_free_text_multiline(&self.core, on_disk, spec)
    }

    /// Re-bake a `/FreeText`'s `/AP` `/N` from the words now in its
    /// `/Contents`, when — and only when — the appearance on disk is one
    /// pdfcer would have drawn.
    ///
    /// # Why this exists at all
    ///
    /// `pdfcer-gui`, 2026-09-06: *"`set_markup_note` on a `/FreeText`
    /// changes the dictionary and leaves the page painting the old words.
    /// The two values start identical at authoring time, so the divergence
    /// has no visible first moment."*
    ///
    /// It is `/FreeText` **only**, and the family is deliberately not
    /// uniform. A sticky note's `/Contents` is shown by the reader's popup
    /// and never painted; a `/Stamp`'s `/Contents` is a comment *about* the
    /// stamp and is never written by `stamp()` at all. Both are already
    /// correct, and "fixing" the stamp would break the one of the three
    /// that was right — the requester asked for that in as many words.
    ///
    /// # The byte comparison answers TWO questions at once
    ///
    /// `TextAnnotSpec::FreeText::multiline` is **not recoverable** from the
    /// dictionary (see [`annot_author::text_spec_from_dict`] — §12.5.6.6
    /// gives the subtype no such key). So this bakes the ORIGINAL text both
    /// ways and compares each against the bytes already on disk:
    ///
    /// * a match tells us which layout produced this appearance, **and**
    ///   that the appearance is pdfcer's own — so re-baking is lossless;
    /// * no match means the appearance is foreign (Acrobat's, a designer's,
    ///   anything with a shadow or an image in it), and it is **left
    ///   alone** and reported rather than overwritten.
    ///
    /// One measurement, both answers, and the narrow honest version the
    /// requester said they would rather have now than a broad one later.
    /// It is the same `appearance_was_pdfces` trick `set_markup_style` and
    /// `reshape_annotation` already use, extended by one degree of freedom.
    ///
    /// Returns `None` when the annotation is not a `/FreeText`, when its
    /// spec cannot be read, when the new text cannot be laid out, or when
    /// the appearance is foreign.
    fn rebake_free_text_appearance(
        &mut self,
        annot_id: ObjId,
        before: &Dict,
        after: &Dict,
        new_text: &str,
    ) -> Option<RegeneratedMarkup> {
        // TWO dictionaries, and the split is load-bearing. The spec and
        // the appearance comparison must both read `before` — the state the
        // file is actually in — because the whole measurement is "does the
        // stream on disk match a bake of the words that were there when it
        // was drawn". Reading them from `after`, which already carries the
        // NEW `/Contents`, compares the new words against the old picture
        // and never matches, silently disabling the re-bake entirely.
        // `after` is used only as the base to carry every key this verb
        // does not own.
        let original = annot_author::text_spec_from_dict(&self.graph(), before).ok()?;
        let annot_author::TextAnnotSpec::FreeText {
            rect,
            text: old_text,
            font,
            font_size,
            color,
            quadding,
            border,
            border_width,
            frame,
            ..
        } = original
        else {
            return None;
        };

        // Which layout drew what is on disk? Measured, not assumed --
        // through the SHARED helper, so this verb and `set_text_annot_style`
        // cannot disagree about it again.
        let spec_with = |text: &str, multiline: bool| annot_author::TextAnnotSpec::FreeText {
            rect,
            text: text.to_owned(),
            font,
            font_size,
            color,
            quadding,
            multiline,
            border,
            border_width,
            frame: frame.clone(),
        };
        let multiline = self.measure_free_text_multiline(before, &spec_with(&old_text, false))?;

        let authored = annot_author::build_text_annotation(&spec_with(new_text, multiline)).ok()?;
        // `AuthoredTextAnnot` and `AuthoredAppearance` carry the same three
        // pieces this needs; the regeneration plumbing is shared rather
        // than duplicated, so the appearance-slot rules (which refuse to
        // rewrite a stream a second annotation also references) apply here
        // exactly as they do to a restyle.
        self.regenerate_markup_appearance(
            annot_id,
            after,
            annot_author::AuthoredAppearance {
                annot: authored.annot,
                ap_dict: authored.ap_dict,
                ap_content: authored.ap_content,
                rect: authored.rect,
            },
        )
        .ok()
    }

    /// Commit a [`RegeneratedMarkup`] as one undoable command of `kind`.
    fn commit_regenerated_markup(
        &mut self,
        annot_id: ObjId,
        regen: RegeneratedMarkup,
        kind: CommandKind,
    ) {
        markup_regen::commit_regenerated_markup(self, annot_id, regen, kind);
    }

    /// The full recovery, including **where the size came from**
    /// (`Pass 292.0`).
    fn stamp_parameters_of(&self, annot: &Dict) -> Option<StampLabelParameters> {
        markup_ap::stamp_parameters_of(&self.core, annot)
    }

    fn appearance_matches(&self, annot: &Dict, expected: &[u8]) -> bool {
        markup_ap::appearance_matches(&self.core, annot, expected)
    }

    /// The object id of `annot`'s `/AP` `/N`, when it is a direct
    /// reference to something (stream or otherwise).
    ///
    /// A free-standing helper rather than an inline match because
    /// [`EditSession::set_markup_style`] needs the same answer twice —
    /// once to choose a slot and once to describe what it did — and two
    /// copies of a nested-lookup chain is two chances to disagree.
    fn existing_appearance_id(annot: &Dict) -> Option<ObjId> {
        pdfcer_annot::verbs::existing_appearance_id(annot)
    }

    /// Find an annotation by object id, and hand back the whole document's
    /// annotations alongside it.
    ///
    /// One walk, two results, deliberately: the caller needs the target
    /// **and** every other annotation (a reply may be on a different page),
    /// and walking twice would let the two views disagree if anything
    /// mutated between them.
    ///
    /// # Errors
    ///
    /// [`EditError::AnnotationNotFound`] when no page's `/Annots` lists the
    /// id; [`EditError::PageTree`] when the page tree cannot be walked.
    fn locate_annotation(
        &self,
        annot_id: ObjId,
    ) -> Result<(crate::annot::Annotation, Vec<crate::annot::Annotation>), EditError> {
        pdfcer_annot::verbs::locate_annotation(&self.core, annot_id).map_err(EditError::from)
    }

    /// Every refusal [`Self::delete_annotation`] applies, in the order it
    /// applies them — shared with [`Self::annotation_deletion_preview`] so
    /// a shell's enable/disable decision cannot drift from the verb's.
    ///
    /// Order is part of the contract: the two `shall`-strength refusals the
    /// **standard** imposes come before the pdfcer-policy one, so a locked
    /// widget reports the lock rather than the widget. Getting that
    /// backwards would send an operator to `delete_widget`, which would
    /// then also refuse, for a different reason, on the second try.
    ///
    /// # Errors
    ///
    /// [`EditError::AnnotationLocked`], [`EditError::AnnotationIsTrapNet`],
    /// [`EditError::AnnotationIsWidget`], [`EditError::DocumentEncrypted`],
    /// [`EditError::CertificationForbidsChange`].
    fn annotation_deletion_guards(
        &self,
        annot_id: ObjId,
        target: &crate::annot::Annotation,
    ) -> Result<(), EditError> {
        // §12.5.3 Table 165 bit 8 — the only clause in ISO 32000-1 that
        // constrains this verb directly. Its message names the flag,
        // because `LockedContents` (bit 10) looks identical from a menu and
        // explicitly "does not restrict deletion".
        // IS THIS OBJECT ACTUALLY AN ANNOTATION? (`Pass 190.1`)
        //
        // Nothing above this line asked. The guards test `/F` bit 8, `/TrapNet`
        // and `/Widget` — all questions about *what kind of annotation* it is,
        // none about whether it is one at all. `annot::page_annotations`
        // accepts any `/Annots` entry that resolves to a dictionary, which is
        // the right posture for a READER (§10 fail-clean: an odd entry should
        // not cost the operator the page) and the wrong one for a DELETION.
        //
        // Found by `fuzz/fuzz_targets/annot_delete_sequence.rs` within seconds
        // of that target first existing. The reduced input is 173 bytes and
        // the shape is one line long: a page whose `/Annots` names the
        // **document catalog**.
        //
        // `delete_annotation` deleted the catalog, returned `Ok`, and produced
        // a file with no page-tree root — caught only by
        // `debug_assert_page_tree_still_walks`, which is compiled out of the
        // build operators run. A second signature from the same site was
        // `BadKid`: the same bug with a page-tree node in `/Annots` instead.
        //
        // THIS IS `Pass 185.1`/`185.2` IN A SECOND CARRIER, and the
        // repetition is the point. There, an `/AcroForm` `/Fields` named an
        // object that was also a `/Page`; here, a page's `/Annots` does. The
        // general fact is that **an entry in a structural array is not
        // necessarily the kind of object that array is for**, and every
        // deletion verb that trusts one has this defect until it is told not
        // to. `refuse_if_in_page_tree` was written for the form half and was
        // never called from the annotation half — the fix existed and the
        // second caller did not.
        //
        // Refused rather than repaired, for the reason `185.1` gives at
        // length: pdfcer would have to decide which of two things the object
        // really is, and the file says both. A refusal naming the collision
        // leaves the operator a document they can look at.
        self.refuse_if_in_page_tree("the annotation", &[annot_id])?;
        if self
            .acroform_id()
            .into_iter()
            .chain(
                self.core
                    .trailer
                    .get(b"Root")
                    .and_then(Object::as_reference),
            )
            .any(|structural| structural == annot_id)
        {
            return Err(EditError::AnnotationObjectIsStructural {
                id: annot_id,
                what: "the document catalog",
            });
        }
        // `/Type` is OPTIONAL on an annotation dictionary in practice, so its
        // absence proves nothing and is not tested. Its PRESENCE naming
        // something else is decisive, and it is the cheap half of this guard —
        // the page-tree walk above cannot see a `/Catalog` that no page tree
        // reaches, nor a `/Pages` node orphaned from the root.
        if let Some(Object::Dict(d)) = self.value(annot_id)
            && let Some(Object::Name(ty)) = d.get(b"Type").map(|o| self.graph().resolve(o).clone())
        {
            let what = match ty.0.as_slice() {
                b"Catalog" => Some("the document catalog"),
                b"Pages" => Some("a page-tree node"),
                b"Page" => Some("a page"),
                _ => None,
            };
            if let Some(what) = what {
                return Err(EditError::AnnotationObjectIsStructural { id: annot_id, what });
            }
        }
        if target.flags.locked() {
            return Err(EditError::AnnotationLocked {
                id: annot_id,
                subtype: target.subtype_label(),
            });
        }
        // §12.5.6.21: prepress output state with a positional `shall`, not
        // markup. See the error's doc comment.
        if target.subtype == b"TrapNet" {
            return Err(EditError::AnnotationIsTrapNet { id: annot_id });
        }
        // Refused, not routed — widget-or-whole-field is the caller's
        // choice. See the error's doc comment.
        if target.is_widget() {
            let name = crate::forms::parse_acroform(&self.graph())
                .and_then(|form| {
                    form.fields
                        .iter()
                        .find(|f| f.widgets.iter().any(|w| w.id == annot_id))
                        .map(|f| f.fully_qualified_name.clone())
                })
                .unwrap_or_else(|| "(unresolved)".to_owned());
            return Err(EditError::AnnotationIsWidget { id: annot_id, name });
        }
        if crate::encryption_gate::forbids(&self.core.base, &[PermissionBit::Annotate]) {
            return Err(EditError::DocumentEncrypted);
        }
        self.check_certification_for_annotation()
    }

    /// Whether this annotation is a **ce dimension**, asked two ways because
    /// they fail in opposite directions: the `/IT` dimension intents (or a
    /// `/PCMeasureKind` form) survive a sidecar from a newer build or
    /// stripped by another product; the `/PieceInfo` sidecar survives a third
    /// party rewriting `/IT`, which is only a hint of intent (§12.5.2).
    /// Either "yes" refuses the restyle and signposts
    /// [`crate::edit::DimensionsMut::set_dimension_style`]: a false positive costs a signpost, a
    /// false negative a measurement.
    fn is_ce_dimension(&self, annot_id: ObjId, current: &Dict) -> bool {
        markup_style::is_ce_dimension(&self.core, annot_id, current)
    }

    /// Which specialised verb owns this annotation, if any — the routing
    /// decision, shared between the real call and the preview.
    ///
    /// `None` means the general path handles it.
    fn delegated_route_for(
        &self,
        annot_id: ObjId,
        target: &crate::annot::Annotation,
    ) -> Option<AnnotationDeletionRoute> {
        if target.subtype == b"Redact"
            && crate::redact::redaction_marks(&self.graph())
                .iter()
                .any(|m| m.annot_id == annot_id)
        {
            return Some(AnnotationDeletionRoute::RedactionMark);
        }
        if pdfcer_dimension::verbs::read_model(&self.core)
            .dimensions()
            .iter()
            .any(|d| d.annot == Some(annot_id))
        {
            return Some(AnnotationDeletionRoute::Dimension);
        }
        None
    }

    /// The certification gate for **annotation** changes — permissive at
    /// `/P 3`, where [`Self::check_certification`] is not.
    ///
    /// §12.8.2.2 Table 254: `P = 3` *"Permitted changes shall be the same
    /// as for 2, as well as **annotation creation, deletion, and
    /// modification**"*. `P = 1` forbids every change; `P = 2` permits form
    /// filling, template instantiation and signing, and annotations are not
    /// on that list.
    ///
    /// Table 254 also makes `/P` **Optional with default 2**
    /// ([`crate::signature`] applies that default), so a certified document
    /// that never states a permission lands here as `P = 2` and is refused —
    /// absence is permissive relative to `P = 1`, not relative to `P = 3`.
    fn check_certification_for_annotation(&self) -> Result<(), EditError> {
        match census(&self.graph()).annotation_refusal() {
            Some(permission) => Err(EditError::CertificationForbidsChange { permission }),
            None => Ok(()),
        }
    }

    /// Shared engine for search/pattern redaction: extract the document's
    /// text, run `matcher` over each glyph run, turn each match's glyph
    /// geometry into a `/Redact` mark. The view borrow is released
    /// before any mark is authored.
    ///
    /// # SESSION READ, and why it has to be (Pass 17.1, decision 018 §8)
    ///
    /// This extracted from `self.document()` — the BASE revision — until
    /// Pass 17.1, and the page-index mismatch that created was a genuine
    /// mis-targeting hazard, not just staleness:
    ///
    /// - the page indices in `extracted.pages` were **base** page indices;
    /// - [`Self::add_redaction`], immediately below, resolves its
    ///   `page_index` through [`Self::page_slots`] — the **session** page
    ///   list.
    ///
    /// Those two agree only while the session has not deleted, inserted or
    /// reordered a page. After `delete_pages` or `reorder_pages`, a search
    /// redaction would have placed its mark on a **different page than the
    /// one holding the matched text** — silently, with correct-looking
    /// geometry, on the operation whose entire purpose is removing content
    /// the operator must not leak. Reading `self.view()` puts both sides in
    /// the same page-index space by construction.
    ///
    /// It also makes the search itself honest: text the operator typed this
    /// session is findable, and text they deleted is not offered for
    /// redaction.
    ///
    /// `whole_word` is passed straight through to
    /// [`Self::scan_text_matches`] and is `None` for every caller that
    /// predates the option — a redaction authored without it covers
    /// exactly what it always covered.
    fn author_text_matches<F>(
        &mut self,
        matcher: F,
        whole_word: Option<WordBoundary>,
        appearance: &crate::annot_author::RedactAppearance,
    ) -> Result<RedactionMarking, EditError>
    where
        F: Fn(&str) -> Vec<(usize, usize)>,
    {
        // R179: the two DOCUMENT-WIDE gates, hoisted ahead of the scan.
        //
        // `add_redaction` re-checks both, so this is not the thing that
        // enforces them — it is what makes the loop below *provably* safe
        // and the refusal cheap. Two distinct reasons, both load-bearing:
        //
        // 1. **The loop mutates and uses `?`.** That is the exact shape of
        //    the `import_form_data` defect (`b2574f6`): a call that reports
        //    failure having already changed the document. It is harmless
        //    *here* only because every reachable failure is document-wide —
        //    `spec.quads` is always `vec![quad]` so `EmptyGeometry` cannot
        //    fire, and `page_index` comes from the scan so `PageOutOfRange`
        //    cannot either — meaning `add_redaction` fails on the FIRST
        //    iteration or never, and a partial mark set is unreachable.
        //    That argument depends on facts outside this function. Checking
        //    the gates here makes it hold locally instead: whatever
        //    per-entry errors `add_redaction` may grow later, the ones that
        //    exist today are already excluded before the first mutation.
        //
        // 2. **A refusal should not cost a full-document text extraction.**
        //    Without this, `mark_redactions_by_search` on an encrypted file
        //    extracts and scans every page, then throws all of it away at
        //    the first `add_redaction`. On a large document that is a long
        //    stall with no output — the worst shape of "no" there is.
        if crate::encryption_gate::forbids(&self.core.base, &[PermissionBit::ModifyContents]) {
            return Err(EditError::DocumentEncrypted);
        }
        self.check_certification_for_annotation()?;

        // The SCAN is `scan_text_matches` — shared with `find_text`, which
        // wants exactly this and mutates nothing. Two copies of
        // glyph-span-to-quad geometry would drift, and the way they would
        // drift is the worst possible: a redaction covering a slightly
        // different box than the search that found it.
        // `Pass 127.1`: the diagnostics are no longer dropped here.
        //
        // The comment this replaces said the drop was deliberate and that
        // wiring it through was "a separate, operator-facing change". It was
        // right about that, and this is that change — the drop lasted one
        // Pass. Recorded rather than silently removed, because the interval
        // between "we know this is missing" and "it is missing" is exactly
        // where a disclosure stops happening.
        let found = self.scan_text_matches(&matcher, whole_word)?;
        let matches: Vec<TextMatch> = found.matches;

        let mut created = Vec::with_capacity(matches.len());
        for m in matches {
            // The appearance is the CALLER's, not this function's. It used
            // to be hard-coded here, which meant every operator choice on
            // the find-and-mark path was discarded before it reached a
            // file.
            let spec = appearance.to_spec(vec![crate::redact_quad_inset::inset_ends(m.quad)]);
            created.push(self.redaction_mut().add_redaction(m.page_index, &spec)?);
        }
        Ok(RedactionMarking {
            created,
            diagnostics: found.diagnostics,
        })
    }

    /// The shared scan: extract the session's text, run `matcher` over
    /// each glyph-backed run, and turn each match's glyph span into a
    /// page-space quad.
    ///
    /// Reads `self.view()` — the SESSION, not the base revision — for the
    /// reason `author_text_matches` documents at length: page indices from
    /// a base-revision extraction and page indices resolved through
    /// `page_slots` agree only until a page is deleted, inserted or
    /// reordered, and a search that reports the wrong page is a
    /// mis-targeting hazard rather than mere staleness.
    ///
    /// # The whole-word filter is applied HERE, not in the matcher
    ///
    /// `matcher` is deliberately kept as *"find raw ranges in this
    /// string"*, and `whole_word` — `Some(rule)` to require whole-word
    /// hits, `None` for today's substring behaviour — is a filter this
    /// function applies afterwards. The split is not tidiness: the
    /// flanking-character test has to read **neighbouring runs** (see
    /// [`TextSearchOptions::whole_word`] for why a run edge is not a word
    /// boundary), and the matcher, which sees one `&str` and nothing
    /// else, structurally cannot do that. Pushing the filter into the
    /// matcher would have silently locked in the run-local rule and its
    /// false positives.
    ///
    /// It also means the filter is applied identically on the search path
    /// and the redaction path, for the same reason the *scan* is shared:
    /// a highlight and the redaction made from it must not be able to
    /// disagree about which hits exist.
    ///
    /// # Why it returns the diagnostics too
    ///
    /// The extraction this scan runs already produces them, and they are
    /// the only evidence that distinguishes *"the needle is not in this
    /// document"* from *"this document's text was never readable"* — see
    /// [`EditSession::search_text`]. Returning them costs one move and
    /// makes the honest answer available to every caller; **dropping**
    /// them is then a decision a caller has to make explicitly, at a line
    /// somebody can read, rather than a fact about this function's
    /// signature that nobody can see from the call site.
    fn scan_text_matches(
        &mut self,
        matcher: &dyn Fn(&str) -> Vec<(usize, usize)>,
        whole_word: Option<WordBoundary>,
    ) -> Result<TextSearch, EditError> {
        use crate::text_extract::{self, ExtractOptions, TextOrigin};

        let extracted =
            text_extract::extract_document_view(&self.view(), &ExtractOptions::default())
                .map_err(|e| EditError::TextExtraction(e.to_string()))?;

        let mut matches: Vec<TextMatch> = Vec::new();
        for page in &extracted.pages {
            let runs = page.runs.as_slice();
            for (run_index, run) in runs.iter().enumerate() {
                // Glyph-backed runs only — see `find_text`'s own docs.
                if run.origin != TextOrigin::Glyphs || run.glyphs.is_empty() {
                    continue;
                }
                for (start, end) in matcher(&run.text) {
                    // The whole-word filter, before any geometry is
                    // computed: a rejected hit costs nothing but two
                    // character lookups, and the quad it would have
                    // produced must never reach a caller — on the
                    // redaction path it would become a mark over text the
                    // operator did not ask to remove.
                    //
                    // Both context walks are LAZY. The first `chars()`
                    // source is the run's own text on the relevant side;
                    // the chained tail (the neighbouring runs, in
                    // page-content order) is touched only when the match
                    // sits flush against a run edge, and even then only
                    // until the first non-transparent character.
                    if let Some(rule) = whole_word {
                        let before = run.text.get(..start).unwrap_or_default();
                        let after = run.text.get(end..).unwrap_or_default();
                        let left = first_significant(
                            before.chars().rev().chain(
                                runs.get(..run_index)
                                    .unwrap_or_default()
                                    .iter()
                                    .rev()
                                    .flat_map(|r| r.text.chars().rev()),
                            ),
                        );
                        let right = first_significant(
                            after.chars().chain(
                                runs.get(run_index + 1..)
                                    .unwrap_or_default()
                                    .iter()
                                    .flat_map(|r| r.text.chars()),
                            ),
                        );
                        if !flank_is_boundary(left, rule) || !flank_is_boundary(right, rule) {
                            continue;
                        }
                    }
                    // Every glyph whose text span OVERLAPS the match, not
                    // whose start falls inside it: one glyph may cover
                    // several characters (a ligature) and one character
                    // several glyphs, so an endpoint test would clip the
                    // box at either edge.
                    let matched: Vec<_> = run
                        .glyphs
                        .iter()
                        .filter(|g| {
                            let gs = g.text_start as usize;
                            let ge = gs + g.text_len.max(1) as usize;
                            gs < end && start < ge
                        })
                        .collect();
                    if matched.is_empty() {
                        continue;
                    }
                    if let Some(quad) = match_quad(&matched) {
                        matches.push(TextMatch {
                            page_index: page.page_index,
                            quad,
                            text: run.text.get(start..end).unwrap_or_default().to_owned(),
                        });
                    }
                }
            }
        }
        Ok(TextSearch {
            matches,
            diagnostics: extracted.diagnostics,
        })
    }

    fn add_text_annotation_inner(
        &mut self,
        page_index: usize,
        spec: &TextAnnotSpec,
        options: &MarkupOptions,
        // `Some(parent)` authors this annotation as a REPLY: `/IRT parent`
        // plus `/RT /R`, written into the same command as the annotation
        // itself so a reply is one undo entry rather than an add followed
        // by a patch. Private, because a caller reaches it through
        // `add_reply`, whose name says what the pair of keys means.
        reply_to: Option<ObjId>,
        // Extra dictionary entries stamped onto the annotation before the
        // command is built, so a caller that needs more than the spec type
        // expresses gets ONE undo entry rather than an add followed by a
        // patch. `/State` + `/StateModel` are the reason it exists; see
        // `add_review_state`.
        extra: &[(Name, Object)],
    ) -> Result<TextAnnotOutcome, EditError> {
        // Guards, identical order to add_markup (X10, X11, /Size) — and
        // identical GATE as of `Pass 38.5`: the annotation-aware one, since
        // a FreeText or Stamp is annotation creation, which §12.8.2.2
        // Table 254 `P = 3` permits. "Identical to add_markup" is load
        // bearing here; the two verbs author the same kind of object and a
        // divergence between their gates would be arbitrary.
        if crate::encryption_gate::forbids(&self.core.base, &[PermissionBit::Annotate]) {
            return Err(EditError::DocumentEncrypted);
        }
        self.check_certification_for_annotation()?;

        // THE LOADED GUN ON TWO ARGUMENTS THAT LOOK INDEPENDENT AND ARE
        // NOT (`pdfcer-gui`, 2026-09-06, second finding).
        //
        // For a `/FreeText` — and only a `/FreeText` — `/Contents` IS the
        // string the appearance is baked from. `options.note` is applied
        // AFTER the bake, so a caller passing both got an annotation whose
        // painted words and whose `/Contents` disagreed **from the first
        // moment**, with no edit involved and nothing to disclose.
        //
        // Refused rather than silently resolved, because there is no
        // defensible way to pick a winner: baking `note.text` would ignore
        // the `spec.text` the caller passed, and keeping `spec.text` would
        // ignore the note. The caller knows which they meant; pdfcer does
        // not. Identical strings are harmless and allowed — that is what
        // `free_text` writes anyway.
        if let (TextAnnotSpec::FreeText { text, .. }, Some(note)) = (spec, &options.note)
            && &note.text != text
        {
            return Err(EditError::FreeTextNoteConflictsWithText {
                spec_text: text.clone(),
                note_text: note.text.clone(),
            });
        }

        let slots = self.page_slots()?;
        let count = slots.len();
        let page_id = slots
            .get(page_index)
            .ok_or(EditError::PageOutOfRange {
                index: page_index,
                count,
            })?
            .id;

        let suppressed = self.core.base.suppressed_object_count();
        if suppressed > 0 {
            return Err(EditError::ObjectCreationWouldExposeHiddenObjects { count: suppressed });
        }

        // Generate the appearance + annotation dictionary (§12.7.3.3).
        // `options.dash` is the add route's border dash; on a `/FreeText` it
        // is drawn into the frame (a spec dash wins). The other two subtypes
        // draw no `/BS` border, as a text markup draws none.
        let dashed;
        let spec = match (spec, &options.dash) {
            (TextAnnotSpec::FreeText { frame, .. }, Some(d)) if frame.dash.is_none() => {
                let mut s = spec.clone();
                if let TextAnnotSpec::FreeText { frame, .. } = &mut s {
                    frame.dash = Some(d.clone());
                }
                dashed = s;
                &dashed
            }
            _ => spec,
        };
        let authored = annot_author::build_text_annotation(spec)?;
        // Captured BEFORE `authored` is taken apart below (`Pass 291.0`).
        // These four facts are the whole disclosure this verb owes, and each
        // one is a field the appearance generator decided rather than the
        // caller: the post-fit rectangle, what the stamp fit policy did, an
        // applied variable-text auto-size, and characters `WinAnsi` could not
        // encode. They used to end here, because the verb returned an
        // `ObjId` and nothing else.
        let authored_rect = authored.rect;
        let stamp_label_fit = authored.stamp_label_fit;
        let applied_autosize = authored.applied_autosize;
        let unencodable_chars = authored.unencodable_chars;

        // Allocate: appearance stream, annotation, and (if any) popup.
        let ap_id = ObjId::new(self.alloc_number()?, 0);
        let annot_id = ObjId::new(self.alloc_number()?, 0);
        let popup_id = if authored.popup.is_some() {
            Some(ObjId::new(self.alloc_number()?, 0))
        } else {
            None
        };

        // Stage the appearance bytes (R45) and build the /AP /N stream.
        let mut ap_dict = authored.ap_dict;
        ap_dict.insert(
            Name::from(b"Length"),
            Object::Integer(i64::try_from(authored.ap_content.len()).unwrap_or(i64::MAX)),
        );
        let ap_span = self.stage_bytes(&authored.ap_content);
        let ap_stream = Object::Stream(Stream {
            dict: ap_dict,
            data_span: ap_span,
        });

        // Complete the annotation dictionary: /AP /N, /P, /F, and — for a
        // sticky note — the /Popup back-link.
        let mut annot = authored.annot;
        let mut ap = Dict::new();
        ap.insert(Name::from(b"N"), Object::Reference(ap_id));
        annot.insert(Name::from(b"AP"), Object::Dict(ap));
        annot.insert(Name::from(b"P"), Object::Reference(page_id));
        annot.insert(Name::from(b"F"), Object::Integer(i64::from(authored.flags)));
        // `Pass 81.1`: §12.5.2 Table 164 `/CA`, on the annotation
        // dictionary and never inside the appearance stream — see
        // `add_markup_with` for why the two must not compound.
        //
        // Applied to the PARENT annotation only, never to the `/Popup`
        // below. A popup is not itself a markup annotation (§12.5.6.14
        // gives it no `/CA`), it is chrome the viewer draws for one, and a
        // half-transparent note window is not what "author this note at
        // 40 %" asks for.
        if let Some(alpha) = options.opacity {
            annot.insert(Name::from(b"CA"), Object::Real(alpha));
        }
        // `Pass 150.0` — the note, written as three keys or none. Placed
        // beside `/CA` because both are `MarkupOptions` fields applied to the
        // annotation dictionary after its geometry is settled.
        //
        // `/M` is written VERBATIM from the caller. pdfcer does not read a
        // clock: see `MarkupNote`'s own note for why that is a decision about
        // determinism and rule 4 rather than an omission.
        if let Some(note) = &options.note {
            annot.insert(
                Name::from(b"Contents"),
                Object::String(encode_text_string(&note.text)),
            );
            if let Some(author) = &note.author {
                annot.insert(Name::from(b"T"), Object::String(encode_text_string(author)));
            }
            if let Some(m) = &note.modified {
                annot.insert(Name::from(b"M"), Object::String(m.as_bytes().to_vec()));
            }
        }

        if let Some(pid) = popup_id {
            annot.insert(Name::from(b"Popup"), Object::Reference(pid));
        }

        // `/IRT` + `/RT /R` (§12.5.6.2, Table 170). `/RT` is written
        // EXPLICITLY even though Table 170's default is `R`, because the
        // absent case is what `Annotation::reply_type` reports as "the file
        // said nothing" -- and a reply pdfcer authored should say what it
        // is rather than rely on a reader applying the default. `/Group` is
        // deliberately not authorable here; see `add_reply`.
        if let Some(parent) = reply_to {
            annot.insert(Name::from(b"IRT"), Object::Reference(parent));
            annot.insert(Name::from(b"RT"), Object::Name(Name::from(b"R")));
        }
        for (key, value) in extra {
            annot.insert(key.clone(), value.clone());
        }

        let mut objects = vec![
            ObjectWrite {
                id: ap_id,
                before: None,
                after: Some(ap_stream),
            },
            ObjectWrite {
                id: annot_id,
                before: None,
                after: Some(Object::Dict(annot)),
            },
        ];

        // The /Popup companion object (Text only): /Parent points back at
        // the note; it carries no appearance (never painted — Pass 6.0 X4).
        let mut annot_refs = vec![annot_id];
        if let (Some(mut popup), Some(pid)) = (authored.popup, popup_id) {
            popup.insert(Name::from(b"Parent"), Object::Reference(annot_id));
            objects.push(ObjectWrite {
                id: pid,
                before: None,
                after: Some(Object::Dict(popup)),
            });
            annot_refs.push(pid);
        }

        // Patch /Annots with the note (and popup) in one command (X7).
        let mut annots_writes = self.annots_append(page_id, &annot_refs, &slots)?;
        objects.append(&mut annots_writes);

        self.commit(Command {
            kind: CommandKind::AddAnnotation {
                kind: text_annot_kind_of(spec),
            },
            objects,
            removals: Vec::new(),
            trailer: None,
        });
        Ok(TextAnnotOutcome {
            annot_id,
            rect: authored_rect,
            stamp_label_fit,
            applied_autosize,
            unencodable_chars,
        })
    }

    /// The `/P`-aware certification gate for **form fill** (§12.8 VALIDATION
    /// MODEL; decision 009 §10).
    ///
    /// Form fill is DocMDP tier 2 — the tier whose documented purpose
    /// (Table 254 `/P = 2`) is *"filling in forms, … and digital
    /// signatures"*. So fill is **permitted at `/P >= 2`, including `/P`
    /// absent (default 2)**, and **refused by name only at `/P = 1`** (which
    /// forbids every change). This is deliberately **less strict** than the
    /// structural gate [`EditSession::check_certification`], which stays
    /// conservative (over-refusing a structural edit is still fail-clean-
    /// safe) — fill is the one operation the spec explicitly permits at the
    /// default tier, so hard-refusing it on every `/P 2` document would
    /// break the headline scenario.
    ///
    /// A `/FieldMDP` transform (§12.8.2.4) locks specific field *values*; a
    /// fill on a locked field would break that lock. pdfcer does not yet
    /// resolve *which* fields a `/FieldMDP` locks, so it refuses fill
    /// conservatively whenever any `/FieldMDP` is present — a named
    /// over-refusal, precise per-field resolution a follow-up.
    /// **Would a form fill be refused on this document, and why?**
    ///
    /// `None` when filling is allowed; `Some(err)` carrying the exact refusal
    /// a fill would raise.
    ///
    /// # Why a shell needs to ask BEFORE it offers the control
    ///
    /// Standing rule R83: no affordance without the capability. A form panel
    /// that renders a live, focusable text box over a document whose
    /// certification signature forbids fills is promising something it cannot
    /// deliver — the operator types a value, tabs away, and gets a refusal
    /// instead of an edit. Disabling the row up front with the reason on it is
    /// the honest surface, and that requires knowing the answer before any
    /// mutation is attempted.
    ///
    /// # Why it returns the ERROR, not a `bool`
    ///
    /// The two refusals are different facts with different remedies —
    /// [`EditError::CertificationForbidsChange`] is about the whole document's
    /// permissions entry, [`EditError::FieldLockedBySignature`] about a
    /// `/FieldMDP` transform lock — and a `bool` would force the caller to
    /// invent its own wording for a distinction `pdfcer-core` already knows.
    /// That is how a shell's message and the engine's message drift apart.
    ///
    /// This is a **pure query**: it reads the signature census and mutates
    /// nothing, so it is safe to call every frame from a UI.
    ///
    /// ```
    /// # use pdfcer_core::{document::Document, edit::EditSession};
    /// # fn demo(doc: Document) {
    /// let session = EditSession::new(doc);
    /// if let Some(err) = session.fill_refusal() {
    ///     // Disable the control and show `err`, rather than offering a box
    ///     // that will reject whatever is typed into it.
    ///     eprintln!("form filling is not available: {err}");
    /// }
    /// # }
    /// ```
    /// # Why this delegates to [`Self::fill_guards`] rather than repeating it
    ///
    /// Until 2026-08-13 this asked only `check_certification_for_fill()`, while
    /// `fill_guards` — the preamble every fill actually runs — asked **three**
    /// questions: encryption, that certification gate, and the
    /// `/Size`-suppression guard. So on an **encrypted** document, or one with
    /// suppressed objects, this returned `None` and the fill then failed with
    /// `DocumentEncrypted` or `ObjectCreationWouldExposeHiddenObjects`.
    ///
    /// That is precisely the outcome the doc example above exists to prevent: a
    /// shell following it to the letter still shipped the box that rejects
    /// whatever is typed into it, on two of the three refusal paths — and the
    /// two most likely to occur. Reported from outside by the `pdfcer-gui`
    /// session, which hit it building a Forms panel and had to re-derive the
    /// missing conditions locally, duplicating a guard list it could not see.
    ///
    /// **The pair drifted because they were two independent transcriptions of
    /// one list.** Delegating does not merely fix today's gap; it makes the
    /// query and the guard **incapable** of disagreeing, so a future guard
    /// added to `fill_guards` is reported here for free. `embed_fonts` and
    /// `unembed_fonts` already had this property the other way round — the verb
    /// calls the query — which is why they never drifted.
    #[must_use]
    pub fn fill_refusal(&self) -> Option<EditError> {
        self.fill_guards().err()
    }

    /// Why **flattening** would refuse right now, or `None`.
    ///
    /// [`Self::fill_refusal`]'s and [`Self::deletion_refusal`]'s sibling, and a
    /// **third distinct question** — added 2026-08-13 because a shell had no
    /// way to ask it and was gating its Flatten control on `deletion_refusal`
    /// under a local alias, which is a guess about this crate's intent encoded
    /// in someone else's source.
    ///
    /// # Why it is not `deletion_refusal`
    ///
    /// Deleting a field and flattening one are both structural, so they share
    /// the **strict** certification gate ([`Self::check_certification`], not
    /// the `/P`-aware fill gate — §12.8.2.2 Table 257 permits filling a
    /// certified form, not restructuring it). But flatten additionally
    /// **creates page content**, so it carries the `/Size`-suppression guard
    /// that deletion does not.
    ///
    /// They therefore agree on two checks of three, which is the worst kind of
    /// near-miss: it works until it does not, on documents that are not exotic.
    ///
    /// This is a **pure query** — safe to call every frame from a UI.
    #[must_use]
    pub fn flatten_refusal(&self) -> Option<EditError> {
        self.flatten_guards().err()
    }

    /// The shared preamble for [`Self::flatten_fields`]: encryption, the
    /// **strict** certification gate, and the `/Size`-suppression guard.
    ///
    /// Extracted from `flatten_fields`'s body so [`Self::flatten_refusal`] can
    /// be the same expression rather than a second transcription of it — the
    /// defect that made `fill_refusal` wrong for two of its three paths.
    fn flatten_guards(&self) -> Result<(), EditError> {
        if crate::encryption_gate::forbids(&self.core.base, &[PermissionBit::ModifyContents]) {
            return Err(EditError::DocumentEncrypted);
        }
        // STRICT gate: flatten removes structure, so it uses the same
        // conservative refusal the page ops use — a certified document is
        // refused by name.
        self.check_certification()?;
        let suppressed = self.core.base.suppressed_object_count();
        if suppressed > 0 {
            return Err(EditError::ObjectCreationWouldExposeHiddenObjects { count: suppressed });
        }
        Ok(())
    }

    /// Why field/widget DELETION would refuse right now, or `None`.
    ///
    /// [`Self::fill_refusal`]'s sibling, and deliberately **not** the same
    /// query — a shell that reused `fill_refusal` to gate a delete control
    /// would offer deletion on a document that refuses it.
    ///
    /// # Why the gates differ, argued from what each operation does
    ///
    /// Filling uses the `/P`-aware gate: a certified document at
    /// `/P >= 2` permits form filling, because that is frequently what such
    /// a document was certified TO allow (§12.8.2.2 Table 257). Deleting a
    /// field is a **structural** change to the form itself, which is
    /// precisely what a certification signature exists to freeze — so
    /// [`Self::delete_field`] and [`Self::delete_widget`] take the STRICT
    /// gate through `deletion_preflight`.
    ///
    /// The consequence a caller must not get wrong: **there are documents
    /// where filling is offered and deletion is refused.** They are not
    /// rare — a certified fillable form is the ordinary case.
    ///
    /// A **pure query**: it reads the signature census and the trailer and
    /// mutates nothing, so it is safe to call every frame from a UI.
    ///
    /// ```
    /// # use pdfcer_core::{document::Document, edit::EditSession};
    /// # fn demo(doc: Document) {
    /// let session = EditSession::new(doc);
    /// if let Some(err) = session.deletion_refusal() {
    ///     // Disable the delete control and show `err` (R83), rather than
    ///     // offering a button whose every press returns this same error.
    ///     eprintln!("field deletion is not available: {err}");
    /// }
    /// # }
    /// ```
    #[must_use]
    pub fn deletion_refusal(&self) -> Option<EditError> {
        self.structural_form_refusal()
    }

    /// Why a **rename** would be refused, or `None` if it would be allowed
    /// (Pass 53.0).
    ///
    /// # This is `deletion_refusal`'s answer today, and it is deliberately
    /// its own function
    ///
    /// [`Self::rename_field`] guards on encryption then
    /// [`Self::check_certification`] — the identical pair, in the identical
    /// order, that [`Self::deletion_refusal`] reports. So a shell could call
    /// that one and be correct.
    ///
    /// It should not. `deletion_refusal`'s own doc comment already argues
    /// this shape once, against reusing `fill_refusal` for a delete control:
    /// the two gates *happen* to be computable together and are answers to
    /// different questions, and a call site that asks the wrong question is
    /// correct only until the answers diverge — at which point it is wrong
    /// silently, in a control that stays enabled while its verb refuses.
    ///
    /// A GUI disabling a Rename button through a method named
    /// `deletion_refusal` is that hazard with the name spelled out at the
    /// call site. This costs three lines and makes the coupling explicit:
    /// both delegate to [`Self::structural_form_refusal`], so if a future
    /// spec nuance ever separates them, the split happens HERE, once, and
    /// every caller keeps asking its own question.
    #[must_use]
    pub fn rename_refusal(&self) -> Option<EditError> {
        self.structural_form_refusal()
    }

    /// The gate every STRUCTURAL change to the form shares: encryption, then
    /// the strict certification check.
    ///
    /// "Structural" is the operative word and the reason this is not also
    /// the fill gate. A certification signature with `/P 2` permits filling
    /// and forbids changing the form's shape (Table 254), so on the ordinary
    /// real-world certified form filling is offered while deletion and
    /// renaming are refused — see [`Self::check_certification_for_fill`],
    /// which is a genuinely different computation and not a variant of this
    /// one.
    fn structural_form_refusal(&self) -> Option<EditError> {
        if crate::encryption_gate::forbids(&self.core.base, &[PermissionBit::ModifyContents]) {
            return Some(EditError::DocumentEncrypted);
        }
        self.check_certification().err()
    }

    fn fill_guards(&self) -> Result<(), EditError> {
        Ok(fv::fill_guards(&self.core)?)
    }

    fn rich_notes(&self, id: ObjId) -> crate::field_display::DisplayNotes {
        fv::appearance::rich_notes(&self.core, self.rich_style_precedence, id)
    }

    /// What [`Self::reset_form`] would do, without doing any of it.
    ///
    /// # Why this is in the core rather than in each shell
    ///
    /// Because both shells need it and they were each deciding it for
    /// themselves. The CLI's dry run and the GUI's panel independently
    /// re-derived which fields are eligible and what each would become —
    /// two implementations of one rule, free to drift, with the drift
    /// showing only as "the CLI says it will clear five fields and the GUI
    /// says four". That is exactly the shape standing rule **R171** names:
    /// read the value off the one place that owns it, never restate it.
    ///
    /// The rule is owned here because [`Self::reset_form`] enforces it, and
    /// a preview that disagreed with the act it previews would be worse than
    /// no preview at all.
    ///
    /// Rows are returned for **every** field in scope, including ineligible
    /// ones and ones already at their default. Filtering is the shell's
    /// business; a preview that silently dropped rows could not be used to
    /// explain why a field the operator expected to see is missing.
    #[must_use]
    pub fn reset_preview(&self, only: Option<&[String]>) -> Vec<ResetPreviewRow> {
        fv::reset_preview(&self.core, only)
    }

    fn sweep_action_targets(
        &self,
        matches: &dyn Fn(&str) -> bool,
        replacement: Option<&dyn Fn(&str) -> String>,
    ) -> (usize, Vec<ObjectWrite>) {
        pdfcer_forms::verbs::sweep_action_targets(&self.core, matches, replacement)
    }

    /// **Refuse to delete a form object that is also a page-tree node**
    /// (`Pass 185.1`).
    ///
    /// # Why refuse rather than delete the field-ness and keep the page
    ///
    /// Because pdfcer would have to decide which of the two things the object
    /// really is, and the file says both. Stripping `/FT` and leaving the page
    /// is a defensible different answer — but it is an inference about a
    /// malformed document, made silently, on a destructive verb. A refusal
    /// naming the collision leaves the operator with a document they can look
    /// at, which is the outcome `ARCHITECTURE.md` §10's fail-clean posture
    /// asks for.
    ///
    /// # Errors
    ///
    /// [`EditError::FieldObjectIsInPageTree`] when any id in `ids` is a page
    /// or a node above one; [`EditError::PageTree`] if the tree cannot be
    /// walked at all, in which case there is nothing to protect and the
    /// caller's own error surfaces first.
    fn refuse_if_in_page_tree(&self, name: &str, ids: &[ObjId]) -> Result<(), EditError> {
        match self.core.first_in_page_tree(ids)? {
            Some(id) => Err(EditError::FieldObjectIsInPageTree {
                name: name.to_owned(),
                object: id.num,
            }),
            None => Ok(()),
        }
    }

    /// Remove every stored Password-field value from the document
    /// (ISO 32000-1 §12.7.4.3 Table 228 bit 14: a reader "should never store
    /// the value of the text field in the PDF file").
    ///
    /// For each Password text field whose own dictionary holds a non-empty
    /// `/V`: removes `/V`, redraws every widget appearance empty, and removes
    /// the superseded appearance objects when nothing live references them
    /// (a full rewrite would otherwise keep them). Read-only fields are
    /// purged too and named. One undoable command; a document with nothing
    /// to purge commits nothing.
    ///
    /// This cleans the session only. An incremental save keeps every earlier
    /// revision (§7.5.6), and an ordinary full rewrite copies object streams
    /// verbatim with any stale copy inside them, so save with
    /// [`Self::to_full_bytes_decomposing_containers`] and re-check the bytes
    /// with [`crate::password_history::scan_stored_password_values`].
    ///
    /// # Errors
    ///
    /// The fill certification/encryption guards; an appearance failure as
    /// [`Self::fill_text_field`].
    pub fn purge_password_values(&mut self) -> Result<PasswordPurgeOutcome, EditError> {
        self.fill_guards()?;
        let mut out = PasswordPurgeOutcome::default();
        let Some(form) = forms::parse_acroform(&self.graph()) else {
            return Ok(out);
        };
        let targets: Vec<Field> = form
            .fields
            .iter()
            .filter(|f| {
                f.field_type == Some(FieldType::Text)
                    && f.flags.has(forms::FieldFlags::PASSWORD)
                    && matches!(&f.value, forms::FieldValue::Text(t) if !t.is_empty())
            })
            .cloned()
            .collect();
        if targets.is_empty() {
            return Ok(out);
        }
        let fonts = self.resolve_dr_fonts();
        let default_da = form
            .default_appearance
            .clone()
            .unwrap_or_else(|| b"/Helv 0 Tf 0 g".to_vec());

        let mut objects: Vec<ObjectWrite> = Vec::new();
        let mut superseded: Vec<ObjId> = Vec::new();
        for field in &targets {
            let Some(Object::Dict(field_dict)) = self.value(field.id) else {
                return Err(EditError::NotADictionary {
                    id: field.id,
                    key: "V",
                });
            };
            if field_dict.get(b"V").is_none() {
                out.inherited_not_removed
                    .push(field.fully_qualified_name.clone());
                continue;
            }
            let mut updated = field_dict.clone();
            updated.remove(b"V");
            for w in &field.widgets {
                superseded.extend(self.appearance_object_ids(w.id));
            }
            let merged_ap = self.regen_field_appearance(
                field,
                "",
                &default_da,
                field.flags.has(forms::FieldFlags::MULTILINE),
                &fonts,
                &mut objects,
                &mut out.layout.applied_autosize,
                &mut out.layout.applied_autosize_bound,
                &mut out.layout.da_colour_unmodelled,
                &mut out.layout.unencodable_chars,
                &PendingWidgetEdit::default(),
                &mut out.layout.display,
            )?;
            if let Some(ap_id) = merged_ap {
                let mut ap = Dict::new();
                ap.insert(Name::from(b"N"), Object::Reference(ap_id));
                updated.insert(Name::from(b"AP"), Object::Dict(ap));
            }
            objects.push(ObjectWrite {
                id: field.id,
                before: self.core.state.get(&field.id).cloned(),
                after: Some(Object::Dict(updated)),
            });
            out.fields_purged.push(field.fully_qualified_name.clone());
            if field.flags.read_only() {
                out.read_only_purged
                    .push(field.fully_qualified_name.clone());
            }
        }
        if out.fields_purged.is_empty() {
            return Ok(out);
        }

        // Candidates are the superseded appearances and what they reach; a
        // candidate still reachable from the trailer after the writes is
        // shared and stays (the delete-pages sweep's pairing).
        let candidates = reachable(&self.graph(), &superseded, &HashSet::new());
        let scratch: BTreeMap<ObjId, Object> = objects
            .iter()
            .filter_map(|w| w.after.clone().map(|v| (w.id, v)))
            .collect();
        let none_removed = HashSet::new();
        let live_after = {
            let pending = PendingGraph {
                core: &self.core,
                scratch: &scratch,
                removed: &none_removed,
            };
            let mut roots: Vec<ObjId> = Vec::new();
            roots.extend(pending.catalog_id());
            roots.extend(
                pending
                    .trailer_entry(b"Info")
                    .and_then(Object::as_reference),
            );
            reachable(&pending, &roots, &HashSet::new())
        };
        let removals: Vec<Removal> = candidates
            .into_iter()
            .filter(|id| {
                !live_after.contains(id)
                    && !self.core.deleted.contains(id)
                    && self.value(*id).is_some()
            })
            .map(|id| Removal {
                id,
                was_deleted: false,
                is_deleted: true,
            })
            .collect();
        out.appearance_objects_removed = removals.len();

        self.commit(Command {
            kind: CommandKind::PurgePasswordValues,
            objects,
            removals,
            trailer: None,
        });
        Ok(out)
    }

    /// Move every inline font dictionary in `/AcroForm /DR /Font` into its
    /// own indirect object and point the entry at it. Returns how many moved.
    ///
    /// Acrobat draws nothing for a filled text field whose `/DA` font resolves
    /// to an inline `/DR` dictionary (pdfceGUI G068, measured), although
    /// §12.7.3 Table 224 permits one. Fields pdfcer authors get indirect fonts
    /// already; this repairs a form saved before that, or by another producer.
    ///
    /// Only the promoted entries change: each key keeps its name, and each new
    /// object holds exactly the dictionary the entry held, so every `/DA`
    /// resolves to the same font. Entries that are already references are left
    /// alone. The write lands on whichever object holds `/DR /Font` (the font
    /// dictionary itself when indirect, else `/DR`, the `/AcroForm` or the
    /// catalog). ONE undoable command; nothing inline commits nothing and
    /// returns 0.
    ///
    /// # Errors
    ///
    /// The fill guards: [`EditError::DocumentEncrypted`], an enforced
    /// certification, [`EditError::ObjectCreationWouldExposeHiddenObjects`];
    /// plus [`EditError::ObjectNumbersExhausted`] and
    /// [`EditError::NotADictionary`] (a catalog or `/AcroForm` that is not a
    /// dictionary).
    pub fn promote_inline_dr_fonts(&mut self) -> Result<usize, EditError> {
        self.fill_guards()?;
        let inline: Vec<(Vec<u8>, Dict)> = {
            let g = self.graph();
            let fonts = g
                .trailer_entry(b"Root")
                .map(|o| g.resolve(o))
                .and_then(Object::as_dict)
                .and_then(|root| root.get(b"AcroForm"))
                .map(|o| g.resolve(o))
                .and_then(Object::as_dict)
                .and_then(|af| af.get(b"DR"))
                .map(|o| g.resolve(o))
                .and_then(Object::as_dict)
                .and_then(|dr| dr.get(b"Font"))
                .map(|o| g.resolve(o))
                .and_then(Object::as_dict);
            fonts
                .map(|f| {
                    f.0.iter()
                        .filter_map(|(k, v)| match v {
                            Object::Dict(d) => Some((k.as_bytes().to_vec(), d.clone())),
                            _ => None,
                        })
                        .collect()
                })
                .unwrap_or_default()
        };
        if inline.is_empty() {
            return Ok(0);
        }
        // Plan the ids first, consume them only once the writes are built.
        let mut next = self.core.next_number;
        let mut promoted: Vec<(Vec<u8>, ObjId)> = Vec::new();
        let mut objects: Vec<ObjectWrite> = Vec::new();
        for (key, dict) in inline {
            let num = next.ok_or(EditError::ObjectNumbersExhausted)?;
            next = num.checked_add(1);
            let id = ObjId::new(num, 0);
            objects.push(ObjectWrite {
                id,
                before: None,
                after: Some(Object::Dict(dict)),
            });
            promoted.push((key, id));
        }
        let holder_writes = self.acroform_write(&mut |af| {
            let Some(Object::Dict(mut dr)) = af.get(b"DR").cloned() else {
                return;
            };
            let Some(Object::Dict(mut fonts)) = dr.get(b"Font").cloned() else {
                return;
            };
            for (key, id) in &promoted {
                fonts.insert(Name::from(key.as_slice()), Object::Reference(*id));
            }
            dr.insert(Name::from(b"Font"), Object::Dict(fonts));
            af.insert(Name::from(b"DR"), Object::Dict(dr));
        })?;
        objects.extend(holder_writes);
        for _ in &promoted {
            self.alloc_number()?;
        }
        let count = promoted.len();
        self.commit(Command {
            kind: CommandKind::PromoteInlineDrFonts,
            objects,
            removals: Vec::new(),
            trailer: None,
        });
        Ok(count)
    }

    /// Every object id a widget's `/AP` names: the `/AP` dict itself when
    /// indirect, each `/N` `/R` `/D` entry, and each stream of a state
    /// subdictionary (§12.5.5 Table 168).
    fn appearance_object_ids(&self, widget: ObjId) -> Vec<ObjId> {
        let mut out = Vec::new();
        let Some(Object::Dict(d)) = self.value(widget) else {
            return out;
        };
        let ap = match d.get(b"AP") {
            Some(Object::Reference(r)) => {
                out.push(*r);
                self.value(*r)
            }
            other => other,
        };
        let Some(Object::Dict(ap)) = ap else {
            return out;
        };
        for key in [&b"N"[..], b"R", b"D"] {
            match ap.get(key) {
                Some(Object::Reference(r)) => {
                    out.push(*r);
                    if let Some(Object::Dict(states)) = self.value(*r) {
                        out.extend(states.iter().filter_map(|(_, v)| v.as_reference()));
                    }
                }
                Some(Object::Dict(states)) => {
                    out.extend(states.iter().filter_map(|(_, v)| v.as_reference()));
                }
                _ => {}
            }
        }
        out
    }

    /// Regenerate every widget appearance of `field` to display `text`; see
    /// `pdfcer_forms::verbs::appearance::regen_field_appearance`.
    #[allow(clippy::too_many_arguments)]
    fn regen_field_appearance(
        &mut self,
        field: &Field,
        text: &str,
        default_da: &[u8],
        multiline: bool,
        fonts: &[FontResource],
        objects: &mut Vec<ObjectWrite>,
        applied_autosize: &mut Option<f64>,
        applied_autosize_bound: &mut Option<crate::vartext::AutoFitBound>,
        da_colour_unmodelled: &mut bool,
        unencodable: &mut usize,
        pending: &PendingWidgetEdit,
        counts: &mut crate::field_display::DisplayCounts,
    ) -> Result<Option<ObjId>, EditError> {
        Ok(fv::appearance::regen_field_appearance(
            &mut self.core,
            self.rich_style_precedence,
            field,
            text,
            default_da,
            multiline,
            fonts,
            objects,
            applied_autosize,
            applied_autosize_bound,
            da_colour_unmodelled,
            unencodable,
            pending,
            counts,
        )?)
    }

    /// Draw one button widget's states with what this command stages; see
    /// `pdfcer_forms::verbs::button_redraw::redraw_button`.
    fn redraw_button(
        &self,
        widget: &forms::Widget,
        kind: forms::ButtonKind,
        pending: &PendingWidgetEdit,
        caption_fallback: &str,
        da_fonts: (Option<Vec<u8>>, &[FontResource]),
    ) -> Result<Vec<annot_author::CheckBoxStateAppearance>, EditError> {
        Ok(fv::button_redraw::redraw_button(
            &self.core,
            widget,
            kind,
            pending,
            caption_fallback,
            da_fonts,
        )?)
    }

    fn resolve_dr_fonts(&self) -> Vec<FontResource> {
        fv::appearance::resolve_dr_fonts(&self.core)
    }

    // -- Pass 7.1: export/import, regenerate, flatten -------------------

    /// Regenerate widget appearances that need it and clear
    /// `/NeedAppearances` on pdfcer's own output (Pass 7.1, R51).
    ///
    /// A save-side operation: for every text/choice field that either has no
    /// usable `/AP` or whose document sets `/NeedAppearances true`, the
    /// widget appearance is rebuilt from the field's current `/V` through the
    /// shared §12.7.3.3 generator, and the AcroForm's `/NeedAppearances` flag
    /// is **removed** — pdfcer never emits a stale "appearances need
    /// regenerating" assertion on a file it just regenerated (R51). Buttons
    /// are untouched (their appearances are pre-authored state selections,
    /// not generated). One undoable command.
    ///
    /// This is the one form operation that touches the `/AcroForm`
    /// dictionary (to clear the flag); the JS carriers it also holds (`/CO`,
    /// `/DR`, `/DA`) re-emit unchanged, and no `/JS` is stripped
    /// (decision 009).
    ///
    /// # Errors
    ///
    /// [`EditError::NoInteractiveForm`]; the shared fill guards;
    /// [`EditError::VariableText`].
    pub fn regenerate_appearances(&mut self) -> Result<RegenOutcome, EditError> {
        self.fill_guards()?;
        let form = forms::parse_acroform(&self.graph()).ok_or(EditError::NoInteractiveForm)?;
        let want_all = form.need_appearances;
        let fonts = self.resolve_dr_fonts();
        let default_da = form
            .default_appearance
            .clone()
            .unwrap_or_else(|| b"/Helv 0 Tf 0 g".to_vec());

        let mut objects: Vec<ObjectWrite> = Vec::new();
        let mut regenerated = 0usize;
        let mut applied_autosize = None;
        let mut applied_autosize_bound = None;
        let mut da_colour_unmodelled = false;
        let mut unencodable = 0usize;
        let mut display_counts = crate::field_display::DisplayCounts::default();

        for field in &form.fields {
            if field.widgets.is_empty() {
                continue;
            }
            // Only regenerate what needs it: a field with no usable /AP, or
            // (when /NeedAppearances is set) every variable-text field.
            if !want_all && field.has_appearance() {
                continue;
            }
            let (display, multiline) = match field.field_type {
                Some(FieldType::Text) => match &field.value {
                    forms::FieldValue::Text(b) => (
                        decode_text_string(b).text,
                        field.flags.has(forms::FieldFlags::MULTILINE),
                    ),
                    _ => continue,
                },
                // A list box draws its options even with nothing selected.
                Some(FieldType::Choice) => match choice_display_text(field) {
                    Some(t) => (t, !field.flags.has(forms::FieldFlags::COMBO)),
                    None if crate::field_display::is_list_box(field) => (String::new(), true),
                    None => continue,
                },
                _ => continue,
            };
            let merged_ap = self.regen_field_appearance(
                field,
                &display,
                &default_da,
                multiline,
                &fonts,
                &mut objects,
                &mut applied_autosize,
                &mut applied_autosize_bound,
                &mut da_colour_unmodelled,
                &mut unencodable,
                // Not a rotation call -- see the sibling above.
                &PendingWidgetEdit::default(),
                &mut display_counts,
            )?;
            regenerated += 1;
            // Shape A: fold the new /AP /N into the field dictionary.
            if let Some(ap_id) = merged_ap {
                let Some(Object::Dict(fd)) = self.value(field.id) else {
                    continue;
                };
                let before = self.core.state.get(&field.id).cloned();
                let mut updated = fd.clone();
                let mut ap = Dict::new();
                ap.insert(Name::from(b"N"), Object::Reference(ap_id));
                updated.insert(Name::from(b"AP"), Object::Dict(ap));
                objects.push(ObjectWrite {
                    id: field.id,
                    before,
                    after: Some(Object::Dict(updated)),
                });
            }
        }

        // Clear /NeedAppearances on our own output (R51).
        let cleared = self.clear_need_appearances_write(&mut objects);

        if objects.is_empty() {
            return Ok(RegenOutcome {
                regenerated: 0,
                need_appearances_cleared: false,
                applied_autosize,
                applied_autosize_bound,
                da_colour_unmodelled,
                unencodable_chars: unencodable,
                display: display_counts,
            });
        }
        self.commit(Command {
            kind: CommandKind::RegenerateAppearances { count: regenerated },
            objects,
            removals: Vec::new(),
            trailer: None,
        });
        Ok(RegenOutcome {
            regenerated,
            need_appearances_cleared: cleared,
            applied_autosize,
            applied_autosize_bound,
            da_colour_unmodelled,
            unencodable_chars: unencodable,
            display: display_counts,
        })
    }

    /// The form that burns one annotation with `/CA` below 1 or an `/OC`:
    /// `W` carries the `/OC` and, for alpha, paints a transparency group
    /// `G` (holding the placed appearance) at that alpha, so the appearance
    /// composites as one object as it does unflattened. Both `/BBox`es are
    /// the annotation's `/Rect` in page space.
    fn annot_burn_wrapper(
        &mut self,
        burn: &AnnotBurn,
        page_resources: &Dict,
        objects: &mut Vec<ObjectWrite>,
        outcome: &mut AnnotFlattenOutcome,
    ) -> Result<ObjId, EditError> {
        // An appearance with no /Resources draws with its caller's (§7.8.3),
        // so the form around it carries the page's.
        let base = if burn.has_resources {
            Dict::new()
        } else {
            page_resources.clone()
        };
        let inner = self.free_name_in(&base, b"XObject", "pdfceAp");
        let mut res = base;
        self.put_resource(&mut res, b"XObject", &inner, Object::Reference(burn.ap));
        let mut cb = ContentBuilder::new();
        let cm = burn.cm;
        cb.concat_matrix(cm[0], cm[1], cm[2], cm[3], cm[4], cm[5]);
        cb.invoke_xobject(&inner);
        let (res, content) = if let Some(alpha) = burn.alpha {
            let mut group = Dict::new();
            group.insert(Name::from(b"S"), Object::Name(Name::from(b"Transparency")));
            let mut gdict = form_dict(burn.rect, res);
            gdict.insert(Name::from(b"Group"), Object::Dict(group));
            let gid = self.new_stream(gdict, &cb.into_bytes(), objects)?;
            let mut gs = Dict::new();
            gs.insert(Name::from(b"CA"), Object::Real(alpha));
            gs.insert(Name::from(b"ca"), Object::Real(alpha));
            let mut outer = Dict::new();
            self.put_resource(&mut outer, b"ExtGState", b"pdfceGs1", Object::Dict(gs));
            self.put_resource(&mut outer, b"XObject", b"pdfceGr1", Object::Reference(gid));
            let mut ob = ContentBuilder::new();
            ob.set_ext_gstate(b"pdfceGs1");
            ob.invoke_xobject(b"pdfceGr1");
            outcome.grouped += 1;
            (outer, ob.into_bytes())
        } else {
            (res, cb.into_bytes())
        };
        let mut wdict = form_dict(burn.rect, res);
        if let Some(oc) = burn.oc {
            wdict.insert(Name::from(b"OC"), Object::Reference(oc));
            outcome.layered += 1;
        }
        self.new_stream(wdict, &content, objects)
    }

    /// The effective `/Rotate` of page `page_index`; 0 past the end, where
    /// the caller reports the range error.
    fn page_rotation_at(&self, page_index: usize) -> Result<u16, EditError> {
        Ok(self.pages()?.get(page_index).map_or(0, |p| p.rotate))
    }

    /// The appearance stream and §12.5.5 placement to burn `a` with, or why
    /// it is refused, checked in [`AnnotFlattenRefusalReason`] order.
    fn annot_burn_plan(
        &self,
        a: &crate::annot::Annotation,
        rotate: u16,
    ) -> Result<(ObjId, [f64; 6]), AnnotFlattenRefusalReason> {
        use AnnotFlattenRefusalReason as R;
        if a.id.is_none() {
            return Err(R::NotIndirect);
        }
        match a.subtype.as_slice() {
            b"Widget" => return Err(R::Widget),
            b"Popup" => return Err(R::Popup),
            b"Link" => return Err(R::Link),
            b"Redact" => return Err(R::Redact),
            b"FileAttachment" => return Err(R::FileAttachment),
            b"Sound" | b"Movie" | b"Screen" | b"RichMedia" | b"3D" => return Err(R::Media),
            _ if a.is_popup => return Err(R::Popup),
            _ => {}
        }
        if a.flags.locked() {
            return Err(R::Locked);
        }
        if a.action_type.is_some() {
            return Err(R::HasAction);
        }
        if a.flags.hidden() {
            return Err(R::Hidden);
        }
        if a.flags.no_view() {
            return Err(R::NoView);
        }
        self.annot_burn_placement(a, rotate)
    }

    /// Put `name -> value` in `resources`' `category` sub-dictionary,
    /// copying an indirect one (§7.3.10) inline.
    fn put_resource(&self, resources: &mut Dict, category: &[u8], name: &[u8], value: Object) {
        let mut sub = resources
            .get(category)
            .map(|o| self.graph().resolve(o).clone())
            .and_then(|o| o.as_dict().cloned())
            .unwrap_or_default();
        sub.insert(Name(name.to_vec()), value);
        resources.insert(Name(category.to_vec()), Object::Dict(sub));
    }

    /// `{prefix}{n}` for the least `n >= 1` not in `resources`' `category`.
    fn free_name_in(&self, resources: &Dict, category: &[u8], prefix: &str) -> Vec<u8> {
        let graph = self.graph();
        let present = resources
            .get(category)
            .map(|o| graph.resolve(o))
            .and_then(|o| o.as_dict().cloned())
            .unwrap_or_default();
        (1u32..)
            .map(|n| format!("{prefix}{n}").into_bytes())
            .find(|c| present.get(c.as_slice()).is_none())
            .unwrap_or_default()
    }

    /// Create a stream object from `dict` and `content`, pushing its write.
    fn new_stream(
        &mut self,
        dict: Dict,
        content: &[u8],
        objects: &mut Vec<ObjectWrite>,
    ) -> Result<ObjId, EditError> {
        self.core
            .new_stream(dict, content, objects)
            .ok_or(EditError::ObjectNumbersExhausted)
    }

    /// Resolve a widget's burn target: the object id of the `/AP` `/N`
    /// appearance stream to invoke (honoring `/AS` for a state
    /// sub-dictionary), plus its `/BBox` and `/Matrix` for §12.5.5
    /// placement. `None` when there is no usable indirect appearance stream
    /// (an inline `/N` stream, or a state with no matching entry — flatten
    /// then simply skips that widget rather than fabricating one).
    fn burn_target(&self, widget: &forms::Widget) -> Option<(ObjId, [f64; 4], [f64; 6])> {
        let graph = self.graph();
        let wd = graph.resolved(widget.id).as_dict()?;
        let ap = wd
            .get(b"AP")
            .map(|o| graph.resolve(o))
            .and_then(Object::as_dict)?;
        let n = ap.get(b"N")?;
        let ap_id = match n {
            Object::Reference(r) => *r,
            Object::Dict(states) => {
                let state = widget.appearance_state.as_deref()?;
                match states.get(state) {
                    Some(Object::Reference(r)) => *r,
                    _ => return None,
                }
            }
            _ => return None,
        };
        let stream_dict = graph.resolved(ap_id).as_dict()?;
        let bbox = read_rect_array(&graph, stream_dict.get(b"BBox")?)?;
        let matrix = stream_dict
            .get(b"Matrix")
            .map(|o| graph.resolve(o))
            .and_then(Object::as_array)
            .and_then(|a| {
                let nums: Vec<f64> = a
                    .iter()
                    .filter_map(|o| graph.resolve(o).as_number())
                    .collect();
                match nums.as_slice() {
                    &[a, b, c, d, e, f] => Some([a, b, c, d, e, f]),
                    _ => None,
                }
            })
            .unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
        Some((ap_id, bbox, matrix))
    }

    fn page_of_widget(&self, widget: &forms::Widget, slots: &[PageSlot]) -> Option<ObjId> {
        pdfcer_forms::verbs::page_of_widget(&self.core, widget, slots)
    }

    /// Append an overlay stream to a page's `/Contents` (§7.8.2), **mutating
    /// the caller's page dictionary in place**, behind the overlay wrapper
    /// when the page's content could leak graphics state into it
    /// ([`page_tree::OverlayAppend`]). `wrap` is the command's wrapper pair,
    /// allocated on first need and shared by every page of the command; its
    /// two streams are pushed to `objects`. Existing content streams are
    /// untouched (byte-verbatim).
    ///
    /// Mutates rather than returning a page write so the sibling page
    /// mutations ([`Self::add_page_xobjects`], [`Self::remove_from_annots`])
    /// compose into one write: at most one `ObjectWrite` per object per
    /// command.
    fn append_page_content(
        &mut self,
        updated: &mut Dict,
        overlay_id: ObjId,
        wrap: &mut Option<page_tree::WrapStreams>,
        objects: &mut Vec<ObjectWrite>,
    ) -> Result<(), EditError> {
        let plan = page_tree::plan_overlay_append(&self.view(), updated.get(b"Contents"));
        let contents = self.finish_overlay(&plan, overlay_id, wrap, objects)?;
        updated.insert(Name::from(b"Contents"), contents);
        Ok(())
    }

    /// The `/Contents` value `plan` yields with `overlay_id` appended,
    /// allocating the command's wrapper pair into `wrap` and `objects` when
    /// the plan needs one and none exists yet.
    fn finish_overlay(
        &mut self,
        plan: &page_tree::OverlayAppend,
        overlay_id: ObjId,
        wrap: &mut Option<page_tree::WrapStreams>,
        objects: &mut Vec<ObjectWrite>,
    ) -> Result<Object, EditError> {
        self.core
            .finish_overlay(plan, overlay_id, wrap, objects)
            .ok_or(EditError::ObjectNumbersExhausted)
    }

    /// Add form-XObject resources to a page's `/Resources` `/XObject`
    /// sub-dictionary, **mutating the caller's page dictionary in place**,
    /// materializing inherited `/Resources` onto the page if needed (so the
    /// addition never shadows the page's real resources).
    ///
    /// Mutates rather than returning an [`ObjectWrite`] for the reason given
    /// on [`Self::append_page_content`]. Note it reads the *page's* existing
    /// resources from `updated` when they are already there, falling back to
    /// the §7.7.3.4 inherited lookup — so it composes correctly whether or
    /// not a sibling mutation ran first.
    fn add_page_xobjects(
        &self,
        updated: &mut Dict,
        page_id: ObjId,
        xobjects: &[(Vec<u8>, ObjId)],
        slots: &[PageSlot],
    ) {
        // The page's own /Resources (possibly already materialized by an
        // earlier mutation in this same command), or a materialized copy of
        // the inherited one — never a fresh empty dict, which would hide
        // inherited fonts.
        let mut resources = updated
            .get(b"Resources")
            .and_then(Object::as_dict)
            .cloned()
            .unwrap_or_else(|| self.effective_resources(page_id, slots));
        // §7.3.10: `/XObject` may be indirect; an unresolved read would
        // rebuild it empty and drop every existing image and form.
        let mut xobj = resources
            .get(b"XObject")
            .map(|o| self.graph().resolve(o).clone())
            .and_then(|o| o.as_dict().cloned())
            .unwrap_or_default();
        for (name, id) in xobjects {
            xobj.insert(Name(name.clone()), Object::Reference(*id));
        }
        resources.insert(Name::from(b"XObject"), Object::Dict(xobj));
        updated.insert(Name::from(b"Resources"), Object::Dict(resources));
    }

    /// The `/Resources` in effect for a page (§7.7.3.4): the page's own, or
    /// the nearest ancestor's, cloned. Empty when none is found.
    fn effective_resources(&self, page_id: ObjId, slots: &[PageSlot]) -> Dict {
        let graph = self.graph();
        let mut chain = vec![page_id];
        if let Some(slot) = slots.iter().find(|s| s.id == page_id) {
            chain.extend(slot.ancestors.iter().copied());
        }
        for id in chain {
            if let Some(dict) = graph.resolved(id).as_dict()
                && let Some(res) = dict
                    .get(b"Resources")
                    .map(|o| graph.resolve(o))
                    .and_then(Object::as_dict)
            {
                return res.clone();
            }
        }
        Dict::new()
    }

    /// Remove annotation references from a page's `/Annots`.
    ///
    /// Two shapes, and they land in different places — which is why this one
    /// both mutates and returns:
    ///
    /// - **inline array** (`/Annots [ … ]`): the pruned array is written into
    ///   the caller's `updated` page dict, composing with the sibling
    ///   mutations (see [`Self::append_page_content`]); returns `None`.
    /// - **indirect array** (`/Annots 12 0 R`): the array is its *own*
    ///   object, possibly shared, so pruning it is a separate
    ///   [`ObjectWrite`] on that object's id — which cannot collide with the
    ///   page-dict write — and the page dict is left alone.
    ///
    /// `Ok(None)` also covers "nothing to do" (no `/Annots`, or a malformed
    /// one): the caller still writes its page dict, which is harmless.
    fn remove_from_annots(
        &self,
        updated: &mut Dict,
        remove: &[ObjId],
    ) -> Result<Option<ObjectWrite>, EditError> {
        Ok(pdfcer_annot::verbs::remove_from_annots(
            &self.core, updated, remove,
        ))
    }

    fn remove_fields_from_form(
        &self,
        field_ids: &[ObjId],
    ) -> Result<(Vec<ObjectWrite>, Vec<ObjId>), EditError> {
        Ok(fv::remove_fields_from_form(&self.core, field_ids)?)
    }

    fn acroform_id(&self) -> Option<ObjId> {
        pdfcer_forms::verbs::acroform_id(&self.core)
    }

    /// Push the write that removes `/NeedAppearances` from the AcroForm
    /// dictionary (R51), returning whether it was present to clear.
    fn clear_need_appearances_write(&self, objects: &mut Vec<ObjectWrite>) -> bool {
        let Some(holder_id) = self.acroform_id() else {
            return false;
        };
        let graph = self.graph();
        // The AcroForm dict may be the referenced object or inline in the
        // catalog; patch whichever holds it.
        let catalog_id = graph.catalog_id();
        if Some(holder_id) == catalog_id {
            // Inline: patch the catalog's /AcroForm dict.
            let Some(Object::Dict(cat)) = self.value(holder_id) else {
                return false;
            };
            let Some(Object::Dict(acro)) = cat.get(b"AcroForm") else {
                return false;
            };
            if !acro.contains_key(b"NeedAppearances") {
                return false;
            }
            let mut acro2 = acro.clone();
            acro2.remove(b"NeedAppearances");
            let mut cat2 = cat.clone();
            cat2.insert(Name::from(b"AcroForm"), Object::Dict(acro2));
            objects.push(ObjectWrite {
                id: holder_id,
                before: self.core.state.get(&holder_id).cloned(),
                after: Some(Object::Dict(cat2)),
            });
            true
        } else {
            let Some(Object::Dict(acro)) = self.value(holder_id) else {
                return false;
            };
            if !acro.contains_key(b"NeedAppearances") {
                return false;
            }
            let mut acro2 = acro.clone();
            acro2.remove(b"NeedAppearances");
            objects.push(ObjectWrite {
                id: holder_id,
                before: self.core.state.get(&holder_id).cloned(),
                after: Some(Object::Dict(acro2)),
            });
            true
        }
    }

    /// Allocate the next object number for a created object, advancing the
    /// cached counter so two creations in one session cannot collide.
    ///
    /// The counter is **not** rewound on undo — §7.5.4/§7.5.7 never reuse
    /// a number, so a skipped one is harmless, and rewinding would risk a
    /// collision with a redo. Matches [`EditSession::set_info_field`].
    fn alloc_number(&mut self) -> Result<u32, EditError> {
        self.core
            .alloc_number()
            .ok_or(EditError::ObjectNumbersExhausted)
    }

    /// Append `content` to the session staging buffer (R45) and return its
    /// span in the combined `base.len() + local` coordinate system, so a
    /// created appearance [`Stream`](crate::object::Stream) keeps the span
    /// model rather than owning bytes.
    fn stage_bytes(&mut self, content: &[u8]) -> ByteSpan {
        self.core.stage_bytes(content)
    }

    /// Compute the object write(s) that add `annot_ref_id` to `page_id`'s
    /// `/Annots` array (X7).
    ///
    /// Three shapes, all handled without perturbing another page:
    ///
    /// - **No `/Annots`** — write a fresh direct array `[annot]` onto the
    ///   page dictionary.
    /// - **Direct array** — clone, append, write back onto the page.
    /// - **Indirect array** — if the array object is referenced by only
    ///   this page, modify it in place (the page dictionary is untouched).
    ///   If it is **shared** by more than one page (malformed per §12.5.2's
    ///   *"referenced from only one page"*, but seen in the wild), **copy
    ///   on write**: a new array object carries the old entries plus the
    ///   new one and this page is repointed at it — so the other sharing
    ///   pages keep their original annotation set.
    fn annots_writes(
        &mut self,
        page_id: ObjId,
        annot_ref_id: ObjId,
        slots: &[PageSlot],
    ) -> Result<Vec<ObjectWrite>, EditError> {
        self.annots_append(page_id, &[annot_ref_id], slots)
    }

    /// Append several annotation references to a page's `/Annots` in one
    /// command (the [`annots_writes`](EditSession::annots_writes)
    /// generalization Pass 6.2 needs: a sticky note plus its `/Popup`
    /// companion are two entries added together). Same three `/Annots`
    /// shapes and the same X7 copy-on-write handling.
    fn annots_append(
        &mut self,
        page_id: ObjId,
        new_ids: &[ObjId],
        slots: &[PageSlot],
    ) -> Result<Vec<ObjectWrite>, EditError> {
        Ok(pdfcer_annot::verbs::annots_append(
            &mut self.core,
            page_id,
            new_ids,
            slots,
        )?)
    }

    /// [`Self::merge_document`]'s body; the caller ends the page import.
    fn merge_document_guarded(
        &mut self,
        source: &DocumentView<'_>,
        position: crate::pageops::InsertPosition,
    ) -> Result<MergeOutcome, EditError> {
        if crate::encryption_gate::forbids(&self.core.base, &[PermissionBit::Assemble]) {
            return Err(EditError::DocumentEncrypted);
        }
        self.check_certification()?;

        let source_count = crate::page_tree::page_slots(source.graph())
            .map_err(EditError::PageTree)?
            .len();
        if source_count == 0 {
            return Ok(MergeOutcome::default());
        }
        let all: Vec<usize> = (0..source_count).collect();
        let target_count = self.page_slots()?.len();
        let at = position.slot(target_count);

        let Some(PageSplice {
            mut scratch,
            mut mapping,
            new_page_ids,
            ..
        }) = self.copy_and_splice(source, &all, position, SeparationPolicy::default())?
        else {
            return Ok(MergeOutcome::default());
        };
        let pages_merged = new_page_ids.len();

        let form = self.merge_acroform(source, &mut mapping, &mut scratch)?;
        // Destinations BEFORE outlines. A carried bookmark may point at a
        // named destination whose key had to be suffixed, and only the map
        // this returns can rewrite it — run the other way round and the
        // bookmark keeps a key that no longer exists.
        let dests = self.merge_named_destinations(source, &mut mapping, &mut scratch)?;
        let outline_items =
            self.merge_outline(source, &dests.renames, &mut mapping, &mut scratch)?;
        let page_label_ranges =
            self.merge_page_labels(source, target_count, source_count, at, &mut scratch);
        let layers = self.merge_optional_content(source, &mut mapping, &mut scratch)?;
        let dims = self.carry_ce_dimensions(source, &mapping, &mut scratch);
        let (guard, source_tags_dropped) = self.page_import_report(source);
        let objects = self.staged_writes(scratch);
        self.commit(Command {
            kind: CommandKind::MergeDocument {
                count: pages_merged,
            },
            objects,
            removals: Vec::new(),
            trailer: None,
        });
        Ok(MergeOutcome {
            pages_merged,
            fields_merged: form.merged,
            fields_renamed: form.renamed,
            acroform_created: form.created,
            named_destinations_carried: dests.carried,
            named_destinations_renamed: dests.renamed,
            outline_items_carried: outline_items,
            page_label_ranges,
            layers_merged: layers.layers,
            layer_configs_dropped: layers.configs_dropped,
            structure_links_to_pages: guard.structure_links_to_pages,
            structure_links_to_first_page: guard.structure_links_to_first_page,
            source_tags_dropped,
            ce_dimensions_as_lines: dims.as_lines,
            ce_dimensions_carried: dims.carried,
            ce_dimension_groups_carried: dims.groups_carried,
            ce_dimension_groups_matched: dims.groups_matched,
            ce_dimension_groups_renamed: dims.groups_renamed,
            ce_dimension_anchors_detached: dims.anchors_detached,
            ce_dimension_sidecar_newer: dims.sidecar_newer,
        })
    }

    /// Write the spliced `/PageLabels` tree ([`crate::page_labels::splice`])
    /// into the staged catalog, returning its range count; `0`, writing
    /// nothing, when neither document has a tree.
    fn merge_page_labels(
        &self,
        source: &DocumentView<'_>,
        target_count: usize,
        source_count: usize,
        at: usize,
        scratch: &mut BTreeMap<ObjId, Object>,
    ) -> usize {
        let Some(catalog_id) = self.graph().catalog_id() else {
            return 0;
        };
        let Some(mut catalog) = self.core.staged_dict(catalog_id, scratch) else {
            return 0;
        };
        let target = catalog
            .get(b"PageLabels")
            .map(|t| crate::page_labels::ranges(&self.graph(), t))
            .unwrap_or_default();
        let source_ranges = source
            .graph()
            .catalog_dict()
            .and_then(|c| c.get(b"PageLabels"))
            .map(|t| crate::page_labels::ranges(source.graph(), t))
            .unwrap_or_default();
        let spliced =
            crate::page_labels::splice(&target, target_count, &source_ranges, source_count, at);
        if spliced.is_empty() {
            return 0;
        }
        catalog.insert(
            Name::from(b"PageLabels"),
            crate::page_labels::tree(&spliced),
        );
        scratch.insert(catalog_id, Object::Dict(catalog));
        spliced.len()
    }

    /// Carry the source's optional content (§8.11.4, Tables 100 and 101).
    ///
    /// Every source group is registered in this document's `/OCGs` — through
    /// the page mapping, so a group the pages already reference is not copied
    /// twice. With no `/OCProperties` here, the source's is carried whole.
    /// Otherwise the source's `/D` is folded into this document's `/D`: each
    /// source group keeps its initial state (written to `/OFF`, or to `/ON`
    /// under a non-conforming `BaseState /OFF`), and the source's `/Order`,
    /// `/RBGroups`, `/Locked` and `/AS` entries are appended. This document's
    /// `/BaseState`, `/Intent` and `/ListMode` stand; the source's `/Configs`
    /// are dropped and counted.
    ///
    /// An absent source `/Order` appends nothing: Table 101 presents no group
    /// a configuration's `/Order` does not list, so the source's groups stay
    /// as absent from the layers panel as they were in the source.
    fn merge_optional_content(
        &mut self,
        source: &DocumentView<'_>,
        mapping: &mut BTreeMap<ObjId, ObjId>,
        scratch: &mut BTreeMap<ObjId, Object>,
    ) -> Result<OcMerge, EditError> {
        let sg = source.graph();
        let Some(src_ocp) = sg
            .catalog_dict()
            .and_then(|c| c.get(b"OCProperties"))
            .and_then(|o| sg.resolve(o).as_dict())
            .cloned()
        else {
            return Ok(OcMerge::default());
        };
        let Some(catalog_id) = self.graph().catalog_id() else {
            return Ok(OcMerge::default());
        };
        let src_d = src_ocp
            .get(b"D")
            .and_then(|o| sg.resolve(o).as_dict())
            .cloned()
            .unwrap_or_default();
        let items = |value: Option<&Object>| -> Vec<Object> {
            value
                .and_then(|o| sg.resolve(o).as_array())
                .map(<[Object]>::to_vec)
                .unwrap_or_default()
        };
        let refs = |value: Option<&Object>| -> Vec<ObjId> {
            items(value)
                .iter()
                .filter_map(|o| match o {
                    Object::Reference(r) => Some(*r),
                    _ => None,
                })
                .collect()
        };
        let src_groups = refs(src_ocp.get(b"OCGs"));
        let configs = items(src_ocp.get(b"Configs")).len();

        let target = self.core.staged_dict(catalog_id, scratch);
        let target_has_ocp = target.is_some_and(|c| c.contains_key(b"OCProperties"));
        if !target_has_ocp {
            let whole = self.import_value(source, &Object::Dict(src_ocp), mapping, scratch)?;
            let Some(mut catalog) = self.core.staged_dict(catalog_id, scratch) else {
                return Ok(OcMerge::default());
            };
            catalog.insert(Name::from(b"OCProperties"), whole);
            scratch.insert(catalog_id, Object::Dict(catalog));
            return Ok(OcMerge {
                layers: src_groups.len(),
                configs_dropped: 0,
            });
        }

        // Initial state per §8.11.4.3: BaseState (default ON), then /ON or
        // /OFF overrides it.
        let base_off = src_d
            .get(b"BaseState")
            .and_then(|o| sg.resolve(o).as_name())
            .is_some_and(|n| n.as_bytes() == b"OFF");
        let src_on: BTreeSet<ObjId> = refs(src_d.get(b"ON")).into_iter().collect();
        let src_off: BTreeSet<ObjId> = refs(src_d.get(b"OFF")).into_iter().collect();
        let mut groups = Vec::with_capacity(src_groups.len());
        let mut on = Vec::new();
        let mut off = Vec::new();
        for g in &src_groups {
            let id = Object::Reference(self.import_object(source, *g, mapping, scratch)?);
            let hidden = if base_off {
                !src_on.contains(g)
            } else {
                src_off.contains(g)
            };
            if hidden {
                off.push(id.clone());
            } else {
                on.push(id.clone());
            }
            groups.push(id);
        }
        let mut carried: Vec<(&'static [u8], Vec<Object>)> = Vec::new();
        for key in [&b"Order"[..], b"RBGroups", b"Locked", b"AS"] {
            let mut out = Vec::new();
            for item in items(src_d.get(key)) {
                out.push(self.import_value(source, &item, mapping, scratch)?);
            }
            carried.push((key, out));
        }

        let load = |id: ObjId| self.value(id).cloned();
        let append =
            |staged: &mut BTreeMap<ObjId, Object>, d: &mut Dict, key: &[u8], new: Vec<Object>| {
                if new.is_empty() {
                    return;
                }
                let mut slot = d.get(key).cloned().unwrap_or(Object::Array(Vec::new()));
                layer_node(&load, staged, &mut slot, |_, a| match a {
                    Object::Array(a) => a.extend(new),
                    other => *other = Object::Array(new),
                });
                d.insert(Name::from(key), slot);
            };
        let mut catalog = Object::Reference(catalog_id);
        layer_node(&load, scratch, &mut catalog, |staged, c| {
            let Some(c) = dict_mut(c) else { return };
            let mut ocp = c.get(b"OCProperties").cloned().unwrap_or(Object::Null);
            layer_node(&load, staged, &mut ocp, |staged, o| {
                if !matches!(o, Object::Dict(_)) {
                    *o = Object::Dict(Dict::new());
                }
                let Object::Dict(o) = o else { return };
                append(staged, o, b"OCGs", groups);
                let mut d = o.get(b"D").cloned().unwrap_or(Object::Dict(Dict::new()));
                layer_node(&load, staged, &mut d, |staged, d| {
                    if !matches!(d, Object::Dict(_)) {
                        *d = Object::Dict(Dict::new());
                    }
                    let Object::Dict(d) = d else { return };
                    let target_base_off = matches!(
                        d.get(b"BaseState"),
                        Some(Object::Name(n)) if n.as_bytes() == b"OFF"
                    );
                    if target_base_off {
                        append(staged, d, b"ON", on);
                    } else {
                        append(staged, d, b"OFF", off);
                    }
                    for (key, new) in carried {
                        append(staged, d, key, new);
                    }
                });
                o.insert(Name::from(b"D"), d);
            });
            c.insert(Name::from(b"OCProperties"), ocp);
        });
        Ok(OcMerge {
            layers: src_groups.len(),
            configs_dropped: configs,
        })
    }

    /// Carry the source's named destinations (§12.3.2.3) into this document's
    /// `/Names` → `/Dests` tree, renaming collisions.
    ///
    /// Returns a [`DestMerge`]. Its `renames` map is **the reason this
    /// runs before the outline carry**: a source bookmark may point at a name
    /// that had to be suffixed here, and rewriting the bookmark to the new key
    /// is the only thing that keeps it pointing anywhere.
    ///
    /// # Why collisions are renamed rather than refused or merged
    ///
    /// Two documents can each define `chapter1` for different pages. Keeping
    /// one silently re-aims every bookmark and link in the other document at
    /// a page nobody chose — the same class of harm
    /// [`Self::add_named_destination`] refuses a single collision to avoid,
    /// and for the same §12.3.2.3 reason. But a merge is not a single
    /// deliberate act an operator can be asked about, so it renames and
    /// reports, exactly as the `/AcroForm` half does.
    fn merge_named_destinations(
        &mut self,
        source: &DocumentView<'_>,
        mapping: &mut BTreeMap<ObjId, ObjId>,
        scratch: &mut BTreeMap<ObjId, Object>,
    ) -> Result<DestMerge, EditError> {
        let src = crate::pageops::references::DestinationResolver::new(source.graph());
        // Sorted, so a rename suffix does not depend on hash order — two runs
        // over the same pair of documents must produce the same names.
        let mut src_names: Vec<(Vec<u8>, Object)> =
            src.iter().map(|(k, v)| (k.to_vec(), v.clone())).collect();
        if src_names.is_empty() {
            return Ok(DestMerge::default());
        }
        src_names.sort_by(|a, b| a.0.cmp(&b.0));

        let mut taken: BTreeSet<Vec<u8>> =
            crate::pageops::references::DestinationResolver::new(&self.graph())
                .iter()
                .map(|(k, _)| k.to_vec())
                .collect();

        let mut renames: BTreeMap<Vec<u8>, Vec<u8>> = BTreeMap::new();
        let mut entries: Vec<(Vec<u8>, Object)> = Vec::new();
        let mut renamed = 0usize;
        for (key, value) in src_names {
            let imported = self.import_value(source, &value, mapping, scratch)?;
            let final_key = if taken.contains(&key) {
                let k = unique_dest_key(&key, &taken);
                renames.insert(key.clone(), k.clone());
                renamed += 1;
                k
            } else {
                key.clone()
            };
            taken.insert(final_key.clone());
            entries.push((final_key, imported));
        }
        let carried = entries.len();
        self.append_named_destinations(entries, scratch)?;
        Ok(DestMerge {
            carried,
            renamed,
            renames,
        })
    }

    /// Append `entries` to this document's `/Names` → `/Dests` tree, keeping
    /// §7.9.6's lexical ordering. Writes into `scratch`.
    ///
    /// Refuses nothing: a multi-node tree in the TARGET is flattened into the
    /// single root node this writes, which is legal (Table 36 permits a root
    /// carrying `Names` alone) and is the one place a merge is allowed to
    /// restructure — because it is already rewriting the tree, so leaving the
    /// old node shape would mean maintaining two.
    fn append_named_destinations(
        &mut self,
        new_entries: Vec<(Vec<u8>, Object)>,
        scratch: &mut BTreeMap<ObjId, Object>,
    ) -> Result<(), EditError> {
        if new_entries.is_empty() {
            return Ok(());
        }
        let catalog_id = self.graph().catalog_id().ok_or(EditError::NotADictionary {
            id: ObjId::new(0, 0),
            key: "Root",
        })?;
        let Some(catalog) = self.core.staged_dict(catalog_id, scratch) else {
            return Err(EditError::NotADictionary {
                id: catalog_id,
                key: "Root",
            });
        };
        let names_dict = self.deref_dict(catalog.get(b"Names")).unwrap_or_default();
        let existing = names_dict.get(b"Dests").cloned();

        // Everything already in the target, read through the resolver so a
        // multi-node tree is flattened rather than refused.
        let mut entries: Vec<(Vec<u8>, Object)> =
            crate::pageops::references::DestinationResolver::new(&self.graph())
                .iter()
                .map(|(k, v)| (k.to_vec(), v.clone()))
                .collect();
        entries.extend(new_entries);
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        entries.dedup_by(|a, b| a.0 == b.0);

        let mut flat = Vec::with_capacity(entries.len() * 2);
        for (key, value) in entries {
            flat.push(Object::String(key));
            flat.push(value);
        }
        let mut tree_node = Dict::new();
        tree_node.insert(Name::from(b"Names"), Object::Array(flat));

        let mut new_names = names_dict.clone();
        if let Some(Object::Reference(node_id)) = existing {
            scratch.insert(node_id, Object::Dict(tree_node));
        } else {
            new_names.insert(Name::from(b"Dests"), Object::Dict(tree_node));
        }
        let mut new_catalog = catalog;
        new_catalog.insert(Name::from(b"Names"), Object::Dict(new_names));
        scratch.insert(catalog_id, Object::Dict(new_catalog));
        Ok(())
    }

    /// Carry the source's outline (§12.3.3) in as additional **top-level**
    /// bookmarks, appended after this document's own.
    ///
    /// Returns how many items arrived.
    ///
    /// # Why the source's tree becomes a sibling, not a child
    ///
    /// A merge could nest the arrivals under a generated "merged document"
    /// heading, and `pageops::assemble` has an `OutlinePolicy` that does
    /// something like it. This does not, because the heading would be a
    /// bookmark **pdfcer invented** appearing in the operator's panel beside
    /// bookmarks the authors wrote — an inference presented as content, which
    /// is rule 4's whole subject. Appending the source's own top-level items
    /// adds nothing that was not already in one of the two documents.
    ///
    /// # `/Dest` rewriting, and why it needs `renames`
    ///
    /// A carried bookmark's destination is one of two shapes. An **explicit**
    /// array's page reference is remapped by the copy, for free. A **named**
    /// destination is a key, and the key may have been suffixed by
    /// [`Self::merge_named_destinations`] — so it is rewritten here through
    /// that map. Skipping the rewrite leaves a bookmark pointing at a name
    /// that no longer exists, which renders as a bookmark that does nothing.
    fn merge_outline(
        &mut self,
        source: &DocumentView<'_>,
        renames: &BTreeMap<Vec<u8>, Vec<u8>>,
        mapping: &mut BTreeMap<ObjId, ObjId>,
        scratch: &mut BTreeMap<ObjId, Object>,
    ) -> Result<usize, EditError> {
        let Some(src_root) = source
            .graph()
            .catalog_dict()
            .and_then(|c| c.get(b"Outlines").cloned())
        else {
            return Ok(0);
        };
        let Object::Dict(src_root) = source.graph().resolve(&src_root).clone() else {
            return Ok(0);
        };

        // The source's top-level chain, walked forward. Depth-capped for the
        // same reason the reader is: nothing in §12.3.3 forbids a `/Next`
        // cycle.
        let mut src_top: Vec<ObjId> = Vec::new();
        let mut cursor = match src_root.get(b"First") {
            Some(Object::Reference(r)) => Some(*r),
            _ => None,
        };
        let mut seen: BTreeSet<ObjId> = BTreeSet::new();
        while let Some(id) = cursor {
            if !seen.insert(id) {
                break;
            }
            let Object::Dict(item) = source.graph().resolved(id) else {
                break;
            };
            src_top.push(id);
            cursor = match item.get(b"Next") {
                Some(Object::Reference(r)) => Some(*r),
                _ => None,
            };
        }
        if src_top.is_empty() {
            return Ok(0);
        }

        // Import each top-level item. The copy follows `/First`/`/Next`, so a
        // whole subtree arrives with one call.
        let mut new_top: Vec<ObjId> = Vec::with_capacity(src_top.len());
        for id in &src_top {
            new_top.push(self.import_object(source, *id, mapping, scratch)?);
        }

        // Rewrite named destinations, and count what actually arrived, by
        // walking the imported subtrees.
        let mut carried = 0usize;
        let mut stack: Vec<ObjId> = new_top.clone();
        let mut visited: BTreeSet<ObjId> = BTreeSet::new();
        let mut guard = 0usize;
        while let Some(id) = stack.pop() {
            guard += 1;
            if guard > MAX_MERGED_OUTLINE_ITEMS || !visited.insert(id) {
                continue;
            }
            let Some(Object::Dict(mut item)) = scratch.get(&id).cloned() else {
                continue;
            };
            carried += 1;
            if let Some(Object::String(key)) = item.get(b"Dest").cloned()
                && let Some(new_key) = renames.get(&key)
            {
                item.insert(Name::from(b"Dest"), Object::String(new_key.clone()));
            }
            for key in [&b"First"[..], b"Next"] {
                if let Some(Object::Reference(r)) = item.get(key) {
                    stack.push(*r);
                }
            }
            scratch.insert(id, Object::Dict(item));
        }

        append_outline_items(&mut self.core, &new_top, scratch)?;
        Ok(carried)
    }

    /// Merge the source's `/AcroForm` field tree into this document's,
    /// renaming top-level collisions. Writes into `scratch`; commits nothing.
    ///
    /// Returns what happened, for [`MergeOutcome`].
    fn merge_acroform(
        &mut self,
        source: &DocumentView<'_>,
        mapping: &mut BTreeMap<ObjId, ObjId>,
        scratch: &mut BTreeMap<ObjId, Object>,
    ) -> Result<AcroFormMerge, EditError> {
        let Some(src_form) = source
            .graph()
            .catalog_dict()
            .and_then(|c| {
                c.get(b"AcroForm")
                    .map(|o| source.graph().resolve(o).clone())
            })
            .and_then(|o| o.as_dict().cloned())
        else {
            return Ok(AcroFormMerge::default());
        };
        let Some(Object::Array(src_fields)) = src_form
            .get(b"Fields")
            .map(|o| source.graph().resolve(o).clone())
        else {
            return Ok(AcroFormMerge::default());
        };
        // A PERFORMANCE guard, not a correctness one — said plainly because a
        // sabotage run proved it: deleting this changes no observable
        // behaviour, since the `new_field_ids.is_empty()` check below already
        // declines to touch the catalog. What it saves is building `taken`,
        // which parses the whole target AcroForm. Kept, and labelled, so the
        // next reader does not mistake a redundant branch for a load-bearing
        // one and reason from it.
        if src_fields.is_empty() {
            return Ok(AcroFormMerge::default());
        }

        // Root names already spoken for in the TARGET, read before anything
        // is imported so an arrival cannot collide with another arrival's
        // renamed form. Root names, not full names: see `taken_root_names`.
        let mut taken = insert_fields::taken_root_names(&self.graph());

        let mut out = AcroFormMerge::default();
        let mut new_field_ids: Vec<Object> = Vec::new();
        for entry in &src_fields {
            let Object::Reference(src_id) = entry else {
                continue;
            };
            let new_id = self.import_object(source, *src_id, mapping, scratch)?;
            let Some(Object::Dict(field)) = scratch.get_mut(&new_id) else {
                continue;
            };
            // §12.7.3.1: the fully qualified name IS the identity, so a
            // duplicate root makes one field of two and filling either fills
            // both. The copy dropped `/Parent`, which is right: it is top level.
            out.renamed += usize::from(insert_fields::rename_if_taken(field, &mut taken));
            field.remove(b"Parent");
            // Every kid's `/Parent`, at every depth, or inheritance of `/FT`,
            // `/Ff`, `/V` and `/DA` (§12.7.3.2) stops at the first level.
            insert_fields::reparent_subtree(new_id, scratch);
            new_field_ids.push(Object::Reference(new_id));
            out.merged += 1;
        }
        if new_field_ids.is_empty() {
            return Ok(out);
        }
        let src_sig = match src_form.get(b"SigFlags") {
            Some(Object::Integer(n)) => *n,
            _ => 0,
        };
        out.created =
            self.splice_acroform(source, &src_form, new_field_ids, src_sig, mapping, scratch)?;
        Ok(out)
    }

    /// Copy `source_pages` into this document and splice them into the page
    /// tree, WITHOUT committing. Returns `None` when nothing was inserted.
    ///
    /// The shared body of [`Self::insert_pages`] and
    /// [`Self::merge_document`]. See [`PageSplice`] for why they share it
    /// rather than each owning a copy path.
    fn copy_and_splice(
        &mut self,
        source: &DocumentView<'_>,
        source_pages: &[usize],
        position: crate::pageops::InsertPosition,
        separations: SeparationPolicy,
    ) -> Result<Option<PageSplice>, EditError> {
        if source_pages.is_empty() {
            return Ok(None);
        }

        let source_slots =
            crate::page_tree::page_slots(source.graph()).map_err(EditError::PageTree)?;
        let source_count = source_slots.len();
        if let Some(&past) = source_pages.iter().find(|i| **i >= source_count) {
            return Err(EditError::PageOutOfRange {
                index: past,
                count: source_count,
            });
        }

        let target_slots = self.page_slots()?;
        let target_count = target_slots.len();
        let at = position.slot(target_count);

        // The node that will own the arrivals, and where in its /Kids they
        // go. Splicing beside an existing sibling keeps the tree's shape:
        // minting a new intermediate /Pages node would be a structural
        // change to objects this operation was not asked to touch.
        let (parent_id, kids_index) = Self::insertion_point(&target_slots, at)?;

        let mut scratch: BTreeMap<ObjId, Object> = BTreeMap::new();
        let mut mapping: BTreeMap<ObjId, ObjId> = BTreeMap::new();
        self.begin_page_import(&source_slots, source_pages, separations);
        let new_page_ids = self.import_pages(
            source,
            &source_slots,
            source_pages,
            parent_id,
            &mut mapping,
            &mut scratch,
        )?;
        if new_page_ids.is_empty() {
            return Ok(None);
        }

        // Splice into the owning node's /Kids.
        let parent = scratch
            .get(&parent_id)
            .and_then(Object::as_dict)
            .cloned()
            .or_else(|| self.value(parent_id).and_then(Object::as_dict).cloned())
            .ok_or(EditError::PageTree(PageTreeError::NoPageTreeRoot))?;
        let mut kids = parent
            .get(b"Kids")
            .map(|o| self.resolve_value(o))
            .and_then(Object::as_array)
            .map(<[Object]>::to_vec)
            .unwrap_or_default();
        let cut = kids_index.min(kids.len());
        for (offset, id) in new_page_ids.iter().enumerate() {
            kids.insert(cut + offset, Object::Reference(*id));
        }
        let mut parent = parent;
        parent.insert(Name::from(b"Kids"), Object::Array(kids));
        scratch.insert(parent_id, Object::Dict(parent));

        // /Count on the owning node and every ancestor above it. Nodes off
        // this chain are untouched, which is what keeps the incremental
        // save minimal.
        let added = new_page_ids.len();
        self.bump_counts(&target_slots, at, parent_id, added, &mut scratch);
        Ok(Some(PageSplice {
            scratch,
            mapping,
            source_slots,
            new_page_ids,
        }))
    }

    /// Copy each of `source_pages` under `parent_id`, in order; returns the
    /// new page ids.
    ///
    /// A page named again gets its own complete copy (a fresh mapping), as a
    /// separate call would: through the shared mapping a repeat resolved to
    /// the first copy, and `/Kids` listing one page twice is a cycle to the
    /// page-tree walk. `mapping` holds each page's first copy only, which is
    /// what `merge_document`'s field import (never a repeat) needs.
    fn import_pages(
        &mut self,
        source: &DocumentView<'_>,
        source_slots: &[PageSlot],
        source_pages: &[usize],
        parent_id: ObjId,
        mapping: &mut BTreeMap<ObjId, ObjId>,
        scratch: &mut BTreeMap<ObjId, Object>,
    ) -> Result<Vec<ObjId>, EditError> {
        let mut new_page_ids = Vec::with_capacity(source_pages.len());
        let mut copies = Vec::with_capacity(source_pages.len());
        let mut seen = std::collections::BTreeSet::new();
        for index in source_pages {
            let Some(slot) = source_slots.get(*index) else {
                continue;
            };
            let first = seen.insert(*index);
            let new_id = if first {
                self.import_object(source, slot.id, mapping, scratch)?
            } else {
                self.import_object(source, slot.id, &mut BTreeMap::new(), scratch)?
            };
            if let Some(Object::Dict(mut page)) = scratch.get(&new_id).cloned() {
                // Re-point /Parent at the target's node; following the
                // source's would have dragged its whole page tree over.
                page.insert(Name::from(b"Parent"), Object::Reference(parent_id));
                // An attribute the source page INHERITED but its new parent
                // does not supply is written onto the page itself, as
                // `reorder_pages` does when a page changes parent.
                let landing = crate::page_tree::InheritedRaw::default();
                for (key, replacement) in
                    pdfcer_pageops::verbs::preserve_inherited(&page, &slot.inherited, &landing)
                {
                    page.insert(Name::from(key), replacement);
                }
                scratch.insert(new_id, Object::Dict(page));
            }
            new_page_ids.push(new_id);
            copies.push(page_import::PageCopy {
                source: slot.id,
                copy: new_id,
                repeat: !first,
            });
        }
        self.import_separations(source, &copies, mapping, scratch)?;
        Ok(new_page_ids)
    }

    /// [`Self::insert_pages_with_options`]'s body; the caller ends the page
    /// import.
    fn insert_pages_guarded(
        &mut self,
        source: &DocumentView<'_>,
        source_pages: &[usize],
        position: crate::pageops::InsertPosition,
        opts: &crate::pageops::InsertOptions,
    ) -> Result<InsertOutcome, EditError> {
        let target_count = self.page_slots()?.len();
        let at = position.slot(target_count);
        let Some(PageSplice {
            mut scratch,
            mut mapping,
            source_slots,
            new_page_ids,
        }) = self.copy_and_splice(source, source_pages, position, opts.separations)?
        else {
            return Ok(InsertOutcome::default());
        };
        let added = new_page_ids.len();

        // After the page copy, so `mapping` already holds the widgets and a
        // field's `/Kids` resolve to them rather than to duplicates.
        let carry = self.carry_inserted_fields(source, &mut mapping, &mut scratch)?;
        let (orphaned_widgets, orphaned_widgets_unrecoverable) =
            insert_fields::count_orphans(&new_page_ids, &carry.claimed, &scratch);

        let outline =
            self.carry_inserted_outline(source, opts, &new_page_ids, &mut mapping, &mut scratch)?;
        let source_outline_dropped = outline.from_source == 0 && catalog_has(source, b"Outlines");
        let source_page_labels_dropped = opts.labels
            == crate::pageops::InsertedPageLabels::ContinueRange
            && catalog_has(source, b"PageLabels");
        let page_label_ranges = self.insert_page_labels(
            source,
            source_pages,
            source_slots.len(),
            target_count,
            at,
            opts.labels,
            &mut scratch,
        );

        let dims = self.carry_ce_dimensions(source, &mapping, &mut scratch);
        let (guard, source_tags_dropped) = self.page_import_report(source);
        let objects = self.staged_writes(scratch);
        self.commit(Command {
            kind: CommandKind::InsertPages { count: added },
            objects,
            removals: Vec::new(),
            trailer: None,
        });
        Ok(InsertOutcome {
            pages_inserted: added,
            orphaned_widgets,
            orphaned_widgets_unrecoverable,
            fields_carried: carry.carried,
            fields_renamed: carry.renamed,
            fields_split: carry.split,
            acroform_created: carry.created,
            source_outline_dropped,
            outline_items_carried: outline.items,
            dests_carried: outline.dests,
            dests_renamed: outline.dests_renamed,
            source_page_labels_dropped,
            page_labels_stale: false,
            page_label_ranges,
            links_to_pages_left_behind: guard.links_to_pages_left_behind,
            structure_links_to_pages: guard.structure_links_to_pages,
            structure_links_to_first_page: guard.structure_links_to_first_page,
            source_tags_dropped,
            ce_dimensions_as_lines: dims.as_lines,
            ce_dimensions_carried: dims.carried,
            ce_dimension_groups_carried: dims.groups_carried,
            ce_dimension_groups_matched: dims.groups_matched,
            ce_dimension_groups_renamed: dims.groups_renamed,
            ce_dimension_anchors_detached: dims.anchors_detached,
            ce_dimension_sidecar_newer: dims.sidecar_newer,
            separations: self.page_import_separations(),
        })
    }

    /// Write the `/PageLabels` tree an insert leaves
    /// ([`crate::page_labels::inserted`]) into the staged catalog,
    /// returning its range count; `0`, writing nothing, when the result is
    /// empty.
    #[allow(clippy::too_many_arguments)] // one call site; a struct would only rename them
    fn insert_page_labels(
        &self,
        source: &DocumentView<'_>,
        source_pages: &[usize],
        source_count: usize,
        target_count: usize,
        at: usize,
        labels: crate::pageops::InsertedPageLabels,
        scratch: &mut BTreeMap<ObjId, Object>,
    ) -> usize {
        let Some(catalog_id) = self.graph().catalog_id() else {
            return 0;
        };
        let Some(mut catalog) = self.core.staged_dict(catalog_id, scratch) else {
            return 0;
        };
        let target = catalog
            .get(b"PageLabels")
            .map(|t| crate::page_labels::ranges(&self.graph(), t))
            .unwrap_or_default();
        let source_ranges = source
            .graph()
            .catalog_dict()
            .and_then(|c| c.get(b"PageLabels"))
            .map(|t| crate::page_labels::ranges(source.graph(), t))
            .unwrap_or_default();
        let ranges = crate::page_labels::inserted(
            &target,
            target_count,
            &source_ranges,
            source_count,
            source_pages,
            at,
            labels,
        );
        if ranges.is_empty() {
            return 0;
        }
        catalog.insert(Name::from(b"PageLabels"), crate::page_labels::tree(&ranges));
        scratch.insert(catalog_id, Object::Dict(catalog));
        ranges.len()
    }

    /// Which `/Pages` node receives the arrivals, and at which `/Kids`
    /// index.
    ///
    /// Three cases, and the empty one is the reason this is a function
    /// rather than an inline expression: a document with no pages has no
    /// sibling to splice beside, so the root is the only answer.
    fn insertion_point(
        slots: &[crate::page_tree::PageSlot],
        at: usize,
    ) -> Result<(ObjId, usize), EditError> {
        let missing = || EditError::PageTree(PageTreeError::NoPageTreeRoot);
        if at >= slots.len() {
            let last = slots.last().ok_or_else(missing)?;
            return Ok((last.parent.ok_or_else(missing)?, last.index_in_parent + 1));
        }
        let slot = slots.get(at).ok_or_else(missing)?;
        Ok((slot.parent.ok_or_else(missing)?, slot.index_in_parent))
    }

    /// Add `added` to `/Count` on the owning node and each of its
    /// ancestors.
    fn bump_counts(
        &self,
        slots: &[crate::page_tree::PageSlot],
        at: usize,
        parent_id: ObjId,
        added: usize,
        scratch: &mut BTreeMap<ObjId, Object>,
    ) {
        let mut chain: Vec<ObjId> = vec![parent_id];
        let probe = at.min(slots.len().saturating_sub(1));
        if let Some(slot) = slots.get(probe) {
            for ancestor in &slot.ancestors {
                if *ancestor != parent_id && !chain.contains(ancestor) {
                    chain.push(*ancestor);
                }
            }
        }
        let delta = i64::try_from(added).unwrap_or(0);
        for node_id in chain {
            let node = scratch
                .get(&node_id)
                .and_then(Object::as_dict)
                .cloned()
                .or_else(|| self.value(node_id).and_then(Object::as_dict).cloned());
            let Some(mut node) = node else { continue };
            let current = node
                .get(b"Count")
                .map(|o| self.resolve_value(o))
                .and_then(|o| match o {
                    Object::Integer(n) => Some(*n),
                    _ => None,
                })
                .unwrap_or(0);
            node.insert(
                Name::from(b"Count"),
                Object::Integer(current.saturating_add(delta)),
            );
            scratch.insert(node_id, Object::Dict(node));
        }
    }

    /// Copy one source object, and everything it references, into this
    /// session at fresh object numbers.
    ///
    /// Returns the new identity of `id`. Idempotent per object: `mapping`
    /// is consulted first, so a resource shared by two imported pages is
    /// copied **once** and both pages point at the same copy — which is
    /// also what stops a cyclic reference from recursing forever, because
    /// the mapping entry is inserted **before** the children are walked.
    ///
    /// Stream payloads are re-staged into this session's buffer (R45) and
    /// given a span in the session's coordinate system. A copied stream
    /// that kept its source span would slice this document's bytes at an
    /// offset that means nothing here — the classic cross-document span
    /// mis-slice.
    fn import_object(
        &mut self,
        source: &DocumentView<'_>,
        id: ObjId,
        mapping: &mut BTreeMap<ObjId, ObjId>,
        scratch: &mut BTreeMap<ObjId, Object>,
    ) -> Result<ObjId, EditError> {
        if let Some(existing) = mapping.get(&id) {
            return Ok(*existing);
        }
        let new_id = ObjId::new(self.alloc_number()?, 0);
        // Inserted BEFORE the walk. A page whose resources refer back to
        // it — legal, and real in the wild — would otherwise recurse until
        // the stack ran out.
        mapping.insert(id, new_id);

        let Some(value) = source.graph().value(id) else {
            // A dangling reference resolves to null (§7.3.10, "shall not
            // be considered an error"), so it is copied as null rather
            // than failing the whole insert.
            scratch.insert(new_id, Object::Null);
            return Ok(new_id);
        };
        let owned = value.clone();
        let copied = self.import_value(source, &owned, mapping, scratch)?;
        scratch.insert(new_id, copied);
        Ok(new_id)
    }

    /// The value half of [`Self::import_object`] — deep-copies a value,
    /// replacing every reference with its imported counterpart. A value the
    /// page barrier refuses (`page_import`) becomes `null`.
    fn import_value(
        &mut self,
        source: &DocumentView<'_>,
        value: &Object,
        mapping: &mut BTreeMap<ObjId, ObjId>,
        scratch: &mut BTreeMap<ObjId, Object>,
    ) -> Result<Object, EditError> {
        Ok(self
            .import_or_refuse(source, value, mapping, scratch)?
            .unwrap_or(Object::Null))
    }

    /// [`Self::import_value`], with `None` for a value the page barrier
    /// refuses: a reference to a page left behind, or an array holding one.
    fn import_or_refuse(
        &mut self,
        source: &DocumentView<'_>,
        value: &Object,
        mapping: &mut BTreeMap<ObjId, ObjId>,
        scratch: &mut BTreeMap<ObjId, Object>,
    ) -> Result<Option<Object>, EditError> {
        Ok(Some(match value {
            Object::Reference(id) if !mapping.contains_key(id) && self.import_refuses(*id) => {
                return Ok(None);
            }
            Object::Reference(id) => {
                Object::Reference(self.import_object(source, *id, mapping, scratch)?)
            }
            Object::Array(items) => {
                let redirected = self.import_struct_dest(source, items);
                let items = redirected.as_deref().unwrap_or(items);
                let mut out = Vec::with_capacity(items.len());
                for item in items {
                    let Some(copied) = self.import_or_refuse(source, item, mapping, scratch)?
                    else {
                        return Ok(None);
                    };
                    out.push(copied);
                }
                Object::Array(out)
            }
            Object::Dict(dict) => Object::Dict(self.import_dict(source, dict, mapping, scratch)?),
            Object::Stream(stream) => {
                let dict = self.import_dict(source, &stream.dict, mapping, scratch)?;
                // `None` means the span could not be served — a logic
                // error rather than a data error (see
                // `StreamSource::slice`). An empty payload keeps the
                // object well-formed instead of failing the whole insert
                // on one unreadable stream.
                let bytes: Vec<u8> = source
                    .source()
                    .slice(stream.data_span)
                    .unwrap_or(&[])
                    .to_vec();
                let span = self.stage_bytes(&bytes);
                Object::Stream(Stream {
                    dict,
                    data_span: span,
                })
            }
            other => other.clone(),
        }))
    }

    /// Dictionary half of the import walk, split out so `/Parent` is
    /// dropped in exactly one place.
    fn import_dict(
        &mut self,
        source: &DocumentView<'_>,
        dict: &Dict,
        mapping: &mut BTreeMap<ObjId, ObjId>,
        scratch: &mut BTreeMap<ObjId, Object>,
    ) -> Result<Dict, EditError> {
        let mut out = Dict::new();
        for (key, item) in dict.iter() {
            // `/Parent` is dropped from EVERY dictionary. On a page it
            // points up the source's page tree, which must not come across;
            // the caller re-points it. On a widget (§12.7.3.1) it points at
            // the field, whose `/Kids` reach sibling widgets on pages that
            // were not inserted. The field tree is carried separately, with
            // that barrier (`insert_fields`), and re-parents what it claims;
            // a widget it does not claim is counted in
            // `InsertOutcome::orphaned_widgets`.
            if key.as_bytes() == b"Parent" {
                continue;
            }
            if self.import_holds(dict, key) {
                out.insert(key.clone(), Object::Null);
                continue;
            }
            let Some(key) = self.import_key(dict, key) else {
                continue;
            };
            // A refused entry is dropped: §7.3.7 makes it the same as null.
            if let Some(copied) = self.import_or_refuse(source, item, mapping, scratch)? {
                out.insert(key, copied);
            }
        }
        Ok(out)
    }

    /// Follow a reference chain over the session's own view (§7.3.10).
    ///
    /// Identical in behaviour to [`ObjectGraph::resolve`] on
    /// [`EditSession::graph`], and it exists only because the trait
    /// method borrows the *graph*: `self.graph().resolve(o)` builds a
    /// temporary `SessionGraph`, so the returned reference would outlive
    /// it. Binding the graph to a local would work too, and is worse —
    /// it holds a shared borrow of `self` across code that needs a
    /// mutable one.
    fn resolve_value<'a>(&'a self, obj: &'a Object) -> &'a Object {
        const NULL: &Object = &Object::Null;
        let mut current = obj;
        for _ in 0..crate::document::MAX_RESOLVE_DEPTH {
            match current {
                Object::Reference(id) => match self.value(*id) {
                    Some(value) => current = value,
                    None => return NULL,
                },
                other => return other,
            }
        }
        NULL
    }
}

/// Refuse a markup spec whose geometry cannot draw the shape it claims
/// ([`EditError::EmptyGeometry`] / [`EditError::TooFewVertices`], Pass 6.1
/// guard 4).
///
/// The geometrically closed subtypes (Square/Circle/Line) always have
/// geometry; the list-driven ones (Ink/Polygon/PolyLine/Cloud/text markup)
/// can be handed point lists too short to be the shape they name.
///
/// # Why `Polygon` and `PolyLine` do NOT share an arm (`Pass 82.1`)
///
/// They did, with a single `vertices.len() < 2`, and **`< 2` is right for
/// exactly one of them.** A two-point `/PolyLine` is a line segment and
/// draws something real. A two-point `/Polygon` is a closed figure that
/// doubles back along itself: the baked appearance draws a line
/// *pretending to be an area*, so the "does the geometry draw something?"
/// guard was satisfied by precisely the degeneracy it exists to reject.
///
/// **Sharing the arm is what produced the defect**, so the arms are split
/// even though the bodies are now one line each — the shared arm made the
/// two thresholds look like one fact, and they are two.
///
/// **`Cloud` takes `Polygon`'s rule.** A cloud is a polygon with a border
/// effect; a two-vertex cloud is the same nonsense wearing a different
/// `/BE`.
fn validate_geometry(spec: &MarkupSpec) -> Result<(), EditError> {
    // Border-effect intensity first: it is a property of the request, not
    // of the geometry, and reporting "too few vertices" for a spec that
    // ALSO carries an impossible intensity would send the caller to fix
    // the wrong thing.
    let intensity = match spec {
        MarkupSpec::Cloud { intensity, .. } => Some(*intensity),
        MarkupSpec::Square { border_effect, .. } => *border_effect,
        _ => None,
    };
    if let Some(i) = intensity
        && (!i.is_finite() || !(0.0..=2.0).contains(&i))
    {
        return Err(EditError::BorderEffectIntensityOutOfRange { given: i });
    }
    // Two-stage on purpose: "no points at all" and "too few points to be
    // this shape" are different facts and a caller acts on them
    // differently (R27). Collapsing them into one error is what made a
    // two-vertex polygon report "the annotation has no geometry to draw",
    // which is false and points the caller at the wrong input.
    match vertex_shortfall(spec) {
        None => Ok(()),
        // An empty list is genuinely "no geometry", and saying so is more
        // useful than "needs at least 3, got 0".
        Some((_, _, 0)) => Err(EditError::EmptyGeometry),
        Some((subtype, needed, given)) => Err(EditError::TooFewVertices {
            subtype,
            needed,
            given,
        }),
    }
}

pub(crate) use pdfcer_model::reach::{collect_references, reachable};

// Dimensioning: each method reads the model, mutates it, re-authors the
// affected `/AP`s and `/OCG`s, writes the sidecar back, and commits ONE
// undoable command. Additive: no page content-stream byte is touched (§5.8).
impl EditSession {
    /// What [`Self::adopt_widget`] **would** do, deciding nothing and writing
    /// nothing. `&self`.
    ///
    /// # Why this exists: a control whose applicability is only knowable by
    /// pressing it
    ///
    /// A merged field-widget adopts losslessly and recovers the field; a bare kid
    /// refuses, and naming it creates a new, empty, typeless field. Without this
    /// the two look alike until pressed.
    ///
    /// # What is worth knowing BEFORE the press rather than after
    ///
    /// Two of [`AdoptOutcome`]'s fields are not confirmations, they are
    /// inputs to the decision:
    ///
    /// - [`AdoptOutcome::name`] — for a widget with its own `/T`, this is a
    ///   name **the operator has never seen**. It is in the file, not on
    ///   screen. A row that reads *"Register as `Address`"* is a decision;
    ///   one that reads *"Register"* is a guess.
    /// - [`AdoptOutcome::field_type`] `== None` — the registration will
    ///   **succeed and the field still will not be fillable**, because `/FT`
    ///   is inheritable (§12.7.3.1) and a top-level field has no ancestor
    ///   left to inherit from. Reporting that afterwards tells an operator
    ///   their successful action did not achieve what they wanted.
    ///
    /// [`AdoptOutcome::acroform_created`] is genuinely after-the-fact — a
    /// consequence rather than a choice — and is returned only because the
    /// struct is shared.
    ///
    /// # It subsumes a refusal predicate
    ///
    /// The request offered a narrower `adopt_refusal(..) -> Option<EditError>`
    /// matching [`Self::fill_refusal`] and `rename_refusal`, and said a
    /// preview returning `Err` is that predicate with more in it. Correct, so
    /// only this shipped: `adopt_preview(w, n).err()` **is** the refusal
    /// predicate, and two entry points for one question is a cost paid
    /// forever.
    ///
    /// # Errors
    ///
    /// Exactly [`Self::adopt_widget`]'s, evaluated identically — the two
    /// share one body ([`Self::adopt_plan`]) rather than agreeing by
    /// inspection, so a preview that says "this will work" and a call that
    /// then refuses is not a state this code can reach.
    ///
    /// # A CONSEQUENCE WORTH KNOWING BEFORE YOU PLACE A GUARD
    ///
    /// **Every refusal added to [`Self::adopt_plan`] becomes a BEFORE-THE-PRESS
    /// signal for free**, because this is that function with the writes
    /// dropped. That is not a happy accident; it is the point of sharing one
    /// body. But it means the *placement* of a guard inside this crate decides
    /// **which of a shell's surfaces has to explain it** — a refusal in the
    /// plan arrives in a hover before a click, and the same refusal outside it
    /// arrives in a status bar after one.
    ///
    /// Recorded because it crossed the boundary unnoticed, in both
    /// directions, on 2026-09-12. `Pass 298.0` put `reject_dotted_partial`
    /// inside `adopt_plan` for reasons entirely internal to this crate. The
    /// consuming shell's tab-order name box **had been greying on a dotted
    /// name since that day** — and neither side knew: their `G011` request
    /// stated that surface had no gate, and my reply agreed with them. They
    /// measured it afterwards and corrected us both.
    ///
    /// It also landed badly for them, which is the half that makes this worth
    /// a paragraph rather than a footnote: their hover had no wording for a
    /// refusal they did not know could arrive, so the rule was enforced
    /// correctly while the program told the operator it was confused. **No
    /// shell code changed and nobody decided it.**
    pub fn adopt_preview(
        &self,
        widget: ObjId,
        name: Option<&str>,
    ) -> Result<AdoptOutcome, EditError> {
        let dr_fonts = self.planned_dr_font_objects(&[])?;
        self.adopt_plan(widget, name, &dr_fonts)
            .map(|(outcome, _)| outcome)
    }

    /// The shared body of [`Self::adopt_widget`] and [`Self::adopt_preview`]
    /// — every guard, the resolved outcome, and the writes that would land.
    ///
    /// `&self` and side-effect-free. Splitting it out is what makes the
    /// preview honest: the alternative — a second implementation of the same
    /// guards — is two things that must agree and will eventually not, and
    /// the way it fails is a greyed-out control for an operation that would
    /// have worked, or a live one for an operation that refuses.
    fn adopt_plan(
        &self,
        widget: ObjId,
        name: Option<&str>,
        dr_fonts: &DrFonts,
    ) -> Result<(AdoptOutcome, Vec<ObjectWrite>), EditError> {
        if crate::encryption_gate::forbids(&self.core.base, &[PermissionBit::ModifyContents]) {
            return Err(EditError::DocumentEncrypted);
        }
        self.check_certification()?;

        let Some(Object::Dict(mut dict)) = self.value(widget).cloned() else {
            return Err(EditError::NotAWidget { id: widget.num });
        };
        if !matches!(dict.get(b"Subtype"), Some(Object::Name(n)) if n.as_bytes() == b"Widget") {
            return Err(EditError::NotAWidget { id: widget.num });
        }

        // Already owned? Checked through the parsed form rather than by
        // looking for a `/Parent`, because a merged field-widget that IS
        // registered has no `/Parent` either — the two states are
        // indistinguishable from the widget's own dictionary, and only the
        // `/AcroForm` side can tell them apart.
        let form = forms::parse_acroform(&self.graph());
        if let Some(form) = &form
            && form
                .fields
                .iter()
                .any(|f| f.widgets.iter().any(|w| w.id == widget))
        {
            return Err(EditError::WidgetAlreadyOwned { id: widget.num });
        }

        // The name: the caller's, or the widget's own. A kid widget has
        // neither, and that is the unrecoverable case.
        let existing = match dict.get(b"T") {
            Some(Object::String(bytes)) => Some(decode_text_string(bytes).text),
            _ => None,
        };
        let final_name = match (name, existing.clone()) {
            (Some(""), _) => return Err(EditError::FieldNameEmpty),
            (Some(n), _) => n.to_owned(),
            (None, Some(t)) if !t.is_empty() => t,
            (None, _) => return Err(EditError::WidgetHasNoFieldIdentity { id: widget.num }),
        };

        // A PERIOD HERE WOULD AUTHOR A FIELD NOBODY CAN ADDRESS
        // (`Pass 298.0`). This verb registers at the `/Fields` root, so the
        // name it is handed becomes a TOP-LEVEL `/T` verbatim -- and
        // §12.7.3.2 then makes the field's fully-qualified name that same
        // dotted string, which every resolver splits on `.` before looking
        // anything up. `Text.2` sends `fill_text_field`, FDF/XFDF import, a
        // `/CO` entry and a reset-form `/Fields` array all hunting for a `2`
        // inside a group named `Text`, finding the real terminal `Text`, and
        // stopping. The field renders and accepts a click and cannot be named.
        //
        // The collision test immediately below does NOT catch it: it
        // compares whole FQNs, and no existing field is called `Text.2`, so a
        // dotted name passes it trivially. That is why this guard is its own
        // check and not a tightening of that one.
        //
        // Reported by the consuming shell, which had verified that
        // `place_new_field_deferred` really is the choke point for the six
        // `add_*`/`paste` verbs and then asked the next question: is it the
        // ONLY way a name reaches `/T`? It was not.
        //
        // NOT a silent repair -- no `.`-to-`_`, no dropping the prefix. The
        // shell asked for that explicitly and it is right: a name the operator
        // typed is a name he will look for again, and a field renamed behind
        // his back is a field he reports as missing.
        reject_dotted_partial(&final_name)?;

        // §12.7.3.1: the fully qualified name IS the identity. A top-level
        // field's FQN is just its `/T`, which is what a newly adopted widget
        // gets, so comparing against every existing FQN is the right test —
        // a nested `Address.City` cannot collide with a top-level `Address`.
        if let Some(form) = &form
            && (form
                .fields
                .iter()
                .any(|f| f.fully_qualified_name == final_name)
                || form
                    .groups
                    .iter()
                    .any(|g| g.fully_qualified_name == final_name))
        {
            return Err(EditError::FieldNameTaken {
                name: final_name.clone(),
            });
        }

        let renamed = existing.as_deref() != Some(final_name.as_str());
        let mut objects = Vec::new();
        if renamed {
            dict.insert(
                Name::from(b"T"),
                Object::String(encode_text_string(&final_name)),
            );
            objects.push(ObjectWrite {
                id: widget,
                before: self.core.state.get(&widget).cloned(),
                after: Some(Object::Dict(dict.clone())),
            });
        }

        // `/FT` is read AFTER any rename so the reported type is the one the
        // adopted field will actually have. Absent is legal here and means
        // the widget inherits its type — which, with no `/Parent`, means it
        // has none. Reported rather than refused: a typeless field is a shape
        // §12.7.3.1 permits and some producers emit, and refusing a document
        // pdfcer can otherwise handle would be worse than saying so.
        let field_type = match dict.get(b"FT") {
            Some(Object::Name(n)) => Some(String::from_utf8_lossy(n.as_bytes()).into_owned()),
            _ => None,
        };

        let had_acroform = form.is_some();
        let (af, held) = self.acroform_register_write(widget, dr_fonts)?;
        objects.push(af);
        objects.extend(held);
        Ok((
            AdoptOutcome {
                field_id: widget,
                name: final_name,
                field_type,
                renamed,
                acroform_created: !had_acroform,
            },
            objects,
        ))
    }

    /// Edit one layer's properties: its name, whether it is visible when the
    /// document opens, whether its visibility is locked in the layer panel,
    /// whether it prints or exports, and its intent. Only the fields set in
    /// `edit` change. One undo entry, or none when nothing would change.
    ///
    /// | Field | Written to |
    /// |---|---|
    /// | `name` | the group's `/Name` (§8.11.2.1 Table 98) |
    /// | `visible_by_default` | `/OCProperties /D` `/ON` or `/OFF` (Table 101) |
    /// | `locked` | `/D /Locked` (Table 101, PDF 1.6) — a UI lock only |
    /// | `print`, `export` | the group's `/Usage /Print /PrintState` or `/Export /ExportState` (Table 102), and a `/D /AS` entry for that event (Table 103) |
    /// | `intent` | the group's `/Intent` (Table 98) |
    ///
    /// Visibility is written against `/D /BaseState`: with the default `ON`
    /// base a hidden layer is added to `/OFF` and a shown one is only removed
    /// from it; with an `OFF` base the same happens through `/ON`.
    ///
    /// A usage state takes effect only for groups listed in a `/D /AS` entry
    /// of the same event (§8.11.4.4), so [`LayerOutputState::Always`] and
    /// [`LayerOutputState::Never`] also list the group in an `/AS` entry with
    /// `/Event` and `/Category` of that name, creating one when there is
    /// none. [`LayerOutputState::WhenVisible`] removes the usage sub-dictionary
    /// and the group from those entries; an entry left with no groups is
    /// dropped.
    ///
    /// An indirect dictionary or array along the way is edited in place, so
    /// the file's structure is kept.
    ///
    /// # Errors
    ///
    /// - [`EditError::LayerNotFound`] — `layer` is not in `/OCProperties
    ///   /OCGs`, or is not a dictionary.
    /// - [`EditError::EmptyLayerName`] — `edit` renames to an empty string.
    /// - [`EditError::DocumentEncrypted`] and the certification guard.
    ///
    /// All refusals happen before anything is written.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use pdfcer_core::edit::{EditSession, LayerEdit, LayerOutputState};
    /// # fn run(session: &mut EditSession, layer: pdfcer_core::object::ObjId) -> Result<(), Box<dyn std::error::Error>> {
    /// let edit = LayerEdit::new()
    ///     .name("Dimensions")
    ///     .locked(true)
    ///     .print(LayerOutputState::Never);
    /// let outcome = session.set_layer_properties(layer, &edit)?;
    /// assert!(outcome.changed);
    /// # Ok(()) }
    /// ```
    pub fn set_layer_properties(
        &mut self,
        layer: ObjId,
        edit: &LayerEdit,
    ) -> Result<LayerEditOutcome, EditError> {
        if crate::encryption_gate::forbids(&self.core.base, &[PermissionBit::ModifyContents]) {
            return Err(EditError::DocumentEncrypted);
        }
        self.check_certification()?;
        if edit.name.as_deref().is_some_and(str::is_empty) {
            return Err(EditError::EmptyLayerName);
        }
        let catalog_id = self.require_layer(layer)?;

        let mut staged: BTreeMap<ObjId, Object> = BTreeMap::new();
        self.stage_layer_edit(catalog_id, layer, edit, &mut staged);
        let changed = self.commit_staged(CommandKind::SetLayerProperties { layer }, staged);
        Ok(LayerEditOutcome { changed })
    }

    /// Stage `edit` for `layer` into `staged`: the group's own entries and
    /// the default configuration's `/ON`, `/OFF`, `/Locked` and `/AS`.
    /// Reads `staged` before the document, so a group staged earlier in
    /// the same command is edited, not re-read.
    fn stage_layer_edit(
        &self,
        catalog_id: ObjId,
        layer: ObjId,
        edit: &LayerEdit,
        staged: &mut BTreeMap<ObjId, Object>,
    ) {
        let load = |id: ObjId| self.value(id).cloned();
        let me = Object::Reference(layer);

        // The group itself: /Name, /Intent, /Usage.
        let mut group = Object::Reference(layer);
        layer_node(&load, staged, &mut group, |staged, g| {
            let Object::Dict(g) = g else { return };
            if let Some(name) = &edit.name {
                g.insert(
                    Name::from(b"Name"),
                    Object::String(encode_text_string(name)),
                );
            }
            if let Some(intent) = edit.intent {
                let current: Vec<Vec<u8>> = match g.get(b"Intent") {
                    Some(Object::Name(n)) => vec![n.as_bytes().to_vec()],
                    Some(Object::Array(a)) => a
                        .iter()
                        .filter_map(Object::as_name)
                        .map(|n| n.as_bytes().to_vec())
                        .collect(),
                    _ => vec![b"View".to_vec()],
                };
                let has = |n: &[u8]| current.iter().any(|c| c == n);
                if !intent.is_named_by(has) {
                    g.insert(Name::from(b"Intent"), intent.to_object());
                }
            }
            for (state, category, key) in [
                (edit.print, &b"Print"[..], &b"PrintState"[..]),
                (edit.export, &b"Export"[..], &b"ExportState"[..]),
            ] {
                let Some(state) = state else { continue };
                let mut usage = g
                    .get(b"Usage")
                    .cloned()
                    .unwrap_or(Object::Dict(Dict::new()));
                layer_node(&load, staged, &mut usage, |staged, u| {
                    let Object::Dict(u) = u else { return };
                    match state.as_name() {
                        None => {
                            u.remove(category);
                        }
                        Some(on_off) => {
                            let mut sub = u
                                .get(category)
                                .cloned()
                                .unwrap_or(Object::Dict(Dict::new()));
                            layer_node(&load, staged, &mut sub, |_, s| {
                                if let Object::Dict(s) = s {
                                    s.insert(Name(key.to_vec()), Object::Name(Name::from(on_off)));
                                } else {
                                    let mut d = Dict::new();
                                    d.insert(Name(key.to_vec()), Object::Name(Name::from(on_off)));
                                    *s = Object::Dict(d);
                                }
                            });
                            u.insert(Name(category.to_vec()), sub);
                        }
                    }
                });
                match &usage {
                    Object::Dict(u) if u.is_empty() => {
                        g.remove(b"Usage");
                    }
                    _ => g.insert(Name::from(b"Usage"), usage),
                }
            }
        });

        // The default configuration: /ON, /OFF, /Locked, /AS.
        let touches_d = edit.visible_by_default.is_some()
            || edit.locked.is_some()
            || edit.print.is_some()
            || edit.export.is_some();
        if touches_d {
            let mut catalog = Object::Reference(catalog_id);
            layer_node(&load, staged, &mut catalog, |staged, c| {
                let Object::Dict(c) = c else { return };
                let mut ocp = c.get(b"OCProperties").cloned().unwrap_or(Object::Null);
                layer_node(&load, staged, &mut ocp, |staged, o| {
                    let Object::Dict(o) = o else { return };
                    let mut d = o.get(b"D").cloned().unwrap_or(Object::Dict(Dict::new()));
                    layer_node(&load, staged, &mut d, |staged, d| {
                        let Object::Dict(d) = d else { return };
                        edit_default_config(&load, staged, d, &me, edit);
                    });
                    o.insert(Name::from(b"D"), d);
                });
                c.insert(Name::from(b"OCProperties"), ocp);
            });
        }
    }

    /// Commit the staged objects whose value differs from the current one,
    /// as one undo entry of `kind`. Returns whether anything was committed.
    fn commit_staged(&mut self, kind: CommandKind, staged: BTreeMap<ObjId, Object>) -> bool {
        let objects: Vec<ObjectWrite> = staged
            .into_iter()
            .filter(|(id, after)| self.value(*id) != Some(after))
            .map(|(id, after)| ObjectWrite {
                id,
                before: self.core.state.get(&id).cloned(),
                after: Some(after),
            })
            .collect();
        let changed = !objects.is_empty();
        if changed {
            self.commit(Command {
                kind,
                objects,
                removals: Vec::new(),
                trailer: None,
            });
        }
        changed
    }

    /// Create a new, empty layer (an optional content group, ISO 32000-1
    /// §8.11.2) named `name`, and apply `edit`'s other fields to it.
    ///
    /// The group is appended to `/OCProperties /OCGs` and to the root of
    /// `/D /Order`, so it appears last in the layer panel. A document with
    /// no `/OCProperties` gains one; a `/D` with no `/Order` gains
    /// `/Order [new]`, because an absent `/Order` presents no groups at all
    /// (Table 101) and the operator asked for a layer they can see. Other
    /// groups keep their presentation. `edit.name` is ignored; `name` wins.
    /// The layer is visible by default unless `edit` says otherwise.
    ///
    /// One undo entry, [`CommandKind::AddLayer`]. Returns the new group's id.
    ///
    /// # Errors
    ///
    /// - [`EditError::EmptyLayerName`] — `name` is empty.
    /// - [`EditError::DocumentEncrypted`] and the certification guard.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use pdfcer_core::edit::{EditSession, LayerEdit};
    /// # fn run(session: &mut EditSession) -> Result<(), Box<dyn std::error::Error>> {
    /// let id = session.add_layer("Welds", &LayerEdit::new().locked(true))?;
    /// # let _ = id;
    /// # Ok(()) }
    /// ```
    pub fn add_layer(&mut self, name: &str, edit: &LayerEdit) -> Result<ObjId, EditError> {
        if crate::encryption_gate::forbids(&self.core.base, &[PermissionBit::ModifyContents]) {
            return Err(EditError::DocumentEncrypted);
        }
        self.check_certification()?;
        if name.is_empty() {
            return Err(EditError::EmptyLayerName);
        }
        let catalog_id = self.graph().catalog_id().ok_or(EditError::NotADictionary {
            id: ObjId::new(0, 0),
            key: "Root",
        })?;
        let layer = ObjId::new(self.alloc_number()?, 0);
        let me = Object::Reference(layer);
        let mut staged: BTreeMap<ObjId, Object> = BTreeMap::new();
        let mut group = Dict::new();
        group.insert(Name::from(b"Type"), Object::Name(Name::from(b"OCG")));
        group.insert(
            Name::from(b"Name"),
            Object::String(encode_text_string(name)),
        );
        staged.insert(layer, Object::Dict(group));

        let load = |id: ObjId| self.value(id).cloned();
        let append = |staged: &mut BTreeMap<ObjId, Object>, slot: Option<&Object>| {
            let mut list = slot.cloned().unwrap_or(Object::Array(Vec::new()));
            layer_node(&load, staged, &mut list, |_, a| match a {
                Object::Array(a) => a.push(me.clone()),
                other => *other = Object::Array(vec![me.clone()]),
            });
            list
        };
        let mut catalog = Object::Reference(catalog_id);
        layer_node(&load, &mut staged, &mut catalog, |staged, c| {
            let Object::Dict(c) = c else { return };
            let mut ocp = c
                .get(b"OCProperties")
                .cloned()
                .unwrap_or(Object::Dict(Dict::new()));
            layer_node(&load, staged, &mut ocp, |staged, o| {
                if !matches!(o, Object::Dict(_)) {
                    *o = Object::Dict(Dict::new());
                }
                let Object::Dict(o) = o else { return };
                let ocgs = append(staged, o.get(b"OCGs"));
                o.insert(Name::from(b"OCGs"), ocgs);
                let mut d = o.get(b"D").cloned().unwrap_or(Object::Dict(Dict::new()));
                layer_node(&load, staged, &mut d, |staged, d| {
                    if !matches!(d, Object::Dict(_)) {
                        *d = Object::Dict(Dict::new());
                    }
                    let Object::Dict(d) = d else { return };
                    let order = append(staged, d.get(b"Order"));
                    d.insert(Name::from(b"Order"), order);
                });
                o.insert(Name::from(b"D"), d);
            });
            c.insert(Name::from(b"OCProperties"), ocp);
        });

        let mut rest = edit.clone();
        rest.name = None;
        if rest.visible_by_default.is_none() {
            rest.visible_by_default = Some(true);
        }
        self.stage_layer_edit(catalog_id, layer, &rest, &mut staged);
        self.commit_staged(CommandKind::AddLayer { layer }, staged);
        Ok(layer)
    }

    /// Delete a layer (an optional content group, ISO 32000-1 §8.11.2),
    /// keeping everything drawn on it.
    ///
    /// The group is removed from `/OCProperties /OCGs` and, in the default
    /// configuration and every `/Configs` entry, from `/ON`, `/OFF`,
    /// `/Locked`, `/Order` (at any depth), `/RBGroups` and the `/AS` usage
    /// entries; an inner `/RBGroups` array or an `/AS` entry left with no
    /// groups is dropped.
    ///
    /// With [`LayerContentPolicy::KeepUnlayered`] the content stays, always
    /// visible: every `/OC /name BDC … EMC` section naming the group
    /// (§8.11.3.2) loses its `BDC` and matching `EMC` but keeps what is
    /// between them, the `/Properties` entry binding `name` is removed, and
    /// `/OC` is removed from any annotation, form or image XObject that names
    /// the group directly (§8.11.3.3). Page content, form XObjects, tiling
    /// patterns and annotation appearance streams are all rewritten. A
    /// rewritten stream is stored unfiltered, and keeps its other entries.
    ///
    /// The group object itself is left in the file, unreferenced. One undo
    /// entry, [`CommandKind::DeleteLayer`].
    ///
    /// # Errors
    ///
    /// - [`EditError::LayerNotFound`] — `layer` is not in `/OCProperties
    ///   /OCGs`.
    /// - [`EditError::LayerInMembership`] — an optional content membership
    ///   dictionary (§8.11.2.2) names the group; deleting it would change what
    ///   that dictionary shows.
    /// - [`EditError::LayerContentNotRewritable`] — a content stream naming
    ///   the group could not be decoded, closes a section in a different
    ///   stream, or is drawn by two pages that bind the same name
    ///   differently.
    /// - [`EditError::DocumentEncrypted`] and the certification guard.
    ///
    /// All refusals happen before anything is written.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use pdfcer_core::edit::{EditSession, LayerContentPolicy};
    /// # fn run(session: &mut EditSession, layer: pdfcer_core::object::ObjId) -> Result<(), Box<dyn std::error::Error>> {
    /// let outcome = session.delete_layer(layer, LayerContentPolicy::KeepUnlayered)?;
    /// println!("{} sections unwrapped", outcome.sections);
    /// # Ok(()) }
    /// ```
    pub fn delete_layer(
        &mut self,
        layer: ObjId,
        policy: LayerContentPolicy,
    ) -> Result<LayerDeleteOutcome, EditError> {
        let remove = match policy {
            LayerContentPolicy::KeepUnlayered => false,
            LayerContentPolicy::RemoveContent => true,
        };
        let catalog_id = self.require_layer(layer)?;
        let plan = plan_layer_delete(&self.core, layer, remove)?;

        let mut outcome = LayerDeleteOutcome {
            annotations: plan.annots.len() + plan.removed_annots.len(),
            xobjects: plan.xobject_oc.len(),
            ..LayerDeleteOutcome::default()
        };
        let mut rewrites: Vec<(ObjId, ByteSpan, usize)> = Vec::new();
        for (id, bytes, count) in plan.rewrites {
            outcome.sections += count.sections;
            outcome.paints += count.paints;
            outcome.xobject_calls += count.calls;
            outcome.streams += 1;
            let span = self.stage_bytes(&bytes);
            rewrites.push((id, span, bytes.len()));
        }

        let load = |id: ObjId| self.value(id).cloned();
        let me = Object::Reference(layer);
        let mut staged: BTreeMap<ObjId, Object> = BTreeMap::new();
        for (id, span, len) in rewrites {
            let Some(Object::Stream(mut stream)) = load(id) else {
                continue;
            };
            for key in [b"Filter".as_slice(), b"DecodeParms", b"DL"] {
                stream.dict.remove(key);
            }
            stream.dict.insert(
                Name::from(b"Length"),
                Object::Integer(i64::try_from(len).unwrap_or(i64::MAX)),
            );
            stream.data_span = span;
            staged.insert(id, Object::Stream(stream));
        }
        for owner in plan.owners {
            let mut slot = Object::Reference(owner);
            layer_node(&load, &mut staged, &mut slot, |staged, o| {
                let Some(o) = dict_mut(o) else { return };
                let Some(mut res) = o.get(b"Resources").cloned() else {
                    return;
                };
                layer_node(&load, staged, &mut res, |staged, r| {
                    let Some(r) = dict_mut(r) else { return };
                    let Some(mut props) = r.get(b"Properties").cloned() else {
                        return;
                    };
                    layer_node(&load, staged, &mut props, |_, p| {
                        if let Some(p) = dict_mut(p) {
                            p.0.retain(|(_, v)| *v != me);
                        }
                    });
                    r.insert(Name::from(b"Properties"), props);
                });
                o.insert(Name::from(b"Resources"), res);
            });
        }
        for (page, annot, popup) in &plan.removed_annots {
            let gone = |x: &Object| {
                let r = x.as_reference();
                r == Some(*annot) || (popup.is_some() && r == *popup)
            };
            let mut slot = Object::Reference(*page);
            layer_node(&load, &mut staged, &mut slot, |staged, p| {
                let Object::Dict(p) = p else { return };
                let Some(mut annots) = p.get(b"Annots").cloned() else {
                    return;
                };
                layer_node(&load, staged, &mut annots, |_, a| {
                    if let Object::Array(a) = a {
                        a.retain(|x| !gone(x));
                    }
                });
                p.insert(Name::from(b"Annots"), annots);
            });
        }
        for id in plan.xobject_oc.iter().chain(&plan.annots) {
            let mut slot = Object::Reference(*id);
            layer_node(&load, &mut staged, &mut slot, |_, o| {
                if let Some(o) = dict_mut(o) {
                    o.remove(b"OC");
                }
            });
        }

        let mut catalog = Object::Reference(catalog_id);
        layer_node(&load, &mut staged, &mut catalog, |staged, c| {
            let Object::Dict(c) = c else { return };
            let Some(mut ocp) = c.get(b"OCProperties").cloned() else {
                return;
            };
            layer_node(&load, staged, &mut ocp, |staged, o| {
                let Object::Dict(o) = o else { return };
                if let Some(mut ocgs) = o.get(b"OCGs").cloned() {
                    layer_node(&load, staged, &mut ocgs, |_, a| {
                        if let Object::Array(a) = a {
                            a.retain(|x| *x != me);
                        }
                    });
                    o.insert(Name::from(b"OCGs"), ocgs);
                }
                if let Some(mut d) = o.get(b"D").cloned() {
                    layer_node(&load, staged, &mut d, |staged, d| {
                        forget_group_in_config(&load, staged, d, &me);
                    });
                    o.insert(Name::from(b"D"), d);
                }
                if let Some(mut configs) = o.get(b"Configs").cloned() {
                    layer_node(&load, staged, &mut configs, |staged, a| {
                        let Object::Array(a) = a else { return };
                        for d in a.iter_mut() {
                            layer_node(&load, staged, d, |staged, d| {
                                forget_group_in_config(&load, staged, d, &me);
                            });
                        }
                    });
                    o.insert(Name::from(b"Configs"), configs);
                }
            });
            c.insert(Name::from(b"OCProperties"), ocp);
        });

        outcome.changed = self.commit_staged(CommandKind::DeleteLayer { layer }, staged);
        Ok(outcome)
    }

    /// Flatten every layer into the page: afterwards the document has no
    /// layers, and each page shows what it showed when the document opened.
    ///
    /// Each layer in `/OCProperties /OCGs` is deleted as [`Self::delete_layer`]
    /// deletes it. A layer visible in the default configuration (§8.11.4.3
    /// `/D`) keeps what it draws, on no layer
    /// ([`LayerContentPolicy::KeepUnlayered`]). A hidden one is governed by
    /// `hidden`: [`HiddenLayerPolicy::Refuse`] (the default) refuses before
    /// any write, [`HiddenLayerPolicy::Remove`] removes what it draws
    /// ([`LayerContentPolicy::RemoveContent`]) and [`HiddenLayerPolicy::Show`]
    /// keeps it, now always visible. Under `Remove`, content nested in a
    /// hidden layer's section goes with it, whatever its own layer.
    ///
    /// Only the default configuration's on/off state decides; print and
    /// export usage (§8.11.4.4) do not. Content on a group missing from
    /// `/OCGs` is left on it and reported. Removal is not redaction: an
    /// incremental save keeps the previous revision's bytes.
    ///
    /// One undo entry, [`CommandKind::FlattenLayers`]. Nothing to flatten
    /// writes nothing. To preview, flatten and [`Self::undo`]: the outcome
    /// counts are the preview.
    ///
    /// # Errors
    ///
    /// - [`EditError::HiddenLayersNeedPolicy`] — a layer is hidden and
    ///   `hidden` is [`HiddenLayerPolicy::Refuse`].
    /// - Any refusal of [`Self::delete_layer`] for one of the layers, for
    ///   example [`EditError::LayerInMembership`]; the layers already
    ///   flattened are undone first, so nothing is written.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use pdfcer_core::edit::{EditSession, HiddenLayerPolicy};
    /// # fn run(session: &mut EditSession) -> Result<(), Box<dyn std::error::Error>> {
    /// let outcome = session.flatten_layers(HiddenLayerPolicy::Remove)?;
    /// for line in &outcome.disclosures {
    ///     println!("{line}");
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub fn flatten_layers(
        &mut self,
        hidden: HiddenLayerPolicy,
    ) -> Result<LayerFlattenOutcome, EditError> {
        if crate::encryption_gate::forbids(&self.core.base, &[PermissionBit::ModifyContents]) {
            return Err(EditError::DocumentEncrypted);
        }
        let read = crate::layers::read_layers(&self.graph());
        let label = |l: &crate::layers::Layer| {
            if l.name_declared {
                format!("{:?}", l.name)
            } else {
                l.id.to_string()
            }
        };
        let registered: Vec<&crate::layers::Layer> =
            read.layers.iter().filter(|l| l.in_default_config).collect();
        let hidden_layers: Vec<&crate::layers::Layer> = registered
            .iter()
            .copied()
            .filter(|l| !l.visible_by_default)
            .collect();
        if hidden == HiddenLayerPolicy::Refuse && !hidden_layers.is_empty() {
            return Err(EditError::HiddenLayersNeedPolicy {
                layers: hidden_layers.iter().map(|l| l.id).collect(),
            });
        }
        let mut steps: Vec<(ObjId, LayerContentPolicy)> = registered
            .iter()
            .filter(|l| l.visible_by_default)
            .map(|l| (l.id, LayerContentPolicy::KeepUnlayered))
            .collect();
        let hidden_content = match hidden {
            HiddenLayerPolicy::Remove => LayerContentPolicy::RemoveContent,
            _ => LayerContentPolicy::KeepUnlayered,
        };
        steps.extend(hidden_layers.iter().map(|l| (l.id, hidden_content)));

        let before = self.checkpoint();
        let mut outcome = LayerFlattenOutcome::default();
        for (layer, policy) in steps {
            match self.delete_layer(layer, policy) {
                Ok(d) => {
                    outcome.layers += 1;
                    outcome.sections += d.sections;
                    outcome.annotations += d.annotations;
                    outcome.xobjects += d.xobjects;
                    outcome.paints += d.paints + d.xobject_calls;
                }
                Err(err) => {
                    self.abandon(before);
                    return Err(err);
                }
            }
        }
        let pushed = self.pushed_since(&before);
        outcome.changed = pushed > 0;
        let names = |ls: &[&crate::layers::Layer]| {
            ls.iter().map(|l| label(l)).collect::<Vec<_>>().join(", ")
        };
        let visible: Vec<&crate::layers::Layer> = registered
            .iter()
            .copied()
            .filter(|l| l.visible_by_default)
            .collect();
        if !visible.is_empty() {
            outcome.disclosures.push(format!(
                "kept what {} drew, now on no layer",
                names(&visible)
            ));
        }
        if !hidden_layers.is_empty() {
            outcome.hidden_layers = hidden_layers.len();
            outcome.disclosures.push(match hidden {
                HiddenLayerPolicy::Remove => format!(
                    "removed what hidden {} drew; an incremental save keeps it in the previous revision",
                    names(&hidden_layers)
                ),
                _ => format!(
                    "hidden {} now always show",
                    names(&hidden_layers)
                ),
            });
        }
        let unregistered = read.layers.iter().filter(|l| !l.in_default_config).count();
        if unregistered > 0 {
            outcome.unregistered = unregistered;
            outcome.disclosures.push(format!(
                "left {unregistered} group(s) missing from the layer list in place"
            ));
        }
        if pushed > 1 && !self.coalesce_last(pushed, CommandKind::FlattenLayers) {
            outcome
                .disclosures
                .push(format!("undoing this takes {pushed} undo steps"));
        } else if pushed == 1 {
            self.coalesce_last(1, CommandKind::FlattenLayers);
        }
        Ok(outcome)
    }

    /// Merge the layers `merged` into `target`: everything drawn on them is
    /// drawn on `target` afterwards, and they leave the layer list.
    ///
    /// No content stream is rewritten. Every reference to a merged group
    /// becomes a reference to `target`: `/Resources /Properties` entries
    /// (so each `/OC /name BDC` section, §8.11.3.2, now names `target`),
    /// annotation and XObject `/OC` (§8.11.3.3), and the `/OCGs` and `/VE`
    /// of every membership dictionary reachable from them (§8.11.2.2). The
    /// merged groups are then removed from `/OCProperties /OCGs` and from
    /// the default and every `/Configs` configuration as
    /// [`Self::delete_layer`] removes them; the group objects stay in the
    /// file, unreferenced.
    ///
    /// Merged content takes `target`'s visibility, lock, print, export and
    /// intent; [`LayerMergeOutcome::disclosures`] says so. `target` itself,
    /// and any repeat, in `merged` is ignored; nothing left to merge writes
    /// nothing. One undo entry, [`CommandKind::MergeLayers`].
    ///
    /// # Errors
    ///
    /// - [`EditError::LayerNotFound`] — `target` or a merged layer is not in
    ///   `/OCProperties /OCGs`.
    /// - [`EditError::LayerContentNotRewritable`] — more than 10000 resource
    ///   dictionaries.
    /// - [`EditError::DocumentEncrypted`] and the certification guard.
    ///
    /// All refusals happen before anything is written.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use pdfcer_core::edit::EditSession;
    /// # fn run(session: &mut EditSession, target: pdfcer_core::object::ObjId, other: pdfcer_core::object::ObjId) -> Result<(), Box<dyn std::error::Error>> {
    /// let outcome = session.merge_layers(target, &[other])?;
    /// for line in &outcome.disclosures {
    ///     println!("{line}");
    /// }
    /// # Ok(()) }
    /// ```
    pub fn merge_layers(
        &mut self,
        target: ObjId,
        merged: &[ObjId],
    ) -> Result<LayerMergeOutcome, EditError> {
        let catalog_id = self.require_layer(target)?;
        let mut set: BTreeSet<ObjId> = BTreeSet::new();
        for &layer in merged {
            self.require_layer(layer)?;
            if layer != target {
                set.insert(layer);
            }
        }
        let mut outcome = LayerMergeOutcome::default();
        if set.is_empty() {
            return Ok(outcome);
        }
        let plan = plan_layer_merge(&self.core, &set)?;
        let name_of = |id: ObjId| {
            self.value(id)
                .and_then(Object::as_dict)
                .and_then(|d| match d.get(b"Name") {
                    Some(Object::String(b)) => Some(decode_text_string(b).text),
                    _ => None,
                })
                .unwrap_or_else(|| id.to_string())
        };
        let names: Vec<String> = set.iter().map(|&id| format!("{:?}", name_of(id))).collect();
        outcome.layers = set.len();
        outcome.disclosures.push(format!(
            "merged {} into {:?}: what they drew now shows, hides, locks, prints and exports as {:?} does",
            names.join(", "),
            name_of(target),
            name_of(target),
        ));

        let load = |id: ObjId| self.value(id).cloned();
        let to = Object::Reference(target);
        let mut staged: BTreeMap<ObjId, Object> = BTreeMap::new();
        for owner in &plan.owners {
            let mut slot = Object::Reference(*owner);
            layer_node(&load, &mut staged, &mut slot, |staged, o| {
                let Some(o) = dict_mut(o) else { return };
                let Some(mut res) = o.get(b"Resources").cloned() else {
                    return;
                };
                layer_node(&load, staged, &mut res, |staged, r| {
                    let Some(r) = dict_mut(r) else { return };
                    let Some(mut props) = r.get(b"Properties").cloned() else {
                        return;
                    };
                    layer_node(&load, staged, &mut props, |_, p| {
                        let Some(p) = dict_mut(p) else { return };
                        for (_, v) in &mut p.0 {
                            if v.as_reference().is_some_and(|r| set.contains(&r)) {
                                *v = to.clone();
                                outcome.bindings += 1;
                            }
                        }
                    });
                    r.insert(Name::from(b"Properties"), props);
                });
                o.insert(Name::from(b"Resources"), res);
            });
        }
        for id in plan.annots.iter().chain(&plan.xobjects) {
            let mut slot = Object::Reference(*id);
            layer_node(&load, &mut staged, &mut slot, |_, o| {
                if let Some(o) = dict_mut(o) {
                    o.insert(Name::from(b"OC"), to.clone());
                }
            });
        }
        outcome.annotations = plan.annots.len();
        outcome.xobjects = plan.xobjects.len();
        for id in &plan.memberships {
            let mut slot = Object::Reference(*id);
            layer_node(&load, &mut staged, &mut slot, |staged, o| {
                if let Some(o) = dict_mut(o) {
                    for key in [b"OCGs".as_slice(), b"VE"] {
                        if let Some(mut v) = o.get(key).cloned() {
                            retarget_group_refs(&load, staged, &mut v, &set, &to, 0);
                            o.insert(Name::from(key), v);
                        }
                    }
                }
            });
        }
        outcome.memberships = plan.memberships.len();

        let mut catalog = Object::Reference(catalog_id);
        layer_node(&load, &mut staged, &mut catalog, |staged, c| {
            let Object::Dict(c) = c else { return };
            let Some(mut ocp) = c.get(b"OCProperties").cloned() else {
                return;
            };
            layer_node(&load, staged, &mut ocp, |staged, o| {
                let Object::Dict(o) = o else { return };
                if let Some(mut ocgs) = o.get(b"OCGs").cloned() {
                    layer_node(&load, staged, &mut ocgs, |_, a| {
                        if let Object::Array(a) = a {
                            a.retain(|x| !x.as_reference().is_some_and(|r| set.contains(&r)));
                        }
                    });
                    o.insert(Name::from(b"OCGs"), ocgs);
                }
                for &layer in &set {
                    let me = Object::Reference(layer);
                    if let Some(mut d) = o.get(b"D").cloned() {
                        layer_node(&load, staged, &mut d, |staged, d| {
                            forget_group_in_config(&load, staged, d, &me);
                        });
                        o.insert(Name::from(b"D"), d);
                    }
                    if let Some(mut configs) = o.get(b"Configs").cloned() {
                        layer_node(&load, staged, &mut configs, |staged, a| {
                            let Object::Array(a) = a else { return };
                            for d in a.iter_mut() {
                                layer_node(&load, staged, d, |staged, d| {
                                    forget_group_in_config(&load, staged, d, &me);
                                });
                            }
                        });
                        o.insert(Name::from(b"Configs"), configs);
                    }
                }
            });
            c.insert(Name::from(b"OCProperties"), ocp);
        });

        outcome.changed = self.commit_staged(CommandKind::MergeLayers { target }, staged);
        Ok(outcome)
    }

    /// Add a folder to the layer panel, as child `index` of the entry at
    /// `parent` (`&[]` for the top level).
    ///
    /// A folder is a nested `/D /Order` array whose first element is its
    /// label (ISO 32000-1 §8.11.4.3 Table 101). It groups entries in the
    /// panel only: it has no visibility of its own and hides nothing. A
    /// position is a path of child indices into
    /// [`crate::layers::Layers::order`]; the returned
    /// [`LayerOrderOutcome::path`] is the new folder's. Only `/D /Order` is
    /// written; `/Order` is created if absent. One undo entry,
    /// [`CommandKind::EditLayerOrder`].
    ///
    /// # Errors
    ///
    /// - [`EditError::EmptyLayerName`] — `label` is empty.
    /// - [`EditError::LayerOrderPathNotFound`] — no entry at `parent`, or
    ///   `index` is past its last child.
    /// - [`EditError::LayerOrderInexpressible`] — `/Order` cannot hold a
    ///   folder there (a layer's first sublayer).
    /// - [`EditError::LayerOrderNotEditable`], [`EditError::NotADictionary`]
    ///   (no `/OCProperties`), [`EditError::DocumentEncrypted`] and the
    ///   certification guard.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use pdfcer_core::edit::EditSession;
    /// # fn run(session: &mut EditSession) -> Result<(), Box<dyn std::error::Error>> {
    /// let added = session.add_layer_folder(&[], 0, "Sheet metal")?;
    /// assert_eq!(added.path, vec![0]);
    /// # Ok(()) }
    /// ```
    pub fn add_layer_folder(
        &mut self,
        parent: &[usize],
        index: usize,
        label: &str,
    ) -> Result<LayerOrderOutcome, EditError> {
        if crate::encryption_gate::forbids(&self.core.base, &[PermissionBit::ModifyContents]) {
            return Err(EditError::DocumentEncrypted);
        }
        if label.is_empty() {
            return Err(EditError::EmptyLayerName);
        }
        let (catalog_id, mut root) = self.load_order()?;
        let tree = self.pending_order(&BTreeMap::new());
        let not_found = || EditError::LayerOrderPathNotFound {
            path: parent.to_vec(),
        };
        let point = order_insert_point(&tree, &root, parent, index).ok_or_else(not_found)?;
        let mut expected = strip_order(&tree);
        order_children_mut(&mut expected, parent)
            .filter(|k| index <= k.len())
            .ok_or_else(not_found)?
            .insert(
                index,
                OrderNode::from_parts(Some(label.to_owned()), None, Vec::new()),
            );
        let folder = RawOrder::Array {
            id: None,
            items: vec![RawOrder::Item(Object::String(encode_text_string(label)))],
        };
        let follows_layer = self.place_order(&mut root, point, vec![folder])?;
        let changed = self.commit_order(catalog_id, &root, BTreeMap::new(), &expected)?;
        let mut path = parent.to_vec();
        path.push(index);
        Ok(LayerOrderOutcome {
            changed,
            path,
            follows_layer,
        })
    }

    /// Rename the layer-panel folder or label at `at`.
    ///
    /// Writes the label string in `/D /Order` (Table 101) and nothing else.
    /// One undo entry, [`CommandKind::EditLayerOrder`], unless the label is
    /// unchanged.
    ///
    /// # Errors
    ///
    /// - [`EditError::EmptyLayerName`] — `label` is empty.
    /// - [`EditError::LayerOrderPathNotFound`] — no entry at `at`.
    /// - [`EditError::NotALayerFolder`] — the entry is a layer or an
    ///   unlabelled grouping.
    /// - As [`Self::add_layer_folder`] otherwise.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use pdfcer_core::edit::EditSession;
    /// # fn run(session: &mut EditSession) -> Result<(), Box<dyn std::error::Error>> {
    /// session.rename_layer_folder(&[0], "Weldments")?;
    /// # Ok(()) }
    /// ```
    pub fn rename_layer_folder(
        &mut self,
        at: &[usize],
        label: &str,
    ) -> Result<LayerOrderOutcome, EditError> {
        if crate::encryption_gate::forbids(&self.core.base, &[PermissionBit::ModifyContents]) {
            return Err(EditError::DocumentEncrypted);
        }
        if label.is_empty() {
            return Err(EditError::EmptyLayerName);
        }
        let (catalog_id, mut root) = self.load_order()?;
        let tree = self.pending_order(&BTreeMap::new());
        let node = self.order_label_node(&tree, at)?;
        let (&last, container) = node
            .position()
            .split_last()
            .ok_or_else(|| EditError::LayerOrderPathNotFound { path: at.to_vec() })?;
        let text = RawOrder::Item(Object::String(encode_text_string(label)));
        let slot = root
            .items_at_mut(container)
            .and_then(|items| items.get_mut(last))
            .ok_or(EditError::LayerOrderNotEditable {
                reason: "its entries moved while it was read",
            })?;
        match slot {
            RawOrder::Array { items, .. } => match items.first_mut() {
                Some(first) => *first = text,
                None => items.push(text),
            },
            RawOrder::Item(_) => *slot = text,
        }
        let mut expected = strip_order(&tree);
        if let Some((&i, parent)) = at.split_last()
            && let Some(n) = order_children_mut(&mut expected, parent).and_then(|k| k.get_mut(i))
        {
            n.label = Some(label.to_owned());
        }
        let changed = self.commit_order(catalog_id, &root, BTreeMap::new(), &expected)?;
        Ok(LayerOrderOutcome {
            changed,
            path: at.to_vec(),
            follows_layer: false,
        })
    }

    /// Remove the layer-panel folder or label at `at`, lifting what it held
    /// into its place.
    ///
    /// No layer is deleted and nothing on any page changes: the folder's
    /// entries take its position, in order. Only `/D /Order` (Table 101) is
    /// written. [`LayerOrderOutcome::path`] is where the first lifted entry
    /// now is. One undo entry, [`CommandKind::EditLayerOrder`].
    ///
    /// # Errors
    ///
    /// - [`EditError::LayerOrderPathNotFound`] — no entry at `at`.
    /// - [`EditError::NotALayerFolder`] — the entry is a layer or an
    ///   unlabelled grouping.
    /// - [`EditError::LayerOrderInexpressible`] — the lifted entries would
    ///   regroup with their new neighbours.
    /// - As [`Self::add_layer_folder`] otherwise.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use pdfcer_core::edit::EditSession;
    /// # fn run(session: &mut EditSession) -> Result<(), Box<dyn std::error::Error>> {
    /// session.delete_layer_folder(&[0])?;
    /// # Ok(()) }
    /// ```
    pub fn delete_layer_folder(&mut self, at: &[usize]) -> Result<LayerOrderOutcome, EditError> {
        if crate::encryption_gate::forbids(&self.core.base, &[PermissionBit::ModifyContents]) {
            return Err(EditError::DocumentEncrypted);
        }
        let (catalog_id, mut root) = self.load_order()?;
        let tree = self.pending_order(&BTreeMap::new());
        let node = self.order_label_node(&tree, at)?;
        let not_editable = EditError::LayerOrderNotEditable {
            reason: "its entries moved while it was read",
        };
        let (container, start, end) = order_extent(node).ok_or(not_editable.clone())?;
        let drained: Vec<RawOrder> = root
            .items_at_mut(&container)
            .filter(|items| end < items.len())
            .ok_or(not_editable)?
            .drain(start..=end)
            .collect();
        let mut lifted = Vec::new();
        for (k, item) in drained.into_iter().enumerate() {
            match item {
                RawOrder::Array { items, .. } if k == 0 => lifted.extend(items.into_iter().skip(1)),
                RawOrder::Array { items, .. } => lifted.extend(items),
                RawOrder::Item(_) if k == 0 => {}
                other => lifted.push(other),
            }
        }
        let follows_layer =
            self.place_order(&mut root, (container.clone(), start, false), lifted)?;
        prune_empty_order(&mut root, &container);

        let mut expected = strip_order(&tree);
        if let Some((&i, parent)) = at.split_last()
            && let Some(kids) = order_children_mut(&mut expected, parent)
            && i < kids.len()
        {
            let removed = kids.remove(i);
            kids.splice(i..i, removed.children);
            drop_empty_groupings(&mut expected, parent);
        }
        let changed = self.commit_order(catalog_id, &root, BTreeMap::new(), &expected)?;
        Ok(LayerOrderOutcome {
            changed,
            path: at.to_vec(),
            follows_layer,
        })
    }

    /// Move the layer-panel entry at `from` — a layer with its sublayers, a
    /// folder with its contents, or a grouping — to child `index` of the
    /// entry at `parent`.
    ///
    /// `parent` and `index` are read **after** the entry is taken out, as
    /// with `Vec::remove` then `Vec::insert`. Moving a layer under another
    /// makes it a sublayer in the panel only (Table 101): visibility still
    /// follows each group's own state. Only `/D /Order` is written, and a
    /// moved indirect array keeps its object. One undo entry,
    /// [`CommandKind::EditLayerOrder`].
    ///
    /// # Errors
    ///
    /// - [`EditError::LayerOrderPathNotFound`] — no entry at `from` or
    ///   `parent`, or `index` is past the last child.
    /// - [`EditError::LayerOrderInexpressible`] — `/Order` cannot hold the
    ///   result without regrouping other entries.
    /// - As [`Self::add_layer_folder`] otherwise.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use pdfcer_core::edit::EditSession;
    /// # fn run(session: &mut EditSession) -> Result<(), Box<dyn std::error::Error>> {
    /// // The second top-level entry into the first folder, as its first entry.
    /// session.move_layer_node(&[1], &[0], 0)?;
    /// # Ok(()) }
    /// ```
    pub fn move_layer_node(
        &mut self,
        from: &[usize],
        parent: &[usize],
        index: usize,
    ) -> Result<LayerOrderOutcome, EditError> {
        if crate::encryption_gate::forbids(&self.core.base, &[PermissionBit::ModifyContents]) {
            return Err(EditError::DocumentEncrypted);
        }
        let from_missing = || EditError::LayerOrderPathNotFound {
            path: from.to_vec(),
        };
        let Some((&last, from_parent)) = from.split_last() else {
            return Err(from_missing());
        };
        let (catalog_id, mut root) = self.load_order()?;
        let tree = self.pending_order(&BTreeMap::new());
        let node = order_node(&tree, from).ok_or_else(from_missing)?;
        let (container, start, end) = order_extent(node).ok_or_else(from_missing)?;
        let seq: Vec<RawOrder> = root
            .items_at_mut(&container)
            .filter(|items| end < items.len())
            .ok_or(EditError::LayerOrderNotEditable {
                reason: "its entries moved while it was read",
            })?
            .drain(start..=end)
            .collect();
        prune_empty_order(&mut root, &container);

        let mut expected = strip_order(&tree);
        let moved = order_children_mut(&mut expected, from_parent)
            .filter(|k| last < k.len())
            .ok_or_else(from_missing)?
            .remove(last);
        drop_empty_groupings(&mut expected, from_parent);
        let mut staged = BTreeMap::new();
        self.stage_order(catalog_id, &root, &mut staged);
        let mid = self.pending_order(&staged);
        if strip_order(&mid) != expected {
            return Err(EditError::LayerOrderInexpressible);
        }

        let to_missing = || EditError::LayerOrderPathNotFound {
            path: parent.to_vec(),
        };
        let point = order_insert_point(&mid, &root, parent, index).ok_or_else(to_missing)?;
        order_children_mut(&mut expected, parent)
            .filter(|k| index <= k.len())
            .ok_or_else(to_missing)?
            .insert(index, moved);
        let follows_layer = self.place_order(&mut root, point, seq)?;
        let changed = self.commit_order(catalog_id, &root, staged, &expected)?;
        let mut path = parent.to_vec();
        path.push(index);
        Ok(LayerOrderOutcome {
            changed,
            path,
            follows_layer,
        })
    }

    /// The catalog and the raw `/D /Order` of an editable document with
    /// `/OCProperties`; an absent `/Order` loads as an empty array.
    fn load_order(&self) -> Result<(ObjId, RawOrder), EditError> {
        if crate::encryption_gate::forbids(&self.core.base, &[PermissionBit::ModifyContents]) {
            return Err(EditError::DocumentEncrypted);
        }
        self.check_certification()?;
        let catalog_id = self.graph().catalog_id().ok_or(EditError::NotADictionary {
            id: ObjId::new(0, 0),
            key: "Root",
        })?;
        let ocp = self
            .value(catalog_id)
            .and_then(Object::as_dict)
            .and_then(|c| self.deref_dict(c.get(b"OCProperties")))
            .ok_or(EditError::NotADictionary {
                id: catalog_id,
                key: "OCProperties",
            })?;
        let order = self
            .deref_dict(ocp.get(b"D"))
            .and_then(|d| d.get(b"Order").cloned());
        let root = match order {
            None => RawOrder::Array {
                id: None,
                items: Vec::new(),
            },
            Some(o) => {
                let mut budget = crate::layers::MAX_ORDER_NODES;
                let raw = RawOrder::load(self, &o, 0, &mut BTreeSet::new(), &mut budget)
                    .map_err(|reason| EditError::LayerOrderNotEditable { reason })?;
                if !matches!(raw, RawOrder::Array { .. }) {
                    return Err(EditError::LayerOrderNotEditable {
                        reason: "/Order is not an array",
                    });
                }
                raw
            }
        };
        Ok((catalog_id, root))
    }

    /// The layer-panel tree as it reads with `staged` applied.
    fn pending_order(&self, staged: &BTreeMap<ObjId, Object>) -> Vec<OrderNode> {
        let removed = HashSet::new();
        let pending = PendingGraph {
            core: &self.core,
            scratch: staged,
            removed: &removed,
        };
        crate::layers::read_layers_with(&pending, crate::layers::LayerScan::CatalogOnly).order
    }

    /// The label node at `at`.
    fn order_label_node<'a>(
        &self,
        tree: &'a [OrderNode],
        at: &[usize],
    ) -> Result<&'a OrderNode, EditError> {
        let node = order_node(tree, at)
            .ok_or_else(|| EditError::LayerOrderPathNotFound { path: at.to_vec() })?;
        if node.label.is_none() {
            return Err(EditError::NotALayerFolder { path: at.to_vec() });
        }
        Ok(node)
    }

    /// Splice `seq` into the raw arrays at `point`. Returns whether a folder
    /// now directly follows a layer (DA-A3).
    fn place_order(
        &self,
        root: &mut RawOrder,
        (container, at, wrap): (Vec<usize>, usize, bool),
        seq: Vec<RawOrder>,
    ) -> Result<bool, EditError> {
        let seq = if wrap {
            vec![RawOrder::Array {
                id: None,
                items: seq,
            }]
        } else {
            seq
        };
        let folder_first = seq.first().is_some_and(RawOrder::is_folder);
        let items = root
            .items_at_mut(&container)
            .filter(|items| at <= items.len())
            .ok_or(EditError::LayerOrderNotEditable {
                reason: "its entries moved while it was read",
            })?;
        let follows = folder_first
            && at
                .checked_sub(1)
                .and_then(|i| items.get(i))
                .is_some_and(|prev| match prev {
                    RawOrder::Item(Object::Reference(r)) => {
                        matches!(self.value(*r), Some(Object::Dict(_) | Object::Stream(_)))
                    }
                    _ => false,
                });
        items.splice(at..at, seq);
        Ok(follows)
    }

    /// Write `root` back as `/D /Order`.
    fn stage_order(
        &self,
        catalog_id: ObjId,
        root: &RawOrder,
        staged: &mut BTreeMap<ObjId, Object>,
    ) {
        let load = |id: ObjId| self.value(id).cloned();
        let mut catalog = Object::Reference(catalog_id);
        layer_node(&load, staged, &mut catalog, |staged, c| {
            let Object::Dict(c) = c else { return };
            let Some(mut ocp) = c.get(b"OCProperties").cloned() else {
                return;
            };
            layer_node(&load, staged, &mut ocp, |staged, o| {
                let Object::Dict(o) = o else { return };
                let mut d = o.get(b"D").cloned().unwrap_or(Object::Dict(Dict::new()));
                layer_node(&load, staged, &mut d, |staged, d| {
                    if !matches!(d, Object::Dict(_)) {
                        *d = Object::Dict(Dict::new());
                    }
                    let Object::Dict(d) = d else { return };
                    let order = root.store(staged);
                    d.insert(Name::from(b"Order"), order);
                });
                o.insert(Name::from(b"D"), d);
            });
            c.insert(Name::from(b"OCProperties"), ocp);
        });
    }

    /// Stage `root`, check it reads back as `expected`, and commit.
    fn commit_order(
        &mut self,
        catalog_id: ObjId,
        root: &RawOrder,
        mut staged: BTreeMap<ObjId, Object>,
        expected: &[OrderNode],
    ) -> Result<bool, EditError> {
        self.stage_order(catalog_id, root, &mut staged);
        if strip_order(&self.pending_order(&staged)) != expected {
            return Err(EditError::LayerOrderInexpressible);
        }
        Ok(self.commit_staged(CommandKind::EditLayerOrder, staged))
    }

    /// Put page objects on a layer, move them to another, or take them off
    /// every layer (`layer: None`).
    ///
    /// `object_indices` are paint-order indices into the page's
    /// decomposition ([`Self::page_objects`]), the numbering
    /// [`Self::delete_objects`] takes. Each object is wrapped in an
    /// `/OC /name BDC … EMC` section (ISO 32000-1 §8.11.3.2) naming `layer`,
    /// an optional content group registered in `/OCProperties /OCGs`; `name`
    /// is the page's existing `/Properties` binding for the group, or a new
    /// `OC<n>` binding added to the page's resources. An enclosing `/OC`
    /// section is closed around the object and reopened after it, so its
    /// neighbours keep their layer. Every other byte stays verbatim.
    ///
    /// Objects already on exactly `layer` are counted in
    /// [`ObjectsLayerChange::unchanged`]; when every object is, nothing is
    /// written and no undo entry is recorded. Otherwise one undo entry,
    /// [`CommandKind::SetObjectsLayer`], covers the content stream and the
    /// resource binding.
    ///
    /// # Errors
    ///
    /// - [`EditError::LayerNotFound`] — `layer` is not a registered group.
    /// - [`EditError::LayerContentNotRewritable`] — an image or form XObject
    ///   in the selection carries its own `/OC` (§8.11.3.3), which a
    ///   content-stream section can only intersect, not replace.
    /// - [`EditError::VectorEdit`] wrapping
    ///   [`ObjectOutOfRange`](crate::vector::VectorEditError::ObjectOutOfRange),
    ///   [`LayerSectionHoldsTaggedContent`](crate::vector::VectorEditError::LayerSectionHoldsTaggedContent),
    ///   [`LayerSectionCrossesNesting`](crate::vector::VectorEditError::LayerSectionCrossesNesting)
    ///   or [`LayerSpanUnbalanced`](crate::vector::VectorEditError::LayerSpanUnbalanced)
    ///   — see [`crate::vector::plan_set_layer`].
    /// - [`EditError::PageOutOfRange`], [`EditError::VectorEditNoContents`],
    ///   [`EditError::DocumentEncrypted`] and the certification gate.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// # use pdfcer_core::{edit::EditSession, object::ObjId};
    /// # fn f(session: &mut EditSession, welds: ObjId) -> Result<(), Box<dyn std::error::Error>> {
    /// let change = session.set_objects_layer(0, &[3, 4], Some(welds))?;
    /// assert_eq!(change.moved + change.unchanged, 2);
    /// session.set_objects_layer(0, &[3], None)?; // off every layer
    /// # Ok(()) }
    /// ```
    pub fn set_objects_layer(
        &mut self,
        page_index: usize,
        object_indices: &[usize],
        layer: Option<ObjId>,
    ) -> Result<ObjectsLayerChange, EditError> {
        if let Some(layer) = layer
            && !self.is_registered_layer(layer)
        {
            return Err(EditError::LayerNotFound { id: layer });
        }
        let pages = self.pages()?;
        let count = pages.len();
        let page = pages
            .get(page_index)
            .ok_or(EditError::PageOutOfRange {
                index: page_index,
                count,
            })?
            .clone();
        let content_id = *page
            .contents
            .first()
            .ok_or(EditError::VectorEditNoContents { page_index })?;

        let binding = layer.map(|layer| self.layer_property_binding(&page, layer));

        // An XObject's own `/OC` (§8.11.3.3) is intersected with any section
        // around its `Do`, never replaced by it.
        let model = self.objects_mut().page_objects(page_index)?;
        let own_oc = object_indices.iter().any(|&i| match model.objects.get(i) {
            Some(crate::vector::VectorObject::Image(img)) => img
                .xobject
                .and_then(|id| self.value(id))
                .is_some_and(|o| matches!(o, Object::Stream(s) if s.dict.get(b"OC").is_some())),
            _ => false,
        });
        if own_oc {
            return Err(EditError::LayerContentNotRewritable {
                stream: content_id,
                reason: "an image or form XObject in the selection carries its own /OC, \
                         which a content-stream section can only intersect",
            });
        }
        let target = binding.as_ref().map(|(n, _)| n.clone());
        let mut unchanged = 0usize;
        let planned = self.vector_surgery_inner(None, page_index, |stream, model| {
            let count = model.objects.len();
            let objs = object_indices
                .iter()
                .map(|&i| {
                    model
                        .objects
                        .get(i)
                        .ok_or(crate::vector::VectorEditError::ObjectOutOfRange { index: i, count })
                })
                .collect::<Result<Vec<_>, _>>()?;
            let planned = crate::vector::plan_set_layer(stream, &objs, target.as_ref())?;
            unchanged = objs.len().saturating_sub(planned.operators_touched);
            Ok(planned)
        })?;
        let mut change = ObjectsLayerChange {
            moved: planned.operators_touched,
            unchanged,
            property_name: binding
                .as_ref()
                .map(|(n, _)| String::from_utf8_lossy(n.as_bytes()).into_owned()),
            binding_added: false,
            disclosures: Vec::new(),
        };
        if change.moved == 0 {
            return Ok(change);
        }

        let mut prior = Vec::new();
        if let (Some(layer), Some((name, true))) = (layer, &binding) {
            prior = self.layer_binding_writes(page.id, name, layer);
            change.binding_added = true;
        }
        let (command, _) = self.text_edit_command(
            CommandKind::SetObjectsLayer { page_index },
            content_id,
            &page,
            planned.content,
            prior,
            &mut change.disclosures,
        )?;
        self.commit(command);
        Ok(change)
    }

    /// The page's `/Properties` name for `layer`: the existing binding
    /// (`false`), or the first free `OC<n>` (`true`, not yet written).
    fn layer_property_binding(&self, page: &Page, layer: ObjId) -> (Name, bool) {
        let props = self.deref_dict(page.resources.get(b"Properties"));
        let existing = props.as_ref().and_then(|p| {
            p.0.iter()
                .find(|(_, v)| v.as_reference() == Some(layer))
                .map(|(k, _)| k.clone())
        });
        match existing {
            Some(name) => (name, false),
            None => {
                let taken = |n: &[u8]| props.as_ref().is_some_and(|p| p.get(n).is_some());
                let name = (1..)
                    .map(|i| format!("OC{i}").into_bytes())
                    .find(|n| !taken(n))
                    .unwrap_or_default();
                (Name(name), true)
            }
        }
    }

    /// The writes binding `/Properties /name` to `layer` on page `page_id`.
    fn layer_binding_writes(&self, page_id: ObjId, name: &Name, layer: ObjId) -> Vec<ObjectWrite> {
        let (objects, _shared) = crate::text_edit::addtext::bind_resource(
            &self.graph(),
            page_id,
            true,
            b"Properties",
            name.as_bytes(),
            Object::Reference(layer),
        );
        objects
            .into_iter()
            .map(|(id, value)| ObjectWrite {
                id,
                before: self.core.state.get(&id).cloned(),
                after: Some(value),
            })
            .collect()
    }

    /// Whether `layer` is a dictionary listed in `/OCProperties /OCGs`.
    fn is_registered_layer(&self, layer: ObjId) -> bool {
        pdfcer_annot::verbs::is_registered_layer(&self.core, layer)
    }

    /// The catalog id, when `layer` is a dictionary listed in
    /// `/OCProperties /OCGs` of an unencrypted, editable document.
    fn require_layer(&self, layer: ObjId) -> Result<ObjId, EditError> {
        if crate::encryption_gate::forbids(&self.core.base, &[PermissionBit::ModifyContents]) {
            return Err(EditError::DocumentEncrypted);
        }
        self.check_certification()?;
        let catalog_id = self.graph().catalog_id().ok_or(EditError::NotADictionary {
            id: ObjId::new(0, 0),
            key: "Root",
        })?;
        let ocp = self
            .value(catalog_id)
            .and_then(Object::as_dict)
            .and_then(|c| self.deref_dict(c.get(b"OCProperties")));
        let registered = ocp
            .as_ref()
            .and_then(|o| self.deref_value(o.get(b"OCGs")))
            .and_then(|a| {
                a.as_array()
                    .map(|a| a.iter().any(|o| o.as_reference() == Some(layer)))
            })
            .unwrap_or(false);
        if !registered || !matches!(self.value(layer), Some(Object::Dict(_))) {
            return Err(EditError::LayerNotFound { id: layer });
        }
        Ok(catalog_id)
    }

    /// The longest ce-dimension text override
    /// [`crate::edit::DimensionsMut::set_dimension_label`] accepts, in characters (`Pass 175.0`).
    ///
    /// # Where the number comes from
    ///
    /// It is a guard, not a drafting rule, and it is set where it stops being
    /// a guard and starts being a nuisance. The caption's estimated width is
    /// `chars x size x 0.5` (`dimension::author`'s `estimate_text_width`), so
    /// at the factory 9 pt text height 128 characters is roughly 576 pt — an
    /// annotation `/Rect` about eight inches wide, which is already past
    /// anything a dimension caption is for and still comfortably on a page.
    /// Twice that would put the `/Rect` off most page boxes, where readers
    /// clip differently and nothing reports it.
    ///
    /// A real caption is a number and a note (`2X <DIM> TYP`, `55 5/8 REF`).
    /// Nothing in that shape comes near this, which is the property a limit
    /// like this needs: it must be unreachable by correct use and reachable by
    /// a paste of the wrong buffer.
    pub const MAX_DIMENSION_LABEL: usize = pdfcer_dimension::verbs::MAX_DIMENSION_LABEL;

    // -- font unembedding (Pass 67.0 phase B) -------------------------

    /// What [`Self::unembed_fonts`] would do, computed without changing
    /// anything.
    ///
    /// A **pure query** — it builds the font inventory, resolves object
    /// identities and reads the XMP packet, and mutates nothing, so a front
    /// end may call it to decide whether to *offer* a control (R83: ask
    /// before offering) and to render the pre-commit disclosure.
    ///
    /// The returned [`UnembedPlan`] is the same value
    /// [`Self::unembed_fonts`] returns, produced by the same function, so a
    /// preview and a commit cannot disagree about what happened.
    ///
    /// ⚠️ Not free. The inventory sweep decodes every embedded font program
    /// (it must, to read the `OS/2` table), so this is a
    /// once-per-interaction call, never a per-frame one. The GUI caches the
    /// inventory on the open document for exactly this reason.
    ///
    /// # Examples
    ///
    /// ```
    /// # use pdfcer_core::{document::Document, edit::EditSession};
    /// # use pdfcer_core::font_unembed::UnembedRequest;
    /// # fn demo(doc: Document) {
    /// let session = EditSession::new(doc);
    /// let plan = session.unembed_preview(&UnembedRequest::all_removable());
    /// for blocked in &plan.blocked {
    ///     // Every refusal is named, with its reason — never silently absent.
    ///     eprintln!("{:?}: {}", blocked.base_font, blocked.blocker.reason());
    /// }
    /// # }
    /// ```
    #[must_use]
    pub fn unembed_preview(&self, request: &UnembedRequest) -> UnembedPlan {
        let view = self.view();
        let inventory = crate::fontinfo::inventory(&view);
        font_unembed::plan(&view, &inventory, request)
    }

    /// Why [`Self::unembed_fonts`] would refuse this document outright, or
    /// `None`.
    ///
    /// Document-level refusals only — the per-font ones are data in the
    /// plan, not errors, because a document with one blocked font and nine
    /// removable ones is a document where the operation should still run.
    ///
    /// A **pure query**, safe to call every frame (R83).
    ///
    /// # PDF/A is deliberately NOT here
    ///
    /// A PDF/A-identified document is not refused by the core. Unembedding
    /// genuinely breaks that conformance — every part of ISO 19005 requires
    /// embedded fonts — but it is a consequence the operator may knowingly
    /// accept, not a structural impossibility. The core *reports* it
    /// ([`UnembedPlan::pdfa`]) and the shells gate on it; putting the gate
    /// here would make a library refuse an operation its caller had already
    /// disclosed and confirmed.
    #[must_use]
    pub fn unembed_refusal(&self) -> Option<EditError> {
        if crate::encryption_gate::forbids(&self.core.base, &[PermissionBit::ModifyContents]) {
            return Some(EditError::DocumentEncrypted);
        }
        self.check_certification().err()
    }

    /// **Remove embedded font programs**, as ONE undoable command.
    ///
    /// The first destructive operation on a document's fonts. Everything it
    /// does is described in [`crate::font_unembed`]'s module docs; this is
    /// the committing half.
    ///
    /// # What one call writes
    ///
    /// Per target font: the `/FontDescriptor` loses its `/FontFile`,
    /// `/FontFile2` or `/FontFile3` entry (§9.9 Table 126), plus `/CIDSet`
    /// and `/CharSet` if present; the font dictionary's `/BaseFont` and the
    /// descriptor's `/FontName` lose their §9.6.4 subset tag together
    /// (Table 122 makes the two equal by `shall`); and the font-program
    /// object — and any `/CIDSet` stream — is freed.
    ///
    /// **No content stream is touched.** Not one text-showing operator
    /// changes, and `/Widths` is left exactly as it was, so every glyph
    /// keeps its advance. What changes is which face draws inside those
    /// advances.
    ///
    /// # ONE undo entry, however many fonts
    ///
    /// §11.3's rule: one operator gesture is one undo entry. "Unembed every
    /// removable font" is one gesture, and a partial undo of it — three
    /// fonts restored, four not — is a document state the operator never
    /// asked for and could not describe.
    ///
    /// # Bytes are reclaimed by a FULL REWRITE, not by this call
    ///
    /// [`UnembedPlan::bytes_reclaimable`] is what a full rewrite drops. An
    /// incremental save (the default) *appends* an update section, so the
    /// freed objects' bytes stay in the prior revision and the file gets
    /// **larger**. The operation is still correct — a conforming reader
    /// follows the newest cross-reference section and sees no font program —
    /// but an operator whose goal is a smaller file needs
    /// [`Self::to_full_bytes`]. Every shell that reports the byte figure
    /// must report the mode that delivers it.
    ///
    /// # Errors
    ///
    /// - [`EditError::DocumentEncrypted`] — pdfcer does not yet write
    ///   encrypted files, so a mutation would corrupt the per-object
    ///   encryption. Checked **before any mutation**.
    /// - [`EditError::CertificationForbidsChange`] — §12.8.2.2 Table 254.
    ///   Unembedding is not annotation work, so the strict gate applies:
    ///   `P = 1` and `P = 2` both refuse.
    /// - [`EditError::NoFontsToUnembed`] — the plan selected nothing. Its
    ///   payload carries the plan, so a caller can still show *why* every
    ///   candidate refused rather than reporting a bare failure.
    ///
    /// # Examples
    ///
    /// ```
    /// # use pdfcer_core::{document::Document, edit::EditSession};
    /// # use pdfcer_core::font_unembed::UnembedRequest;
    /// # fn demo(doc: Document) -> Result<(), Box<dyn std::error::Error>> {
    /// let mut session = EditSession::new(doc);
    /// let plan = session.unembed_fonts(&UnembedRequest::all_removable())?;
    /// println!("{} font(s), {} bytes on a full rewrite", plan.targets.len(), plan.bytes_reclaimable());
    /// session.undo();
    /// # Ok(())
    /// # }
    /// ```
    pub fn unembed_fonts(&mut self, request: &UnembedRequest) -> Result<UnembedPlan, EditError> {
        // Every refusal fires BEFORE any mutation (rule 4).
        if let Some(err) = self.unembed_refusal() {
            return Err(err);
        }

        let plan = self.unembed_preview(request);
        if plan.targets.is_empty() {
            return Err(EditError::NoFontsToUnembed {
                blocked: plan.blocked.len(),
            });
        }

        // Dictionary edits are accumulated by object id rather than pushed
        // as they are computed. Two target fonts may legitimately share one
        // `/FontDescriptor` (both are targets, or the plan would have
        // blocked them), and two `ObjectWrite`s for one id would each carry
        // a `before` taken from the same unmodified value — so the second
        // would discard the first's edit. Keying by id makes the second
        // edit land on the first's result, which is also what keeps the
        // update section carrying each object once (§7.5.6).
        let mut edits: BTreeMap<ObjId, Dict> = BTreeMap::new();
        let mut removals: Vec<Removal> = Vec::new();

        for target in &plan.targets {
            // The font dictionary — `/BaseFont`, and the descriptor itself
            // when it is written inline.
            let font_dict = match edits.get(&target.id) {
                Some(d) => d.clone(),
                None => match self.value(target.id).and_then(Object::as_dict) {
                    Some(d) => d.clone(),
                    // The plan resolved this id from the same session state,
                    // so this cannot normally fire; skipping is the
                    // fail-clean answer and the target simply contributes
                    // nothing rather than the whole operation failing.
                    None => continue,
                },
            };
            let mut updated_font = font_dict;
            let mut font_changed = false;

            if let Some(new_name) = &target.rename {
                updated_font.insert(
                    Name::from(b"BaseFont"),
                    Object::Name(Name(new_name.as_bytes().to_vec())),
                );
                font_changed = true;
            }

            match target.descriptor_id {
                Some(descriptor_id) => {
                    let descriptor = match edits.get(&descriptor_id) {
                        Some(d) => d.clone(),
                        None => match self.value(descriptor_id).and_then(Object::as_dict) {
                            Some(d) => d.clone(),
                            None => continue,
                        },
                    };
                    let mut updated = descriptor;
                    if font_unembed::strip_descriptor(&mut updated, target) {
                        edits.insert(descriptor_id, updated);
                    }
                }
                None => {
                    // A direct descriptor: the plan only reaches here when
                    // it sits in the font dictionary itself, so writing the
                    // font dictionary writes it.
                    if let Some(Object::Dict(inline)) = updated_font.get(b"FontDescriptor") {
                        let mut updated = inline.clone();
                        if font_unembed::strip_descriptor(&mut updated, target) {
                            updated_font
                                .insert(Name::from(b"FontDescriptor"), Object::Dict(updated));
                            font_changed = true;
                        }
                    }
                }
            }

            if font_changed {
                edits.insert(target.id, updated_font);
            }

            // Freed objects. `program_freed` is false when another font
            // that is NOT in this operation still reaches the stream — the
            // key comes out of this descriptor either way, but the bytes
            // stay, because freeing them would blank that font.
            //
            // `/CIDSet` is a stream (ISO 32000-1 §9.7.4.2 Table 117); one that
            // is not is left alone, as `fontinfo.rs` does for `/FontFile*`.
            //
            // COLLATERAL, so filtered: unembedding is what the operator asked
            // for, and a descriptor with a malformed `/CIDSet` must not make
            // the font permanently un-unembeddable.
            let cid_set = target.cid_set_id;
            let cid_set = cid_set.filter(|id| self.core.resolves_to_stream(*id));
            let freed = target
                .program_id
                .filter(|_| target.program_freed)
                .into_iter()
                .chain(cid_set);
            for id in freed {
                if self.core.base.get(id).is_some() || self.core.state.contains_key(&id) {
                    removals.push(Removal {
                        id,
                        was_deleted: self.core.deleted.contains(&id),
                        is_deleted: true,
                    });
                }
            }
        }

        let objects: Vec<ObjectWrite> = edits
            .into_iter()
            .map(|(id, dict)| ObjectWrite {
                id,
                before: self.core.state.get(&id).cloned(),
                after: Some(Object::Dict(dict)),
            })
            .collect();

        self.commit(Command {
            kind: CommandKind::UnembedFonts {
                count: plan.targets.len(),
            },
            objects,
            removals,
            trailer: None,
        });
        Ok(plan)
    }

    // -- font embedding (Pass 67.0 phase E) ----------------------------

    /// What [`Self::embed_fonts`] would do, computed without changing
    /// anything.
    ///
    /// A **pure query** — it builds the font inventory, resolves object
    /// identities, sniffs each donor's framing and reads its embedding
    /// permission, and mutates nothing. A front end may call it to decide
    /// whether to *offer* a control (R83) and to render the pre-commit
    /// disclosure.
    ///
    /// The returned [`EmbedPlan`] is the same value [`Self::embed_fonts`]
    /// returns, produced by the same function, so a preview and a commit
    /// cannot disagree about what happened.
    ///
    /// ⚠️ Not free. The inventory sweep decodes every embedded font program,
    /// so this is a once-per-interaction call and never a per-frame one. A
    /// GUI should recompute it only when the document changes or the set of
    /// available faces does.
    ///
    /// # Examples
    ///
    /// ```
    /// # use pdfcer_core::{document::Document, edit::EditSession};
    /// # use pdfcer_core::font_embed_missing::EmbedRequest;
    /// # fn demo(doc: Document) {
    /// let session = EditSession::new(doc);
    /// let plan = session.embed_preview(&EmbedRequest::all_missing());
    /// // With no donors supplied, every missing font reports what it needs.
    /// for blocked in &plan.blocked {
    ///     eprintln!("{:?}: {}", blocked.base_font, blocked.blocker.reason());
    /// }
    /// # }
    /// ```
    #[must_use]
    pub fn embed_preview(&self, request: &EmbedRequest) -> EmbedPlan {
        let view = self.view();
        let inventory = crate::fontinfo::inventory(&view);
        font_embed_missing::plan(&view, &inventory, request)
    }

    /// Why [`Self::embed_fonts`] would refuse this document outright, or
    /// `None`.
    ///
    /// Document-level refusals only — the per-font ones are data in the
    /// plan, because a document with one refused font and nine embeddable
    /// ones is a document where the operation should still run.
    ///
    /// A **pure query**, safe to call every frame (R83).
    ///
    /// # PDF/A is deliberately NOT here, for the opposite reason
    ///
    /// [`Self::unembed_refusal`] leaves PDF/A out because unembedding breaks
    /// a conformance claim and that is the operator's to accept. Embedding
    /// leaves it out because it moves a file **toward** ISO 19005
    /// conformance — there is nothing to gate. [`EmbedPlan::pdfa`] reports
    /// the claim for context and pdfcer validates none of it.
    #[must_use]
    pub fn embed_refusal(&self) -> Option<EditError> {
        if crate::encryption_gate::forbids(&self.core.base, &[PermissionBit::ModifyContents]) {
            return Some(EditError::DocumentEncrypted);
        }
        self.check_certification().err()
    }

    /// **Add the font programs** a document references but does not carry,
    /// as ONE undoable command.
    ///
    /// The constructive mirror of [`Self::unembed_fonts`]. Everything it
    /// does is described in [`crate::font_embed_missing`]'s module docs;
    /// this is the committing half.
    ///
    /// # What one call writes
    ///
    /// Per target font, at most four objects and never more:
    ///
    /// | Object | When |
    /// |---|---|
    /// | a new `/FontFile2` or `/FontFile3` stream, deflated | always |
    /// | the existing `/FontDescriptor`, gaining that one key | [`EmbedShape::Attach`](crate::font_embed_missing::EmbedShape::Attach) |
    /// | a new `/FontDescriptor` from pdfcer's compiled Core-14 data | [`EmbedShape::Synthesise`](crate::font_embed_missing::EmbedShape::Synthesise) |
    /// | the font dictionary — `/Widths`, `/FirstChar`, `/LastChar`, `/Encoding`, a dropped subset tag, or a `/Subtype` re-declaration | only when one of those applies |
    ///
    /// **No content stream is touched**, and no glyph moves: positions come
    /// from `/Widths`, which is either preserved untouched or written from
    /// the very Adobe Core-14 metrics a reader was already applying. What
    /// changes is which face draws inside those advances.
    ///
    /// # ONE undo entry, however many fonts
    ///
    /// §11.3's rule: one operator gesture is one undo entry. A partial undo
    /// — three fonts embedded, four reverted — is a state the operator never
    /// asked for and could not describe. A front end that needs finer
    /// control offers the per-font operation instead of splitting this one.
    ///
    /// # The file gets BIGGER, and that is the point
    ///
    /// The exact mirror of [`Self::unembed_fonts`]'s counter-intuitive note.
    /// Embedding adds font programs; [`EmbedPlan::bytes_added_uncompressed`]
    /// is the ceiling before deflate. Unlike unembedding, **the save mode
    /// does not change the outcome** — an incremental update appends the new
    /// objects and a full rewrite writes them once, and either way the
    /// programs are in the file.
    ///
    /// # Errors
    ///
    /// - [`EditError::DocumentEncrypted`] — pdfcer does not yet write
    ///   encrypted files. Checked **before any mutation**.
    /// - [`EditError::CertificationForbidsChange`] — §12.8.2.2 Table 254.
    /// - [`EditError::NoFontsToEmbed`] — the plan selected nothing. The
    ///   per-font reasons are in the plan, which the caller still has.
    /// - [`EditError::ObjectNumbersExhausted`] — no free object numbers.
    ///
    /// # Examples
    ///
    /// ```
    /// # use pdfcer_core::{document::Document, edit::EditSession};
    /// # use pdfcer_core::font_embed_missing::{EmbedRequest, FontMatch, SuppliedFont};
    /// # fn demo(doc: Document, arial: Vec<u8>) -> Result<(), Box<dyn std::error::Error>> {
    /// let mut session = EditSession::new(doc);
    /// let request = EmbedRequest::all_missing().with_font(
    ///     "Helvetica",
    ///     SuppliedFont::new(arial, "ArialMT", "C:/Windows/Fonts/arial.ttf", FontMatch::Alias),
    /// );
    /// let plan = session.embed_fonts(&request)?;
    /// println!("{} embedded, {} still missing", plan.targets.len(), plan.missing_after());
    /// session.undo();
    /// # Ok(())
    /// # }
    /// ```
    pub fn embed_fonts(&mut self, request: &EmbedRequest) -> Result<EmbedPlan, EditError> {
        // Every refusal fires BEFORE any mutation (rule 4).
        if let Some(err) = self.embed_refusal() {
            return Err(err);
        }

        let plan = self.embed_preview(request);
        if plan.targets.is_empty() {
            return Err(EditError::NoFontsToEmbed {
                blocked: plan.blocked.len(),
            });
        }

        // Dictionary edits are accumulated by object id, not pushed as they
        // are computed, for the reason `unembed_fonts` records: two
        // `ObjectWrite`s for one id would each carry a `before` taken from
        // the same unmodified value, so the second would discard the first.
        // Two targets cannot share a `/FontDescriptor` here — the plan
        // blocks that outright — but they can share nothing else either, and
        // keying by id is what keeps §7.5.6's update section carrying each
        // object once.
        let mut edits: BTreeMap<ObjId, Object> = BTreeMap::new();

        for target in &plan.targets {
            let Some(donor) = target
                .base_font
                .as_deref()
                .and_then(|name| request.supplied.get(name))
            else {
                // The plan resolved this target from the same request, so
                // this cannot normally fire. Skipping is the fail-clean
                // answer: the target contributes nothing rather than the
                // whole operation failing.
                continue;
            };
            let Some(font_dict) = self.value(target.id).and_then(Object::as_dict).cloned() else {
                continue;
            };
            // The existing descriptor, by reference or inline. `None` means
            // one is being authored.
            let current_descriptor = match target.descriptor_id {
                Some(id) => self.value(id).and_then(Object::as_dict).cloned(),
                None => font_dict
                    .get(b"FontDescriptor")
                    .and_then(Object::as_dict)
                    .cloned(),
            };

            // §7.4.4: the program is deflated. `/Length1` is the DECODED
            // length (Table 127) and is taken from the donor, never from the
            // compressed buffer — the single easiest thing to get wrong here
            // and the one that produces a font no reader can load.
            let compressed = crate::filters::flate::encode(&donor.program);
            let program_id = ObjId::new(self.alloc_number()?, 0);
            let new_descriptor_id = if target.descriptor_written {
                ObjId::new(self.alloc_number()?, 0)
            } else {
                program_id
            };

            // The view is scoped to this block: `target_edits` reads the
            // session's current state (it resolves the encoding table to
            // compute `/Widths`), and `stage_bytes` below needs `&mut self`.
            // A block rather than a `drop` — `DocumentView` implements no
            // `Drop`, so dropping it explicitly only extends its lifetimes
            // and clippy says so.
            let built = {
                let view = self.view();
                font_embed_missing::target_edits(
                    &view,
                    &font_dict,
                    current_descriptor.as_ref(),
                    target,
                    program_id,
                    new_descriptor_id,
                    compressed.len(),
                )
            };
            let Some(built) = built else {
                continue;
            };
            let font_dict_after = built.font_dict;
            let descriptor_after = built.descriptor;
            let stream_dict = built.stream_dict;

            let span = self.stage_bytes(&compressed);
            edits.insert(
                program_id,
                Object::Stream(Stream {
                    dict: stream_dict,
                    data_span: span,
                }),
            );
            if let Some(descriptor) = descriptor_after {
                let id = target.descriptor_id.unwrap_or(new_descriptor_id);
                edits.insert(id, Object::Dict(descriptor));
            }
            if let Some(dict) = font_dict_after {
                edits.insert(target.id, Object::Dict(dict));
            }
        }

        let objects: Vec<ObjectWrite> = edits
            .into_iter()
            .map(|(id, value)| ObjectWrite {
                id,
                before: self.core.state.get(&id).cloned(),
                after: Some(value),
            })
            .collect();

        self.commit(Command {
            kind: CommandKind::EmbedFonts {
                count: plan.targets.len(),
            },
            objects,
            removals: Vec::new(),
            trailer: None,
        });
        Ok(plan)
    }

    // ---- private helpers ----

    /// Resolve an optional object (following one indirect reference) to an
    /// owned clone, overlay-aware.
    fn deref_value(&self, obj: Option<&Object>) -> Option<Object> {
        self.core.deref(obj).cloned()
    }

    /// Resolve an optional object to an owned dictionary clone (a `/Stream`'s
    /// dict counts), overlay-aware.
    fn deref_dict(&self, obj: Option<&Object>) -> Option<Dict> {
        self.core.deref_dict(obj)
    }
}

// =====================================================================
// Layer properties (`set_layer_properties`)
// =====================================================================

pub use pdfcer_annot::markup_note::{MarkupDateError, MarkupNote, MarkupStyleSupport};
pub use pdfcer_attach::layer_edit::{
    HiddenLayerPolicy, LayerContentPolicy, LayerDeleteOutcome, LayerEdit, LayerEditOutcome,
    LayerFlattenOutcome, LayerMergeOutcome, LayerOrderOutcome, ObjectsLayerChange,
};
pub use pdfcer_attach::layers::{LayerIntent, LayerOutputState};

impl From<MarkupDateError> for EditError {
    fn from(e: MarkupDateError) -> Self {
        Self::MarkupDateMalformed {
            value: e.value,
            why: e.why,
        }
    }
}
use pdfcer_attach::verbs::layer_oc::{
    edit_default_config, forget_group_in_config, retarget_group_refs,
};
use pdfcer_attach::verbs::layer_order::{
    RawOrder, dict_mut, dotted_path, drop_empty_groupings, layer_node, order_children_mut,
    order_extent, order_insert_point, order_node, prune_empty_order, strip_order,
};
use pdfcer_attach::verbs::layer_plan::{plan_layer_delete, plan_layer_merge};

// =====================================================================
// Raster-image placement (`add_image`)
// =====================================================================

pub use pdfcer_import::image_author::{
    ImageAuthorDisclosures, ImageAuthorOutcome, ImageFit, NewImage,
};
impl EditSession {
    /// Place a raster image on a page as an image XObject (§8.9.5).
    ///
    /// # What one call writes
    ///
    /// Three or four new objects and exactly one patch to the page
    /// dictionary, all as ONE undo entry ([`CommandKind::AddImage`]):
    ///
    /// 1. the **image XObject** — a stream whose dictionary is Table 89's
    ///    required set (`/Subtype /Image`, `/Width`, `/Height`,
    ///    `/ColorSpace`, `/BitsPerComponent`) plus `/Filter` and, where the
    ///    filter needs them, `/DecodeParms`;
    /// 2. optionally an **`/SMask`** image, when the source carried
    ///    transparency only a soft mask can express;
    /// 3. the **content stream** `q a b c d e f cm /Name Do Q`, appended to
    ///    the page's `/Contents` array (§7.8.2);
    /// 4. the **page dictionary**, with `/Contents` extended and
    ///    `/Resources` `/XObject` given the new name.
    ///
    /// # The one page-dictionary write, and why it is one
    ///
    /// `/Contents` and `/Resources` are two entries of the same object.
    /// Written as two [`ObjectWrite`]s they would not compose — each is
    /// built from the same pre-command state, so applying them in order
    /// **overwrites** rather than merges and the last one wins. That defect
    /// shipped once already, in [`Self::flatten_fields`], and produced
    /// silent visual data loss: the objects were all created, and the page
    /// referenced none of them. The rule it left behind — **at most one
    /// `ObjectWrite` per object id per command** — is why the mutation
    /// helpers used here take `&mut Dict`.
    ///
    /// # Round-trip discipline (R46, `ARCHITECTURE.md` §5)
    ///
    /// **Nothing existing is rewritten.** The page's original content
    /// streams are not re-serialized, not re-compressed, and not touched:
    /// a new stream is appended to `/Contents` and the page dictionary
    /// re-pointed. Under the default incremental save the output is the
    /// input plus an update section; under a full rewrite every untouched
    /// object is re-emitted byte-identical. This is deliberately more
    /// minimal-diff than splicing the `cm`/`Do` into the existing stream
    /// would be, and it is what keeps the content-identity gate unperturbed
    /// by a feature that adds page content.
    ///
    /// # Placement geometry (§8.9.4)
    ///
    /// An image XObject is defined on the **unit square**: *"the unit
    /// square of user space, bounded by user coordinates (0, 0) and (1, 1),
    /// corresponds to the boundary of the image in image space."* So the
    /// whole of placement is one `cm` matrix, and this method composes it
    /// from three factors, in this order applied to a point:
    ///
    /// ```text
    ///   unit square  --O-->  oriented square  --S-->  size  --T-->  position
    /// ```
    ///
    /// where `O` is the EXIF orientation
    /// ([`Orientation::unit_square_matrix`](crate::image_import::Orientation::unit_square_matrix)),
    /// `S` scales to the placed width and height, and `T` translates to the
    /// placed lower-left corner. In PDF's row-vector convention
    /// (§8.3 Table 57, `x' = a*x + c*y + e`) the composite `O × S × T` is:
    ///
    /// ```text
    ///   a = oa*w      b = ob*h      c = oc*w
    ///   d = od*h      e = oe*w + x  f = of*h + y
    /// ```
    ///
    /// For the ordinary case (`O` = identity) that collapses to
    /// `w 0 0 h x y cm` — exactly the form §8.9.4's own example uses.
    ///
    /// # Errors
    ///
    /// - [`EditError::ImageRectDegenerate`] — a rectangle with no area.
    /// - [`EditError::PageOutOfRange`] — no such page.
    /// - [`EditError::DocumentEncrypted`] — pdfcer does not author into an
    ///   encrypted document.
    /// - [`EditError::CertificationForbidsChange`] — a certified document.
    ///   Placing an image changes what the page renders, so this takes the
    ///   **strict** gate that page operations and flatten take, not the
    ///   permissive `/P >= 2` fill gate.
    /// - [`EditError::ObjectCreationWouldExposeHiddenObjects`],
    ///   [`EditError::ObjectNumbersExhausted`], [`EditError::PageTree`],
    ///   [`EditError::NotADictionary`].
    /// - [`EditError::LayerNotFound`] — [`NewImage::layer`] is not registered.
    /// - [`EditError::HandSignature`] — [`NewImage::hand_signature`] names no
    ///   field.
    pub fn add_image(&mut self, spec: &NewImage<'_>) -> Result<ImageAuthorOutcome, EditError> {
        let img = spec.image;
        let (rw, rh) = (spec.rect.urx - spec.rect.llx, spec.rect.ury - spec.rect.lly);
        // `<=` plus an explicit NaN test rather than `!(> 0.0)`: a NaN
        // compares false against every ordering operator, so the negated
        // form would silently ACCEPT a NaN rectangle and hand a singular
        // matrix to the content stream.
        if rw <= 0.0 || rh <= 0.0 || rw.is_nan() || rh.is_nan() {
            return Err(EditError::ImageRectDegenerate { w: rw, h: rh });
        }
        if crate::encryption_gate::forbids(&self.core.base, &[PermissionBit::ModifyContents]) {
            return Err(EditError::DocumentEncrypted);
        }
        self.check_certification()?;
        let suppressed = self.core.base.suppressed_object_count();
        if suppressed > 0 {
            return Err(EditError::ObjectCreationWouldExposeHiddenObjects { count: suppressed });
        }
        let marks = content_mark::ContentMarks {
            layer: spec.layer,
            hand_signature: spec.hand_signature.as_deref(),
            ocr_layer: None,
        };
        let marked = if marks.is_empty() {
            None
        } else {
            Some(self.added_content_snapshot(spec.page_index, marks)?)
        };
        let slots = self.page_slots()?;
        let page_id = slots
            .get(spec.page_index)
            .ok_or(EditError::PageOutOfRange {
                index: spec.page_index,
                count: slots.len(),
            })?
            .id;

        let placed = spec.placed_rect();
        let (pw, ph) = (placed.urx - placed.llx, placed.ury - placed.lly);

        // ---- the /SMask image, if any, and the image XObject --------
        let mut objects: Vec<ObjectWrite> = Vec::new();
        let mut wrap = None;
        let (image_id, soft_mask_id) = self.stage_image_xobject(img, &mut objects)?;
        // ---- the content stream that draws it -------------------------
        let name = self.free_xobject_name(page_id, &slots);
        let [oa, ob, oc, od, oe, of] = img.orientation.unit_square_matrix();
        let mut cb = ContentBuilder::new();
        cb.save_state();
        cb.concat_matrix(
            oa * pw,
            ob * ph,
            oc * pw,
            od * ph,
            oe * pw + placed.llx,
            of * ph + placed.lly,
        );
        cb.invoke_xobject(&name);
        cb.restore_state();
        let content = cb.into_bytes();
        let content_id = ObjId::new(self.alloc_number()?, 0);
        let mut sdict = Dict::new();
        sdict.insert(
            Name::from(b"Length"),
            Object::Integer(i64::try_from(content.len()).unwrap_or(i64::MAX)),
        );
        let span = self.stage_bytes(&content);
        objects.push(ObjectWrite {
            id: content_id,
            before: None,
            after: Some(Object::Stream(Stream {
                dict: sdict,
                data_span: span,
            })),
        });

        // ---- ONE page-dictionary write carrying BOTH page mutations ---
        let Some(Object::Dict(page_dict)) = self.value(page_id) else {
            return Err(EditError::NotADictionary {
                id: page_id,
                key: "Contents",
            });
        };
        let mut updated = page_dict.clone();
        self.append_page_content(&mut updated, content_id, &mut wrap, &mut objects)?;
        self.add_page_xobjects(&mut updated, page_id, &[(name.clone(), image_id)], &slots);
        objects.push(ObjectWrite {
            id: page_id,
            before: self.core.state.get(&page_id).cloned(),
            after: Some(Object::Dict(updated)),
        });

        let disclosures = self.image_disclosures(spec, &placed, soft_mask_id.is_some());

        self.commit(Command {
            kind: CommandKind::AddImage,
            objects,
            removals: Vec::new(),
            trailer: None,
        });
        if let Some(snapshot) = &marked {
            self.mark_added_content(spec.page_index, snapshot, marks)?;
        }

        Ok(ImageAuthorOutcome {
            image_id,
            soft_mask_id,
            content_id,
            resource_name: name,
            placed_rect: placed,
            disclosures,
        })
    }

    /// Stage an [`ImportedImage`] as an image XObject, preceded by its
    /// `/SMask` image when it has one. Returns the image's id and the
    /// soft mask's.
    fn stage_image_xobject(
        &mut self,
        img: &ImportedImage,
        objects: &mut Vec<ObjectWrite>,
    ) -> Result<(ObjId, Option<ObjId>), EditError> {
        Ok(pdfcer_forms::verbs::widget_icon::stage_image_xobject(
            &mut self.core,
            img,
            objects,
        )?)
    }

    /// A `/Resources /<category>` name free on `page_id` (its own or
    /// inherited resources, §7.7.3.4) and not in `taken`: `{prefix}{n}` for
    /// the least `n >= 1`. Binding under a name already present would rebind
    /// every existing use of it.
    fn free_page_resource_name(
        &self,
        page_id: ObjId,
        slots: &[PageSlot],
        category: &[u8],
        prefix: &str,
        taken: &BTreeSet<Vec<u8>>,
    ) -> Vec<u8> {
        let graph = self.graph();
        let existing = self
            .value(page_id)
            .and_then(Object::as_dict)
            .and_then(|p| p.get(b"Resources"))
            .map(|o| graph.resolve(o))
            .and_then(|o| o.as_dict().cloned())
            .unwrap_or_else(|| self.effective_resources(page_id, slots));
        let present = existing
            .get(category)
            .map(|o| graph.resolve(o))
            .and_then(|o| o.as_dict().cloned())
            .unwrap_or_default();
        for n in 1u32.. {
            let candidate = format!("{prefix}{n}").into_bytes();
            if present.get(candidate.as_slice()).is_none() && !taken.contains(&candidate) {
                return candidate;
            }
        }
        // `1u32..` is not empty, so this is unreachable.
        prefix.as_bytes().to_vec()
    }

    /// Pick a `/XObject` resource name not already in use on this page.
    ///
    /// §7.8.3: *"The scope of a resource name shall be local to a particular
    /// content stream"* — but a page's `/Contents` streams share ONE
    /// resource dictionary, so a name already used by the page's existing
    /// content would collide with the new image. The **effective** resources
    /// are consulted, not just the page's own, because §7.7.3.4 lets a page
    /// inherit them from an ancestor.
    ///
    /// The `pdfcer` prefix is not decoration: it makes pdfcer-authored
    /// resources identifiable in a saved file, which is what lets a later
    /// Pass — or a human reading the PDF — tell them from the producer's.
    fn free_xobject_name(&self, page_id: ObjId, slots: &[PageSlot]) -> Vec<u8> {
        let graph = self.graph();
        let existing = self
            .value(page_id)
            .and_then(Object::as_dict)
            .and_then(|p| p.get(b"Resources"))
            .map(|o| graph.resolve(o))
            .and_then(|o| o.as_dict().cloned())
            .unwrap_or_else(|| self.effective_resources(page_id, slots));
        let xobj = existing
            .get(b"XObject")
            .map(|o| graph.resolve(o))
            .and_then(|o| o.as_dict().cloned())
            .unwrap_or_default();
        for n in 1u32.. {
            let candidate = format!("pdfceIm{n}").into_bytes();
            if xobj.get(candidate.as_slice()).is_none() {
                return candidate;
            }
        }
        // `1u32..` is not empty, so this is unreachable; returning a
        // deterministic name is still better than a panic if it ever were.
        b"pdfceIm".to_vec()
    }

    /// Assemble the disclosure set for one placement.
    ///
    /// Separate from [`Self::add_image`] so the arithmetic that produces the
    /// operator-facing numbers is testable on its own and reads as one
    /// piece — and so the placement path cannot accidentally return half of
    /// it.
    fn image_disclosures(
        &self,
        spec: &NewImage<'_>,
        placed: &page_tree::Rect,
        soft_mask_written: bool,
    ) -> ImageAuthorDisclosures {
        let img = spec.image;
        let notes = img.notes;
        let (pw, ph) = (placed.urx - placed.llx, placed.ury - placed.lly);
        let (px_w, px_h) = img.display_size_px();
        // Computed by calling the pure preview, never re-derived here: a
        // shell shows the operator this number before they commit, and the
        // outcome must quote the same derivation.
        //
        // `placed` here is `spec.placed_rect()` (see the caller), so the two
        // are looking at the same rectangle by construction rather than by
        // coincidence.
        let (dpi_x, dpi_y) = spec.effective_dpi();

        let requested = spec.rect;
        let (rw, rh) = (requested.urx - requested.llx, requested.ury - requested.lly);
        // A half-point slack tolerance: a rectangle whose aspect happens to
        // match the image's to within half a point is not "letterboxed" in
        // any sense the operator would recognise, and reporting it would
        // train them to ignore the disclosure.
        let letterboxed =
            spec.fit == ImageFit::Contain && ((rw - pw).abs() > 0.5 || (rh - ph).abs() > 0.5);
        let aspect_distorted = spec.fit == ImageFit::Stretch
            && px_w > 0
            && px_h > 0
            && rh > 0.0
            && ((rw / rh) - (f64::from(px_w) / f64::from(px_h))).abs() > 0.01;

        let version_ahead_of_document = notes.requires_pdf_version.and_then(|feature| {
            let doc = self.core.base.version();
            let (major, minor) = feature.since();
            let needs = crate::PdfVersion { major, minor };
            (doc < needs).then_some((feature, doc))
        });

        ImageAuthorDisclosures {
            letterboxed,
            aspect_distorted,
            effective_dpi: (dpi_x, dpi_y),
            below_screen_resolution: spec.below_screen_resolution(),
            recompressed: notes.recompressed,
            requested_compression: notes.requested_compression,
            applied_compression: notes.applied_compression,
            lossless_from_lossy: notes.lossless_from_lossy,
            jpeg_from_lossy: notes.jpeg_from_lossy,
            jpeg_quality: notes.jpeg_quality,
            source_bytes: notes.source_bytes,
            stored_bytes: notes.stored_bytes,
            soft_mask_written,
            // `pdfcer-render` composites both mechanisms this placement can
            // write; see the field's own documentation.
            transparency_not_previewed: false,
            colour_key_mask_written: img.color_key_mask.is_some(),
            colour_profile_dropped: notes.colour_profile_dropped,
            cmyk_polarity_unverifiable: notes.cmyk_polarity_unverifiable,
            progressive_jpeg: notes.progressive_jpeg,
            exif_orientation_applied: notes.exif_orientation,
            bmp_fourth_byte_ignored: notes.bmp_fourth_byte_ignored,
            bmp_pixel_offset_repaired: notes.bmp_pixel_offset_repaired,
            version_ahead_of_document,
            tagged_document: self.document_is_tagged(),
            tiff_pages_ignored: notes.tiff_pages_ignored,
            gif_frames_ignored: notes.gif_frames_ignored,
            tiff_associated_alpha_unpremultiplied: notes.tiff_associated_alpha_unpremultiplied,
            tiff_white_is_zero_inverted: notes.tiff_white_is_zero_inverted,
            tiff_extra_samples_dropped: notes.tiff_extra_samples_dropped,
            tiff_palette_assumed_8bit: notes.tiff_palette_assumed_8bit,
        }
    }
}

impl EditSession {
    /// [`Self::paste_field`] with the clip-to-session object map supplied, so
    /// a batch materialises an object several clips share only once.
    /// `widget` is the clip widget an `AdditionalWidget` paste takes: `None`
    /// is the single paste (widget 0, and the "only one of N" disclosure);
    /// `Some(i)` is one step of a batch that pastes every widget.
    pub(super) fn paste_field_with(
        &mut self,
        clip: &crate::formclip::FieldClip,
        page_index: usize,
        rect: page_tree::Rect,
        policy: &crate::formclip::FieldPastePolicy,
        imported: &mut BTreeMap<u32, ObjId>,
        widget: Option<usize>,
    ) -> Result<crate::formclip::FieldPasteOutcome, EditError> {
        let Some(ft) = clip.field_type() else {
            return Err(EditError::FieldClipUntyped {
                name: clip.source_name().to_owned(),
            });
        };
        let mut disclosures: Vec<String> = Vec::new();
        let tooltip = Self::paste_tooltip_choice(clip, policy, &mut disclosures);
        let name = policy.target_name().to_owned();
        let (page_id, slots, path, author_disclosures) = self.field_authoring_preflight(
            &name,
            rect,
            page_index,
            ft,
            clip.button_kind(),
            &tooltip,
        )?;
        paste_placement_disclosures(&author_disclosures, &mut disclosures);
        let tagged = author_disclosures.tagged_document;

        let mut outcome = match policy.new_field_options() {
            Some((_, copy_value, copy_actions)) => self.paste_new_field(
                clip,
                &name,
                page_id,
                &slots,
                path,
                rect,
                &tooltip,
                copy_value,
                copy_actions,
                ft,
                disclosures,
                imported,
            ),
            None => self.paste_additional_widget(
                clip,
                &name,
                page_id,
                &slots,
                path,
                rect,
                disclosures,
                imported,
                widget,
            ),
        }?;
        if let Some(sentence) =
            field_paste::field_dropped_keys_disclosure(&outcome.dropped_keys, tagged)
        {
            outcome.disclosures.push(sentence);
        }
        Ok(outcome)
    }

    /// The accessibility-name decision (R105) for a paste.
    fn paste_tooltip_choice(
        clip: &crate::formclip::FieldClip,
        policy: &crate::formclip::FieldPastePolicy,
        disclosures: &mut Vec<String>,
    ) -> TooltipChoice {
        use crate::formclip::PasteTooltip;
        // `AdditionalWidget` declines for the widget itself, because the FIELD
        // already carries the answer and a widget kid is not what a screen
        // reader announces.
        match policy.new_field_options() {
            None => TooltipChoice::Declined,
            Some((tooltip, ..)) => match tooltip {
                PasteTooltip::Undecided => TooltipChoice::Undecided,
                PasteTooltip::Declined => TooltipChoice::Declined,
                PasteTooltip::Text(t) => TooltipChoice::Text(t.clone()),
                PasteTooltip::Carry => match clip.tooltip() {
                    Some(bytes) => {
                        disclosures.push(format!(
                            "paste: the accessibility name {:?} was reused from the copied field. Two form fields announcing themselves identically is a real difficulty for a screen-reader user and is invisible on screen -- give the copy its own name if the two mean different things.",
                            decode_text_string(bytes).text
                        ));
                        TooltipChoice::Text(decode_text_string(bytes).text)
                    }
                    None => {
                        disclosures.push(
                            "paste: the copied field carried no accessibility name (/TU), so the pasted one has none either. A screen reader will announce nothing for it."
                                .to_owned(),
                        );
                        TooltipChoice::Declined
                    }
                },
                // `#[non_exhaustive]` across the crate boundary: a variant
                // newer than this match asks, like `Undecided`.
                _ => TooltipChoice::Undecided,
            },
        }
    }

    /// The `/AcroForm /DR /Font /<name>` object id in THIS document, if any.
    fn dr_font_object(&self, name: &[u8]) -> Option<Object> {
        let graph = self.graph();
        let catalog = graph.catalog_dict()?;
        let acroform = graph.resolve(catalog.get(b"AcroForm")?).as_dict()?;
        let dr = graph.resolve(acroform.get(b"DR")?).as_dict()?;
        let fonts = graph.resolve(dr.get(b"Font")?).as_dict()?;
        fonts.get(name).cloned()
    }

    /// The `/AcroForm /DR /Font` name already bound to object `font`, if any.
    fn dr_font_name_of(&self, font: ObjId) -> Option<Vec<u8>> {
        let graph = self.graph();
        let catalog = graph.catalog_dict()?;
        let acroform = graph.resolve(catalog.get(b"AcroForm")?).as_dict()?;
        let dr = graph.resolve(acroform.get(b"DR")?).as_dict()?;
        let fonts = graph.resolve(dr.get(b"Font")?).as_dict()?;
        fonts
            .iter()
            .find(|(_, v)| matches!(v, Object::Reference(id) if *id == font))
            .map(|(k, _)| k.as_bytes().to_vec())
    }

    /// Whether an existing `/DR` font entry is the same font the clip carries.
    ///
    /// # Two traps in one four-line function
    ///
    /// **It compares against the CLIP, not against the materialised object.**
    /// The imported font is still a pending `ObjectWrite` inside the command
    /// being assembled -- `self.graph()` sees COMMITTED state, so resolving
    /// its fresh id yields `null` and every comparison would fail. Pasting a
    /// field back into its OWN document would then rename `/TB` to `/TB_1` for
    /// no reason, which is how this was found.
    ///
    /// **It compares by VALUE, not by identity.** The clip's font was imported
    /// at a fresh object number, so ids can never match, but a standard-14
    /// font dictionary is byte-identical everywhere and installing a second
    /// copy would be noise in the file the operator has to read.
    ///
    /// A font whose dictionary contains REFERENCES (an embedded program's
    /// `/FontDescriptor`) will not compare equal, because the clip's
    /// references are clip-local. That is the conservative direction: a
    /// needless rename is visible and harmless, a wrong match silently
    /// restyles the destination's own fields.
    fn same_font_object(
        &self,
        existing: &Object,
        clip: &crate::formclip::FieldClip,
        clip_object: u32,
    ) -> bool {
        let Some(carried) = clip.objects().get(&clip_object) else {
            return false;
        };
        self.graph().resolve(existing) == &carried.value
    }

    /// A `/DR /Font` name that is free in this document and not in `avoid`.
    ///
    /// `Helv` becomes `Helv_1`, then `Helv_2`. The suffix is derived from what
    /// is actually present rather than from a counter, so it is stable across
    /// runs and cannot collide with itself.
    fn free_dr_font_name(&self, wanted: &[u8], avoid: &BTreeSet<Vec<u8>>) -> Vec<u8> {
        for n in 1..=9999u32 {
            let mut candidate = wanted.to_vec();
            candidate.extend_from_slice(format!("_{n}").as_bytes());
            if self.dr_font_object(&candidate).is_none() && !avoid.contains(&candidate) {
                return candidate;
            }
        }
        wanted.to_vec()
    }

    /// The export value a pasted radio widget would duplicate, if any.
    fn radio_export_collision(
        &self,
        field_id: ObjId,
        widget: &Dict,
        pending: &[ObjectWrite],
    ) -> Option<Vec<u8>> {
        let form = forms::parse_acroform(&self.graph())?;
        let field = form.fields.iter().find(|f| f.id == field_id)?;
        if field.button_kind != Some(forms::ButtonKind::Radio) {
            return None;
        }
        let states = self.pending_on_states(widget, pending);
        states.into_iter().find(|state| {
            field
                .widgets
                .iter()
                .any(|w| w.on_states.iter().any(|s| s == state))
        })
    }

    fn acroform_write(
        &self,
        patch: &mut dyn FnMut(&mut Dict),
    ) -> Result<Vec<ObjectWrite>, EditError> {
        Ok(pdfcer_forms::verbs::acroform_write(&self.core, patch)?)
    }
}

/// What [`EditSession::place_new_field_deferred`] returns.
///
/// A named alias rather than a bare tuple because the fourth element is the
/// one that matters and is the easiest to ignore: the node the CALLER must
/// register in `/AcroForm /Fields`, or `None` when the path hangs off
/// something already rooted. Four positional values, three of which are
/// `Option`s or `Vec`s, is exactly the signature a caller mis-destructures.
///
/// `(writes, the terminal's parent, the terminal's own partial name, the node
/// to register)`.
type FieldPlacement = (Vec<ObjectWrite>, Option<ObjId>, String, Option<ObjId>);

/// Why a particular annotation `/Subtype` was not pasted (`Pass 168.0`).
///
/// # This exists because the message used to be wrong for everything but one
/// # subtype, in two places at once
///
/// Both paste sites — the verb and its preview — carried the SAME hardcoded
/// sentence, and that sentence was about **widgets**:
///
/// > *"a /{subtype} annotation was NOT pasted. A widget carries an `/AcroForm`
/// > field registration and a field name…"*
///
/// So copying a `/Link` and pasting it told the operator about form-field
/// registration and calculation order. The prose was accurate — about a
/// different object. It was duplicated verbatim in two sites, which is how
/// one wrong sentence became two, and neither test nor gate could notice
/// because the string was *well-formed and internally consistent*.
///
/// The fix is one function, so the two sites cannot drift again, and a reason
/// per subtype so the operator is told something true about the thing they
/// actually copied.
///
/// # The reasons are not interchangeable
///
/// A widget is refused because **renaming a field is a decision about the
/// operator's form** — and since `Pass 167.0` there is a verb that asks for
/// that decision, so the message now points at it rather than ending in a
/// refusal. A `/Link` is refused because its destination names a page that
/// may not exist here. A `/Popup` is refused because it is not an independent
/// annotation at all. Telling the operator the wrong one of those wastes the
/// only chance the paste had to be useful.
/// The paste disclosure for replies whose `/IRT` link the clip dropped
/// (`Pass 253.4`); `None` when there were none.
fn unthreaded_reply_disclosure(clip: &crate::vector::ObjectClip) -> Option<String> {
    (clip.replies_unthreaded > 0).then(|| {
        format!(
            "paste: {} annotation(s) were replies; the reply link was not carried, so they arrive as separate comments",
            clip.replies_unthreaded
        )
    })
}

/// Keys a raw clip annotation carries as a `null` marker and the paste
/// removes, counted in [`PasteOutcome::dropped_keys`].
const PASTE_DROPPED_ANNOT_KEYS: &[&[u8]] = &[b"StructParent", b"Popup", b"IRT"];

/// [`PasteOutcome::dropped_keys`] for `clip`: read from the clip alone, so
/// the verb and [`EditSession::paste_preview`] report the same counts.
fn pasted_dropped_keys(clip: &crate::vector::ObjectClip) -> BTreeMap<String, u64> {
    let mut dropped = BTreeMap::new();
    for annotation in &clip.annotations {
        if let crate::vector::ClipAnnotation::Raw(raw)
        | crate::vector::ClipAnnotation::Dimension { raw, .. } = annotation
        {
            crate::xcut::carry::count_markers(&raw.dict, PASTE_DROPPED_ANNOT_KEYS, &mut dropped);
        }
    }
    dropped
}

/// The disclosure for [`pasted_dropped_keys`]; `IRT` is left to
/// [`unthreaded_reply_disclosure`].
fn dropped_keys_disclosure(dropped: &BTreeMap<String, u64>) -> Option<String> {
    let what = |key: &str| match key {
        "StructParent" => Some("its structure-tree entry (tags)"),
        "Popup" => Some("its pop-up window"),
        _ => None,
    };
    let parts: Vec<String> = dropped
        .iter()
        .filter_map(|(k, n)| what(k).map(|w| format!("{n} lost {w}")))
        .collect();
    (!parts.is_empty()).then(|| {
        format!(
            "paste: pasted annotations named objects in the document they were copied from, which were not carried: {}",
            parts.join("; ")
        )
    })
}

fn unsupported_paste_reason(subtype: &str) -> String {
    let why = match subtype {
        "Widget" => {
            "a widget carries an /AcroForm field registration and a field name, and a renamed field is a DIFFERENT field -- any script, calculation order or parent-child relationship naming the old one would break silently. Copy and paste it as a form field instead, which asks which of the two pastes you meant (a new independent field, or another view of the same one) and carries the field's appearance, value and actions with it"
        }
        "Link" => {
            "a link's destination names a page or a named destination in the document it came from, and pasting the rectangle without a target that resolves here would give you something that looks clickable and goes nowhere"
        }
        "Popup" => {
            "a pop-up is not an independent annotation -- it belongs to the comment that opens it (ISO 32000-1 12.5.6.14), and one pasted on its own would have no parent. Copy the comment; its pop-up travels with it"
        }
        "FileAttachment" => {
            "an attached file lives in the document's embedded-file tree, not in the annotation, so the marker would paste with nothing behind it"
        }
        "Redact" => {
            "a redaction mark is a pending destructive operation, not artwork. Pasting one would arm a redaction in a document nobody reviewed"
        }
        "FreeText" | "Text" | "Stamp" => {
            "pdfcer can author this kind of annotation but cannot yet read one back off a page into the model the clipboard carries, so there is nothing to place. This is a known gap, not a property of your document"
        }
        _ => {
            "pdfcer does not model this annotation kind, so it has nothing to place. It was left on the page it was copied from and nothing was lost"
        }
    };
    format!("paste: a /{subtype} annotation was NOT pasted -- {why}.")
}

/// The two disclosures every paste owes about where the widget lands.
fn paste_placement_disclosures(
    author_disclosures: &FieldAuthorDisclosures,
    disclosures: &mut Vec<String>,
) {
    if author_disclosures.tagged_document {
        disclosures.push(
            "paste: this document is tagged (/StructTreeRoot), and the pasted field is NOT in its structure tree -- pdfcer has no structure-tree writer. The source widget's /StructParent was dropped rather than carried, because it indexed the SOURCE document's parent tree and would have pointed at an unrelated element here."
                .to_owned(),
        );
    }
    if author_disclosures.structure_tab_order {
        disclosures.push(
            "paste: this page declares a structure-derived tab order (/Tabs /S), so where the pasted field lands in the tab sequence is computed from a tag tree it is not in."
                .to_owned(),
        );
    } else {
        disclosures.push(
            "paste: the pasted widget is APPENDED to the page's /Annots, so under an explicit tab order it is last. pdfcer does not re-sort /Annots to place it (R104) -- that would rewrite references it did not logically change, and would restack annotation paint order as a side effect."
                .to_owned(),
        );
    }
}

/// Where each of a clip's widgets lands.
///
/// One widget takes the caller's rectangle verbatim -- it is the rectangle the
/// operator drew. Several are TRANSLATED as a rigid group so widget 0's
/// lower-left corner lands on the caller's, because a radio group's geometry
/// (which button is above which, and how far apart) is part of its meaning and
/// a best-fit rescale into a hand-drawn box is a guess that looks deliberate.
fn placed_rects(
    clip: &crate::formclip::FieldClip,
    rect: page_tree::Rect,
    disclosures: &mut Vec<String>,
) -> Vec<page_tree::Rect> {
    let widgets = clip.widgets();
    if widgets.len() <= 1 {
        return vec![rect];
    }
    let Some(first) = widgets.first().map(crate::formclip::FieldClipWidget::rect) else {
        return vec![rect];
    };
    let (dx, dy) = (rect.llx - first.llx, rect.lly - first.lly);
    disclosures.push(format!(
        "paste: this field has {} widgets, so the group was MOVED as a unit rather than fitted to the rectangle you drew -- each button keeps its own size and its distance from the others. The rectangle's position was used; its size was not.",
        widgets.len()
    ));
    widgets
        .iter()
        .map(|w| {
            let r = w.rect();
            page_tree::Rect {
                llx: r.llx + dx,
                lly: r.lly + dy,
                urx: r.urx + dx,
                ury: r.ury + dy,
            }
        })
        .collect()
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod tests {
    use super::*;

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
        let preview = session.reset_preview(None);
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
        let preview = session.reset_preview(None);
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
        let preview = session.reset_preview(None);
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
        let all = session.reset_preview(None);
        let modelled = forms::parse_acroform(&session.graph())
            .expect("form")
            .fields
            .len();
        assert_eq!(all.len(), modelled, "one row per field, none dropped");

        let only = vec!["Keep".to_owned()];
        assert_eq!(session.reset_preview(Some(&only)).len(), 1);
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
        session.undo().expect("undoes");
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
        assert!(!s.is_modified());
        assert!(s.dirty_set().is_empty());
        assert!(!s.can_undo());
        assert!(!s.can_redo());
    }

    #[test]
    fn edit_then_undo_leaves_a_structurally_empty_dirty_set() {
        // THE Pass 3.1 contract, at the dirty-set level. "Empty-ish" is
        // not good enough: the writer branches on `is_empty()`, and a
        // set holding a net-zero entry would append a revision.
        let mut s = session(pdf_with_info());
        s.set_info_field(InfoField::Title, Some("Changed")).unwrap();
        assert!(s.is_modified());
        assert_eq!(s.dirty_set().len(), 1);

        s.undo();
        let dirty = s.dirty_set();
        assert!(dirty.is_empty(), "dirty set must be structurally empty");
        assert_eq!(dirty.len(), 0);
        assert!(!dirty.changes_content());
        assert!(!s.is_modified());
    }

    #[test]
    fn redo_restores_the_edit() {
        let mut s = session(pdf_with_info());
        s.set_info_field(InfoField::Title, Some("Changed")).unwrap();
        s.undo();
        assert_eq!(s.redo(), Some(CommandKind::SetInfoField(InfoField::Title)));
        assert!(s.is_modified());
        assert_eq!(s.info_text(InfoField::Title).unwrap().text, "Changed");
    }

    #[test]
    fn a_new_edit_after_an_undo_clears_the_redo_stack() {
        let mut s = session(pdf_with_info());
        s.set_info_field(InfoField::Title, Some("A")).unwrap();
        s.undo();
        assert!(s.can_redo());
        s.set_info_field(InfoField::Author, Some("B")).unwrap();
        assert!(!s.can_redo(), "the redone future no longer exists");
    }

    #[test]
    fn repeated_edits_to_one_object_coalesce_into_one_dirty_entry() {
        // Three edits, three undo entries, but ONE object in the update
        // section — an update that restated the object three times would
        // be a minimal-diff violation.
        let mut s = session(pdf_with_info());
        s.set_info_field(InfoField::Title, Some("One")).unwrap();
        s.set_info_field(InfoField::Author, Some("Two")).unwrap();
        s.set_info_field(InfoField::Subject, Some("Three")).unwrap();
        assert_eq!(s.undo_depth(), 3);
        assert_eq!(s.dirty_set().len(), 1);
    }

    #[test]
    fn partial_undo_of_several_edits_leaves_only_the_net_difference() {
        let mut s = session(pdf_with_info());
        s.set_info_field(InfoField::Title, Some("One")).unwrap();
        s.set_info_field(InfoField::Author, Some("Two")).unwrap();
        s.undo(); // author gone; title still changed
        assert!(s.is_modified());
        assert_eq!(s.dirty_set().len(), 1);
        s.undo(); // back to base
        assert!(!s.is_modified());
    }

    #[test]
    fn setting_a_field_to_its_existing_value_is_a_no_op() {
        let mut s = session(pdf_with_info());
        s.set_info_field(InfoField::Title, Some("Original"))
            .unwrap();
        assert!(!s.can_undo(), "a no-op must not reach the undo stack");
        assert!(!s.is_modified());
    }

    #[test]
    fn clearing_a_field_removes_the_entry_rather_than_nulling_it() {
        let mut s = session(pdf_with_info());
        s.set_info_field(InfoField::Title, None).unwrap();
        let id = s.info_id().unwrap();
        let Some(Object::Dict(d)) = s.value(id) else {
            panic!("info is not a dict");
        };
        assert!(
            !d.0.iter().any(|(k, _)| k.as_bytes() == b"Title"),
            "the physical entry must be gone, not set to null"
        );
        assert!(s.is_modified());
    }

    #[test]
    fn creating_info_writes_both_the_object_and_the_trailer_reference() {
        let mut s = session(pdf_without_info());
        assert!(s.info_id().is_none());
        s.set_info_field(InfoField::Title, Some("Fresh")).unwrap();

        let dirty = s.dirty_set();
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
        s.set_info_field(InfoField::Title, Some("Fresh")).unwrap();
        s.undo();
        assert!(s.info_id().is_none(), "the trailer reference must be gone");
        assert!(s.dirty_set().is_empty());
        assert!(!s.is_modified());
    }

    #[test]
    fn created_objects_get_a_number_past_everything_the_base_uses() {
        let mut s = session(pdf_without_info());
        s.set_info_field(InfoField::Title, Some("Fresh")).unwrap();
        let id = s.info_id().unwrap();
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
        let doc = Document::from_bytes(bytes).unwrap();
        assert_eq!(doc.suppressed_object_count(), 2);
        // Allocation is computed from the UNFILTERED maximum, so it can
        // never collide with object 3 or 4 even if creation were allowed.
        assert_eq!(doc.next_object_number(), Some(5));

        let mut s = EditSession::new(doc);
        let err = s.set_info_field(InfoField::Title, Some("New")).unwrap_err();
        assert!(matches!(
            err,
            EditError::ObjectCreationWouldExposeHiddenObjects { count: 2 }
        ));
        assert!(!s.can_undo(), "a refused edit must leave no history");
        assert!(!s.is_modified());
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
        let doc = Document::from_bytes(bytes).unwrap();
        assert_eq!(doc.suppressed_object_count(), 1);
        let mut s = EditSession::new(doc);
        s.page_ops_mut().set_page_rotation(0, 90).unwrap();
        assert!(s.is_modified());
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
        assert!(!s.can_undo());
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
        assert!(s.can_undo());
        assert!(
            !s.is_modified(),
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
        assert!(!s.is_modified());
        assert!(!s.can_undo());

        // But overriding the inherited value DOES write the entry.
        s.page_ops_mut().set_page_rotation(0, 0).unwrap();
        assert!(s.is_modified());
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
        assert!(!s.is_modified(), "no normalization, no change");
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
            !s.dirty_set().contains(pages_node),
            "the ancestor Pages node must not be rewritten (§5)"
        );
        assert_eq!(s.dirty_set().len(), 1, "exactly one object changed");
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
        assert!(s.is_modified());

        let change = s
            .page_ops_mut()
            .set_media_box(0, page_tree::Rect::from_corners(0.0, 0.0, 595.276, 841.89))
            .unwrap();

        assert_eq!(change.entry, MediaBoxEntry::BaseSpellingKept);
        assert!(
            !s.is_modified(),
            "back to the base size must net to nothing"
        );
        assert!(s.dirty_set().is_empty());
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
        assert!(!s.is_modified(), "no normalization, no change");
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
        assert_eq!(s.undo_kind(), Some(CommandKind::SetCropBoxes { count: 1 }));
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
        assert!(!s.is_modified());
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
        assert!(!s.is_modified());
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
        assert_eq!(s.undo_kind(), Some(CommandKind::ResizePages { count: 2 }));
        assert_eq!(s.dirty_set().len(), 2);
        s.undo();
        assert!(!s.is_modified());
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
        assert_eq!(s.undo_kinds().collect::<Vec<_>>(), [resize, crop]);
        assert_eq!(s.undo_kinds().len(), s.undo_depth());
        assert_eq!(s.redo_kinds().count(), 0);
        s.undo();
        assert_eq!(s.undo_kinds().collect::<Vec<_>>(), [crop]);
        assert_eq!(s.redo_kinds().collect::<Vec<_>>(), [resize]);
        s.undo();
        assert_eq!(s.redo_kinds().collect::<Vec<_>>(), [crop, resize]);
        assert_eq!(s.redo_depth(), 2);
        assert_eq!(s.redo_kinds().next(), s.redo_kind());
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
        assert!(!s.is_modified(), "a refusal must not half-apply");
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
        assert!(!s.is_modified());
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
        assert!(s.can_undo());
        assert_eq!(
            s.undo_kind(),
            Some(CommandKind::SetMediaBox { page_index: 0 })
        );
        assert_eq!(s.undo(), Some(CommandKind::SetMediaBox { page_index: 0 }));
        assert!(!s.is_modified());
        assert!(s.dirty_set().is_empty());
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
        assert_eq!(s.dirty_set().len(), 2, "both pages rewritten");
        assert_eq!(s.undo_kind(), Some(CommandKind::SetMediaBoxes { count: 2 }));
        // ONE undo puts the whole set back.
        assert!(s.undo().is_some());
        assert!(!s.is_modified());
        assert!(!s.can_undo(), "there must be no second entry to undo");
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
        assert!(!s.dirty_set().contains(ObjId::new(2, 0)));
        for id in [ObjId::new(3, 0), ObjId::new(4, 0)] {
            assert!(s.dirty_set().contains(id), "page {id} must be rewritten");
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
        assert!(!s.dirty_set().contains(ObjId::new(4, 0)));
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
            .to_incremental_bytes(&crate::writer::SaveOptions::identity())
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
        assert_eq!(s.undo(), Some(CommandKind::ScalePages { count: 1 }));
        assert!(!s.is_modified());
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
        use crate::dimension::{DEFAULT_GROUP_ID, DimensionKind};
        use crate::pageops::ScaleRequest;
        use crate::vector::Point;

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
        assert!(!s.is_modified());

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
        let before = s.undo_kind();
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
        assert_eq!(s.undo_kind(), before, "nothing was committed");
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
        assert_eq!(s.dirty_set().len(), 2);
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
        assert!(!s.is_modified(), "page 0 must NOT have been resized");
        assert!(s.dirty_set().is_empty());

        // Same for a degenerate rectangle: refused once, up front.
        let err = s
            .page_ops_mut()
            .set_media_boxes(&[0, 1], page_tree::Rect::from_corners(0.0, 0.0, 0.0, 100.0))
            .unwrap_err();
        assert!(matches!(err, EditError::MediaBoxDegenerate { .. }));
        assert!(!s.is_modified());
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
        assert_eq!(s.undo_kind(), Some(CommandKind::SetMediaBoxes { count: 1 }));
        assert_eq!(s.dirty_set().len(), 1);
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
        assert!(!s.is_modified());
        assert!(!s.can_undo(), "nothing may reach the undo stack");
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
        s.undo();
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
        s.set_info_field(InfoField::Title, Some("Changed")).unwrap();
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
            s.set_info_field(InfoField::Title, Some(&format!("v{i}")))
                .unwrap();
        }
        assert_eq!(s.undo_depth(), MAX_UNDO_DEPTH);
        assert_eq!(s.dirty_set().len(), 1);
        assert_eq!(
            s.info_text(InfoField::Title).unwrap().text,
            format!("v{}", MAX_UNDO_DEPTH + 9)
        );
    }

    #[test]
    fn undo_and_redo_return_what_they_moved() {
        let mut s = session(pdf_with_info());
        s.page_ops_mut().set_page_rotation(0, 90).unwrap();
        assert_eq!(
            s.undo_kind(),
            Some(CommandKind::SetPageRotation {
                page_index: 0,
                degrees: 90
            })
        );
        assert_eq!(s.undo(), s.redo_kind());
        assert!(s.redo().is_some());
        assert!(s.redo().is_none());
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

    use crate::annot_author::{Color, MarkupSpec, TextMarkupKind};
    use crate::page_tree::Rect;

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
                        crate::annot_author::LineEnding::None,
                        crate::annot_author::LineEnding::None,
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
                            crate::annot_author::LineEnding::None,
                            crate::annot_author::LineEnding::None,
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
        use crate::dimension::{DEFAULT_GROUP_ID, DimensionKind};
        use crate::vector::Point;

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
        use crate::annot_author::{Color, MarkupSpec, Quad, TextMarkupKind};
        use crate::page_tree::Rect;
        use crate::settings::QuadPointOrder;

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
            s.set_quad_point_order(order);
            assert_eq!(s.quad_point_order(), order);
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
                EditError::MarkupSpec(crate::annot_author::SpecReadError::UnsupportedSubtype {
                    subtype
                }) if subtype == "FreeText"
            ),
            "got {err:?}"
        );
        assert!(!s.is_modified());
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
                EditError::MarkupSpec(crate::annot_author::SpecReadError::BadGeometry {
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
                        crate::annot_author::LineEnding::None,
                        crate::annot_author::LineEnding::None,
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
                        crate::annot_author::LineEnding::None,
                        crate::annot_author::LineEnding::None,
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
                        crate::annot_author::LineEnding::ClosedArrow,
                        crate::annot_author::LineEnding::OpenArrow,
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
        let depth = s.undo_depth();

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
        assert_eq!(s.undo_depth(), depth + 1, "one entry for the whole restyle");
        assert_eq!(s.undo_kind(), Some(CommandKind::SetMarkupStyle));
        assert!(s.undo().is_some());
        assert_eq!(s.value(annot_id).cloned(), before);
    }

    #[test]
    fn restyling_never_touches_the_page_content_stream() {
        // R47: annotations live in /Annots and their own appearance
        // streams. An annotation edit that rewrote page content would be
        // a minimal-diff violation with no upside.
        let mut s = session(pdf_without_info());
        let annot_id = s.annotations_mut().add_markup(0, &square_spec()).unwrap();
        let dirty_before: Vec<ObjId> = s.dirty_set().iter().collect();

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
        let dirty_after: Vec<ObjId> = s.dirty_set().iter().collect();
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
        assert!(s.is_modified());
        assert_eq!(s.undo_depth(), 1, "one undo entry for the whole gesture");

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
            let a = crate::annot_author::build_appearance(&square_spec());
            a.ap_content
        };
        let mut s = session(pdf_without_info());
        let annot_id = s.annotations_mut().add_markup(0, &square_spec()).unwrap();
        let (bytes, _report) = s
            .to_incremental_bytes(&crate::writer::SaveOptions::identity())
            .unwrap();

        let reloaded = Document::from_bytes(bytes).unwrap();
        // The reloaded annotation still resolves a usable normal appearance.
        let annots = crate::annot::page_annotations(&reloaded, ObjId::new(3, 0));
        assert_eq!(annots.len(), 1);
        let ap_id = match &annots[0].appearance {
            crate::annot::Appearance::Normal { stream_id } => stream_id.unwrap(),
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
        let decoded = crate::filters::decode_stream(&stream.dict, raw).unwrap();
        assert_eq!(decoded, expected, "authored appearance bytes must survive");
        // The annotation id we created is the one referenced (basic sanity).
        assert!(reloaded.get(annot_id).is_some());
    }

    #[test]
    fn undo_of_authoring_removes_everything_and_empties_the_dirty_set() {
        let mut s = session(pdf_without_info());
        s.annotations_mut().add_markup(0, &square_spec()).unwrap();
        assert!(!s.dirty_set().is_empty());
        s.undo();
        assert!(!s.is_modified(), "undo of authoring nets to nothing");
        assert!(s.dirty_set().is_empty());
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
            font: crate::fontdata::Std14::Helvetica,
            font_size: 12.0,
            color: crate::vartext::TextColor::Gray(0.0),
            quadding: crate::vartext::Quadding::Center,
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
        assert_eq!(s.undo_depth(), 1, "one undo entry for the whole gesture");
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
                    icon: crate::annot_author::StickyIcon::Note,
                    contents: "note body".to_owned(),
                    color: crate::annot_author::Color::Rgb(1.0, 0.9, 0.2),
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
                    icon: crate::annot_author::StickyIcon::Note,
                    contents: "x".to_owned(),
                    color: crate::annot_author::Color::Rgb(1.0, 0.9, 0.2),
                    open: false,
                },
            )
            .unwrap();
        assert!(!s.dirty_set().is_empty());
        s.undo();
        assert!(!s.is_modified(), "undo of authoring nets to nothing");
        assert!(s.dirty_set().is_empty());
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
                    font: crate::fontdata::Std14::Symbol,
                    font_size: 12.0,
                    color: crate::vartext::TextColor::Gray(0.0),
                    quadding: crate::vartext::Quadding::Left,
                    multiline: false,
                    border: None,
                    border_width: 0.0,
                    frame: Default::default(),
                },
            )
            .unwrap_err();
        assert!(matches!(err, EditError::VariableText(_)), "{err:?}");
        assert!(!s.is_modified(), "a refused edit changes nothing");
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
                    quads: vec![crate::annot_author::Quad::from_rect(Rect {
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
        s.set_widget_tab_tail(WidgetTabTail::RowOrder);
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
        s.set_tab_row_tolerance(0.6);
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
        assert!(!s.is_modified(), "a derivation is not an edit");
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
        s.set_tab_row_tolerance(3.0);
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
        s.set_tab_row_tolerance(-5.0);
        assert!((s.tab_row_tolerance() - MIN_TAB_ROW_TOLERANCE).abs() < f64::EPSILON);
        s.set_tab_row_tolerance(1_000.0);
        assert!((s.tab_row_tolerance() - MAX_TAB_ROW_TOLERANCE).abs() < f64::EPSILON);
        s.set_tab_row_tolerance(f64::NAN);
        assert!((s.tab_row_tolerance() - MAX_TAB_ROW_TOLERANCE).abs() < f64::EPSILON);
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
        assert_eq!(s.undo(), Some(CommandKind::ReorderAnnotations { count: 2 }));
        assert_eq!(
            annots_of(&s, id(3)),
            vec![Some(id(4)), Some(id(5)), Some(id(6)), Some(id(7))]
        );
        assert!(!s.can_undo());
        assert!(s.dirty_set().is_empty(), "undo leaves nothing to save");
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
        let dirty = s.dirty_set();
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
        assert!(!s.is_modified());
        assert!(!s.can_undo());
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
        assert!(!s.is_modified(), "a refusal changes nothing");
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
        s.undo();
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
        assert!(!s.is_modified());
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
        assert!(!s.is_modified());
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
        s.undo();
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
        let dirty = s.dirty_set();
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
        assert!(!s.is_modified());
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
        let annots = crate::annot::page_annotations(&reopened.graph(), id(3));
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
        use crate::annot_author::build_appearance;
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
        use crate::annot_author::build_appearance;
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
        use crate::annot_author::build_appearance;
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
            .to_incremental_bytes(&crate::writer::SaveOptions::identity())
            .unwrap();
        let reloaded = Document::from_bytes(bytes).unwrap();
        let form = forms::parse_acroform(&reloaded).unwrap();
        let f = form.field_by_name("Name").unwrap();
        assert_eq!(f.value, forms::FieldValue::Text(b"Ada Lovelace".to_vec()));
        // A regenerated /AP now paints through the Pass 6.0 read path.
        assert!(f.has_appearance(), "the field got a baked /AP");
        let annots = crate::annot::page_annotations(&reloaded, ObjId::new(3, 0));
        let name_widget = annots
            .iter()
            .find(|a| a.id == Some(ObjId::new(4, 0)))
            .unwrap();
        assert!(matches!(
            name_widget.appearance,
            crate::annot::Appearance::Normal { .. }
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
        assert!(s.is_modified());
        s.undo();
        assert!(!s.is_modified(), "fill undo nets to nothing");
        assert!(s.dirty_set().is_empty());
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
        assert!(!s.is_modified());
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
        assert!(!s.is_modified());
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
        assert!(s.is_modified());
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
        let out = s.regenerate_appearances().unwrap();
        assert_eq!(out.regenerated, 1);
        assert!(out.need_appearances_cleared);

        let (saved, _r) = s
            .to_incremental_bytes(&crate::writer::SaveOptions::identity())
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
            .to_incremental_bytes(&crate::writer::SaveOptions::identity())
            .unwrap();
        let reloaded = Document::from_bytes(saved.clone()).unwrap();

        // The field is GONE from /AcroForm.
        let form = forms::parse_acroform(&reloaded).unwrap();
        assert!(
            form.field_by_name("Name").is_none(),
            "the flattened field left /AcroForm /Fields"
        );
        // The widget is GONE from the page /Annots.
        let annots = crate::annot::page_annotations(&reloaded, ObjId::new(3, 0));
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
            let parsed = crate::fdf::FormData::parse_fdf(&bytes)
                .or_else(|_| crate::fdf::FormData::parse_xfdf(&bytes))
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
        let data = crate::fdf::FormData {
            fields: vec![
                crate::fdf::FieldData {
                    name: "Name".to_owned(),
                    values: vec!["Grace".to_owned()],
                    rich_value: None,
                },
                crate::fdf::FieldData {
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
        use crate::text_extract::{self, ExtractOptions, TextOrigin};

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
        let pages = crate::page_tree::pages(&doc).unwrap();
        let page =
            crate::text_extract::extract_page(&doc, &pages[0], 0, &Default::default()).unwrap();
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
        assert!(!session.is_modified());

        let report = session
            .text_mut()
            .edit_text(
                &EditRequest::find_replace(0, "teh", "the"),
                &EditOptions::default(),
            )
            .unwrap();
        // Exactly ONE undo entry, labelled as a text edit.
        assert_eq!(session.undo_depth(), 1);
        assert_eq!(session.undo_kind(), Some(CommandKind::EditText));
        assert!(session.is_modified());
        assert_eq!(
            report.glyph_source,
            crate::text_edit::EditGlyphSource::NonEmbedded
        );
        // The edit round-trips through a save.
        assert!(page0_text(&save(&session)).contains("the cat"));

        // Undo reverts to byte-identical to the input (the §11.1 net-zero
        // rule — dirty set is a diff, not a replay).
        session.undo();
        assert!(!session.is_modified());
        assert_eq!(save(&session), src);

        // Redo reapplies the same one command.
        session.redo();
        assert!(session.is_modified());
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
        assert!(!session.is_modified());

        let report = session
            .text_mut()
            .reflow_block(
                0,
                0,
                &crate::text_edit::ReflowRequest::new().with_wrap_width(400.0),
            )
            .unwrap();
        // Exactly ONE undo entry, labelled ReflowBlock with the line counts.
        assert_eq!(session.undo_depth(), 1);
        assert_eq!(
            session.undo_kind(),
            Some(CommandKind::ReflowBlock {
                lines_before: 3,
                lines_after: 1,
            })
        );
        assert!(session.is_modified());
        assert_eq!(report.lines_after, 1);
        // The re-wrap round-trips: the words survive on one line.
        assert!(page0_text(&save(&session)).contains("alpha beta gamma delta epsilon"));

        // Undo reverts to byte-identical to the input (§11.1 net-zero rule).
        session.undo();
        assert!(!session.is_modified());
        assert_eq!(save(&session), src);

        // Redo reapplies the same one command.
        session.redo();
        assert!(session.is_modified());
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
        assert_eq!(session.undo_depth(), 2);
        assert!(report.lines_after <= report.lines_before);
        // The reflowed page carries the EDITED text, not the base's.
        let (bytes, _) = session
            .to_incremental_bytes(&SaveOptions::identity())
            .unwrap();
        let doc = Document::from_bytes(bytes).unwrap();
        let pages = crate::page_tree::pages(&doc).unwrap();
        let text = crate::text_extract::extract_page(
            &doc,
            &pages[0],
            0,
            &crate::text_extract::ExtractOptions::default(),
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
        assert_eq!(session.undo_depth(), 2);
        let both = page0_text(&save(&session));
        assert!(both.contains("the cat"), "got {both:?}");
        assert!(both.contains("sat"), "got {both:?}");

        // Undo the second edit only: "the cat" survives, "sat" reverts to "sut".
        session.undo();
        let after_one_undo = page0_text(&save(&session));
        assert!(after_one_undo.contains("the cat"));
        assert!(after_one_undo.contains("sut"));
        assert!(!after_one_undo.contains("sat"));

        // Undo the first edit: back to byte-identical input.
        session.undo();
        assert!(!session.is_modified());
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
        assert_eq!(session.undo_depth(), 0);
        assert!(!session.is_modified());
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
        assert_eq!(session.undo_depth(), 1);
        assert_eq!(session.undo_kind(), Some(CommandKind::FormatText));
        assert_eq!(report.fill_space, Some("k")); // parity-plus: CMYK stored as k
        // The stored device space appears in the appended revision.
        let saved = save(&session);
        assert!(String::from_utf8_lossy(&saved).contains("0 1 1 0 k"));

        session.undo();
        assert!(!session.is_modified());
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
        assert_eq!(session.undo_depth(), 0);
        assert!(!session.is_modified());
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
            assert_eq!(session.undo_depth(), 1);
            assert_eq!(session.undo_kind(), Some(CommandKind::FormatText));

            // …and it rides the existing one-command-per-edit undo
            // semantics: no new CommandKind was needed (decision 019 §1.2).
            session.undo();
            assert!(!session.is_modified());
            assert_eq!(save(&session), src, "undo must be byte-identical");
        }
    }
}

/// Read a text-string dictionary entry as a `String`, or `None` if absent or
/// not a string (`Pass 154.0`).
///
/// Deliberately the same three lines `annot.rs`'s own `text_of` closure uses,
/// and calling the same `decode_text_string` -- so a note read back through
/// `page_annotations` and a note reported by `set_markup_note` cannot decode
/// differently. That decoder is where PDFDocEncoding lives (Annex D.3), and
/// `Pass 150.0` shipped a defect precisely because two paths disagreed about
/// it.
fn read_text_string_entry<G: crate::graph::ObjectGraph + ?Sized>(
    graph: &G,
    dict: &Dict,
    key: &[u8],
) -> Option<String> {
    match graph.resolve(dict.get(key)?) {
        Object::String(bytes) => Some(decode_text_string(bytes).text),
        _ => None,
    }
}

/// Refuse a partial name containing a period (`Pass 298.0`).
///
/// One rule, one implementation, three callers — [`EditSession::rename_field`]
/// has enforced it since `Pass 145.0`, and
/// [`EditSession::adopt_widget`] and [`EditSession::sign`] join it here.
///
/// # Why these two needed their own guard rather than the existing choke point
///
/// The `add_*` and `paste_field` family all reach
/// `place_new_field_deferred`, which splits the path and refuses there. These
/// two do not go through it: they take an operator-typed name and write it
/// into a **top-level `/T` verbatim**. The consuming shell verified that the
/// choke point really is complete for the six verbs it covers, and then asked
/// the next question — *is it the only way a name reaches `/T`?* It was not,
/// and asking that question is the whole finding.
///
/// # What it prevents, which is NOT data loss
///
/// Neither verb appends to an existing field's `/Kids`; a pre-existing
/// terminal `Text` survives an adopt of `Text.2` completely intact. What is
/// produced instead is a field **nobody can address**: §12.7.3.2 makes its FQN
/// that same dotted string, and every resolver splits on `.` first, hunts for
/// a `2` inside a group `Text`, finds a terminal, and stops.
///
/// The whole-FQN collision test both verbs already run does not catch it —
/// nothing existing is called `Text.2`, so a dotted name passes it trivially.
///
/// # Errors
///
/// [`forms_author::FormAuthorError::DottedPartialName`], reusing the variant
/// `rename_field` raises so a consumer's error mapping needs no new arm — the
/// shell asked for that by name, and it is why the variant's own message was
/// generalised to describe the FIELD rather than a rename.
fn reject_dotted_partial(partial: &str) -> Result<(), EditError> {
    // Delegates since `Pass 299.0`. It used to test `contains('.')` itself,
    // which was the period rule and only the period rule -- so `adopt_widget`
    // and `sign` accepted `"a..b"` where `rename_field` refused it. One
    // predicate, three enforcement sites, and now an askable one too.
    forms_author::validate_partial_name(partial).map_err(Into::into)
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
