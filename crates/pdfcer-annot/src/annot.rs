//! # Annotation model — walk `/Annots`, model each annotation, select its
//! appearance (ISO 32000-1 §12.5)
//!
//! This is the **read/model half** of Pass 6.0 (docs/decisions/008,
//! `first_pass_scope`). It sits on decision 005's *"core decodes and
//! models, render paints"* axis (R26): this module walks a page's
//! `/Annots`, resolves each annotation dictionary, decodes its flags, and
//! **selects** the normal appearance stream a conforming reader would
//! paint — but it **never paints, never decides colour, and never
//! synthesises a look** (R43). `pdfcer-render`'s `annot` module consumes
//! [`Annotation`] and performs the §12.5.5 placement + painting.
//!
//! ## Scope — deliberately read-only (R43, decision 008 non-goals)
//!
//! Pass 6.0 introduces **no authoring capability**. This module has no
//! writer, produces no `/AP`, and synthesises nothing from `/MK`, `/IC`,
//! `/C`, `/DA`, `/L`, `/QuadPoints`, `/InkList`, or icon names. An
//! annotation without a usable appearance stream is **classified and
//! counted** here; whether it is drawn is `pdfcer-render`'s decision
//! (named icons, widgets, and markup drawn from its own geometry —
//! decision 203).
//!
//! **That scope is unchanged by `Pass 38.5`, which is worth saying
//! because the Pass added four things here.** This module still only
//! reads;
//! `EditSession::delete_annotation`
//! does the writing and lives in `edit`. What arrived here is the model
//! that verb needs, and each piece is a key this file previously skipped
//! for being display-irrelevant:
//!
//! | Added | Clause | Why a DELETION verb needs it |
//! |---|---|---|
//! | [`Annotation::popup`] | §12.5.6.14, Table 170 | A pop-up *"shall not appear alone"*; deleting a markup annotation must take its window, or §12.5.6.2 NOTE 2 makes the orphan start displaying the deleted comment's own text. |
//! | [`Annotation::in_reply_to`] | §12.5.6.2, Table 170 | Who refers to the annotation being removed. |
//! | [`Annotation::reply_type`] + [`ReplyType`] | §12.5.6.2, Table 170 | `/RT /R` and `/RT /Group` are the SAME key with different deletion consequences — and Table 170's default is `R`, so an absent key is a reply. |
//! | [`AnnotFlags::LOCKED`] | §12.5.3, Table 165 bit 8 | *"do not allow the annotation to be deleted"* — the only clause in ISO 32000-1 that gates this operation. Explicitly **not** bit 10 `LockedContents`, which *"does not restrict deletion"*. |
//!
//! `LOCKED` is a deliberate exception to [`AnnotFlags`]'s own
//! display-flags-only rule, stated at the type. It must never gate
//! rendering.
//!
//! ## Spec sources (PDF-spec RAG, ISO 32000-1:2008)
//!
//! - `iso32000__s__12.5.2.md` — §12.5.1–.2, Table 164 (entries common to
//!   all annotation dictionaries): `/Subtype` (Required), `/Rect`
//!   (Required), `/F` flags, `/AP`, `/AS`. **`/Annots` is Optional and
//!   NOT inheritable** (a flat per-page array; §7.7.3.4 lists exactly
//!   four inheritable attributes and this is not one). A given annotation
//!   dictionary *"shall be referenced from the `Annots` array of only one
//!   page"*.
//! - `iso32000__s__12.5.3.md` — §12.5.3, Table 165 (the 10 annotation
//!   flags). Bit *N* has integer value `2^(N-1)`. Hidden (bit 2) and
//!   NoView (bit 6) are the display-suppression flags; the rest have no
//!   Pass-6.0 display consequence.
//! - `iso32000__s__12.5.5.md` — §12.5.5, Table 168 (the appearance
//!   dictionary `/AP`: `/N` normal, `/R` rollover, `/D` down). `/N` may be
//!   a single stream **or** a subdictionary keyed by appearance state,
//!   with `/AS` selecting. The placement algorithm (BBox→Matrix→Rect)
//!   lives in `pdfcer-render`; this module only *selects* the `/N` stream.
//! - `iso32000__s__12.5.6.md` — §12.5.6, per-subtype map. Every geometry
//!   subtype defines a fallback look AND says *"`/AP` takes precedence"*;
//!   without `/AP`, pdfcer draws only what the file states (R43 as
//!   narrowed by decision 203). `/Popup`
//!   (§12.5.6.14) *"shall have no appearance stream"* and is **never**
//!   painted as page content — a structural rule, stronger than R43.
//!
//! ## What this module deliberately does NOT model yet
//!
//! - **`/OC` optional content (§8.11)** is a GAP: the clause is not in the
//!   RAG and pdfcer implements no optional-content state anywhere (the
//!   content interpreter defers `BDC`/`EMC` marked content too). An
//!   annotation in an OFF optional-content group would be *"skipped as if
//!   not in the document"* by a full reader; pdfcer paints it (consistent
//!   with the rest of the renderer ignoring OC). Recorded as a known,
//!   consistent deferral rather than a silent divergence.
//! - **`/R` and `/D`** (rollover/down) are selected only on request, via
//!   [`select_appearance`] with an [`AppearanceKind`]; a static render
//!   paints `/N` (§12.5.5). The deletion verb collects `/R` and `/D`
//!   streams with `/N`, or every later save would orphan them.
//! - **The pop-up's own `/Parent` back-reference** (Table 183) is not
//!   modelled, and [`Annotation::popup`] is. Deliberate, not an
//!   asymmetry to be tidied: the authoritative direction is the parent's
//!   `/Popup`, and finding a parent by scanning for whoever names the
//!   pop-up also copes with the malformed-but-real case of a `/Parent`
//!   that disagrees with its claimed parent's `/Popup`. Modelling both
//!   would mean two answers to one question.
//! - **Reply-thread RESOLUTION.** [`Annotation::in_reply_to`] is a link,
//!   not a walk: this module never follows it, never assembles a thread,
//!   and never applies §12.5.6.2's group-attribute rule (a subordinate's
//!   `Contents`/`T`/`M`/`C` *"shall be ignored"* in favour of its
//!   primary's). Applying it here would make [`Annotation::contents`]
//!   disagree with the dictionary it came from — see that field's own
//!   note. A consumer that wants the resolved view builds it from the
//!   links.

// Moved from pdfcer-core unchanged (decision 230); its arithmetic predates
// the lint and is baselined debt in tools/panic-allows-baseline.txt.
#![allow(clippy::arithmetic_side_effects)]

mod appearance_kind;
mod prints;

pub use appearance_kind::{AppearanceKind, SelectedAppearance, select_appearance};

use crate::options::MissingAppearanceState;
use crate::outline::{Destination, DestinationReader};
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree::Rect;

pub use pdfcer_model::limits::MAX_ANNOTS_PER_PAGE;

mod links;
mod methods;
mod model;
mod page;
mod stamp_label;
mod text;
pub use links::{LinkDestination, PageLinks, page_link_destinations};
use model::*;
pub use page::{need_appearances, page_annotations, page_annotations_with};
pub use stamp_label::{StampLabelParameters, StampSizeSource, stamp_label_parameters_in};
pub use text::{ReplyType, RichText, rich_text_in, rotation_degrees};

mod flags;
pub use flags::AnnotFlags;

/// The outcome of §12.5.5 **normal-appearance** (`/AP` `/N`) selection for
/// one annotation.
///
/// Core *selects*; `pdfcer-render` *places and paints*. The variants are
/// the full negative-result taxonomy the §12.5.5 RAG enumerates, because
/// under R43 *how* an annotation fails to yield an appearance is exactly
/// the diagnostic the operator is entitled to (R20/R27) and the demand
/// signal the later generation Passes measure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Appearance {
    /// A normal appearance stream (a form XObject, §8.10) resolved and
    /// ready to place. `stream_id` is its object identity — present in
    /// every well-formed file because *"all streams shall be indirect
    /// objects"* (§7.3.8.1), and it is the §8.10 cycle-guard key the
    /// render path needs. `None` only in the pathological case of a
    /// stream reached without an indirect reference.
    Normal {
        /// Identity of the appearance form XObject (the cycle-guard key).
        stream_id: Option<ObjId>,
    },
    /// No usable normal appearance: `/AP` is absent, `/AP` is not a
    /// dictionary, `/N` is absent, `/N` resolves to null (dangling), or
    /// `/N` is neither a stream nor a subdictionary. Under R43 this is
    /// **named-not-painted, counted by subtype** — never synthesised.
    None,
    /// `/N` is an appearance-state **subdictionary** but the state could
    /// not be selected: `/AS` is missing against a multi-entry
    /// subdictionary, or `/AS` names a state the subdictionary does not
    /// define (§12.5.5 NOTE 3: *"reasonable behaviour such as displaying
    /// nothing"*). pdfcer displays nothing and **does not guess** a
    /// first/`On`/`Off` key (the RAG's explicit negative result — real
    /// readers vary, so guessing would show a state no other reader
    /// picks). Counted separately from [`Appearance::None`] because the
    /// annotation *does* carry appearances; only selection failed.
    StateUnresolved,
}

/// One page annotation, modelled read-only (ISO 32000-1 §12.5, Table 164).
///
/// Carries exactly what the render path needs to place-and-paint plus what
/// the diagnostics need to count, plus — since `Pass 255.0` — the
/// **point geometry a shell needs to draw reshape anchors from**
/// ([`Self::vertices`], [`Self::line`], [`Self::ink_list`]). It is still
/// **not** a faithful echo of the annotation dictionary: `/QuadPoints`,
/// `/IC`, `/MK` and icon `/Name` are deliberately *not* modelled (under
/// R43 they are neither painted nor generated from here).
///
/// # Why the point geometry joined the model (`Pass 255.0`)
///
/// `pdfcer-gui` reported (2026-09-05) that a polygon's own shape was not
/// a fact `pdfcer-core` exposed about a polygon: `add_markup` could author
/// a thirty-click cloud whose vertices could never be read back, so a
/// shell could not draw a single anchor to drag — the capability was not
/// merely unavailable, it was invisible. Re-parsing `/Vertices` in the
/// shell was refused (decision 058: a second geometry implementation
/// drifts), so the engine owns the read. The three fields are read for
/// **every** subtype that carries the key, on the same reasoning as `/T`:
/// an absent key is `None`, which is the truth, and a subtype-gated reader
/// would make the model silently disagree with a file that carries the
/// key anyway.
#[derive(Debug, Clone, PartialEq)]
pub struct Annotation {
    /// The annotation object's identity, if it was reached by an indirect
    /// reference from `/Annots` (it always is in a well-formed file —
    /// Table 164's dictionaries are indirect objects). Used only for
    /// diagnostics/dedup; the render path does not need it.
    pub id: Option<ObjId>,
    /// The `/Subtype` name bytes (Table 164, Required). Empty when the
    /// entry is absent — a malformed annotation, surfaced not repaired.
    pub subtype: Vec<u8>,
    /// The `/Rect` in default user space, normalised per §7.9.5 (corners
    /// may be given in either order). `None` when `/Rect` is absent or
    /// malformed — the §12.5.5 placement target is then missing and the
    /// render path refuses placement by name.
    pub rect: Option<Rect>,
    /// Decoded `/F` flags (§12.5.3, Table 165). Default `0`.
    pub flags: AnnotFlags,
    /// `/Vertices` — the ordered vertex list of a `/Polygon` or
    /// `/PolyLine` (ISO 32000-1 §12.5.6.9, Table 178), as `(x, y)` pairs
    /// in default user space. `None` when the key is absent or is not an
    /// array; an odd trailing coordinate is dropped rather than invented.
    ///
    /// A revision cloud is a `/Polygon` with `/BE << /S /C >>`, so its
    /// vertices are the **pre-bulge** polygon — the scallops are baked
    /// into `/AP` from these, and `/Rect` bounds the bulged outline
    /// (there is no `/RD` on a Polygon to record the difference). A shell
    /// drawing anchors draws them here, not on the cloud's outline.
    ///
    /// Reshaped through `crate::edit::EditSession::reshape_annotation`
    /// and its three vertex wrappers.
    pub vertices: Option<Vec<(f64, f64)>>,
    /// `/L` — the two endpoints of a `/Line` (§12.5.6.7, Table 175),
    /// `[start, end]`. `None` when absent or not exactly four numbers.
    ///
    /// A ce dimension (rule 15) is also a `/Line` and carries `/L`, so
    /// this is populated for it too — but its geometry is edited through
    /// the dimension verbs, and the annotation reshape verbs refuse it by
    /// name.
    pub line: Option<[(f64, f64); 2]>,
    /// `/InkList` — the strokes of an `/Ink` annotation (§12.5.6.13,
    /// Table 182), one inner vector per stroke. `None` when absent, not an
    /// array, or past [`crate::style::MAX_INK_POINTS`] points in all; a stroke that is not itself an array of numbers reads as
    /// empty rather than being skipped, so stroke indices stay aligned
    /// with the file's.
    ///
    /// **Read-only geometry by design.** pdfcer refuses per-point ink
    /// editing by name (Acrobat has never offered it at any version —
    /// whole-stroke move/resize/delete only); the field exists so a shell
    /// can *show* the strokes, and so `move_annotation` /
    /// `resize_annotation` have something to report about.
    pub ink_list: Option<Vec<Vec<(f64, f64)>>>,
    /// `/CA` — the annotation's **constant opacity** (§12.5.2, Table 164),
    /// `0.0`–`1.0`. `None` when the key is absent, which §12.5.2 defines as
    /// fully opaque.
    ///
    /// # Why `Option` rather than defaulting to `1.0` here
    ///
    /// "Absent" and "explicitly 1.0" are different facts about the file, and
    /// collapsing them here would make a writer unable to round-trip the
    /// difference. The *render* default is 1.0; the *model* keeps what the
    /// document said.
    ///
    /// # It is not applied over an appearance stream
    ///
    /// ISO 32000-1 Table 170: "The specified value shall not used if the
    /// annotation has an appearance stream ...; in that case, the appearance
    /// stream shall specify any transparency." A reader draws with it only
    /// when it generates the look itself; see
    /// [`crate::options::AnnotationOpacity`] for the opt-in other reading.
    pub constant_alpha: Option<f64>,
    /// `/C` — the annotation's colour, as the **raw component array**
    /// (§12.5.2, Table 164).
    ///
    /// # Why raw components and not a typed colour
    ///
    /// **The component COUNT is the colour space**, and Table 164 says so:
    /// 0 components means *no colour, transparent*; 1 is `DeviceGray`; 3 is
    /// `DeviceRGB`; 4 is `DeviceCMYK`. So the array's length is information,
    /// and a file carrying **two** components is malformed in a way a reader
    /// should be able to SEE rather than have repaired underneath it (R27).
    /// `pdfcer-gui` asked for exactly this shape and gave that reason.
    ///
    /// A typed enum would have to either refuse the two-component case,
    /// losing the annotation, or invent a space for it, losing the evidence.
    /// Authoring is where a type belongs, and
    /// [`crate::style::Color`] is that type.
    ///
    /// # An empty array is NOT the same as an absent key
    ///
    /// `Some(vec![])` is the standard's own spelling of *"no colour"* — a
    /// zero-length array is explicitly admitted — while `None` means the
    /// file said nothing at all and the reader's own default applies. The
    /// same distinction [`Self::open`] draws, for the same reason.
    ///
    /// # What it colours depends on the subtype
    ///
    /// Table 164 defines `/C` as the colour of the annotation's **background
    /// or title bar**, and each subtype's own table narrows it: on a markup
    /// annotation it is the stroke, on a `/Text` it is the icon, on a
    /// `/Popup` the window. This field reports the key; it does not
    /// interpret which surface the value paints.
    pub color: Option<Vec<f64>>,
    /// `/Name` — the icon a `/Text` or `/FileAttachment` annotation displays
    /// (§12.5.6.4, §12.5.6.15), as **raw name bytes**.
    ///
    /// # Raw bytes, for the same reason `/C` is raw components
    ///
    /// §12.5.6.4's list — `Comment`, `Key`, `Note`, `Help`, `NewParagraph`,
    /// `Paragraph`, `Insert` — is a **standard set, not a closed one**:
    /// *"Additional names may be supported as well."* So a producer's own
    /// icon name is conforming. Reporting the bytes lets a shell show
    /// what the file actually says and fall back on its own terms, rather
    /// than having the value silently normalised to `Note` on the way past.
    ///
    /// Authoring is again where the type belongs: pdfcer writes only names
    /// it can draw an appearance for.
    ///
    /// `None` for every subtype that has no `/Name`, and for one whose
    /// `/Name` is not a name object.
    pub icon: Option<Vec<u8>>,
    /// `/State` — this annotation's review status (§12.5.6.3, Table 171;
    /// 2.0 Table 174), as the **decoded text string**.
    ///
    /// # The state is on a SEPARATE annotation, not on the one reviewed
    ///
    /// §12.5.6.3 is explicit and says it with a `shall`: *"The state is not
    /// specified in the annotation itself but in a separate text annotation
    /// that refers to the original annotation by means of its `IRT` …
    /// entry"*, and *"State changes made by a user **shall** be indicated in
    /// a text annotation"*. So a caller looking for "the status of this
    /// comment" reads the annotations that reply to it, not this field on
    /// the comment.
    ///
    /// `/Subtype /Text` is the **only** subtype whose table defines `/State`.
    ///
    /// # Verbatim, and why it is a `String` rather than an enum
    ///
    /// Neither key carries a *"shall be one of"* anywhere in either edition,
    /// so a value outside Table 171's vocabulary is **unhandled, not
    /// illegal**. Reporting it verbatim is therefore reading the file rather
    /// than tolerating it. `crate::edit::ReviewState` is the closed set
    /// pdfcer AUTHORS; this is the open set it reads.
    ///
    /// # An absent `/State` is NOT independently interpretable
    ///
    /// Table 171's default depends on the model: `Unmarked` when
    /// [`Self::state_model`] is `Marked`, `None` when it is `Review`. And
    /// `None` is a **writable value**, not a spelling of "the key is
    /// absent". A caller that wants the effective state must read both
    /// fields together.
    pub state: Option<String>,
    /// `/StateModel` — which review vocabulary [`Self::state`] belongs to
    /// (§12.5.6.3): `Marked` or `Review`, as the decoded text string.
    ///
    /// # The binding is ASYMMETRIC, which a writer must know
    ///
    /// Table 171: `/StateModel` is *"Required if `State` is present,
    /// otherwise optional"*. The converse does **not** hold — a
    /// `/StateModel` with no `/State` is legal and means the model's
    /// default. So the only non-conforming combination is `/State` present
    /// with this absent, and pdfcer's authoring side makes that
    /// unrepresentable by deriving the model from the state.
    pub state_model: Option<String>,
    /// The selected normal (`/N`) appearance, per §12.5.5.
    pub appearance: Appearance,
    /// The **`/Matrix` of the selected appearance stream** (Table 95),
    /// raw, as `[a b c d e f]` (`Pass 155.2`).
    ///
    /// # Why the raw six numbers rather than a decomposed angle
    ///
    /// `pdfcer-gui` asked for this and gave pdfcer's own argument back:
    /// [`Self::color`] is a raw component array because *"the component
    /// count IS the colour space, so a malformed array is something you
    /// should see rather than have repaired"*. The same holds here, and
    /// harder. A shell handed six numbers can tell a rotation from a skew,
    /// a mirror or a shear, and disclose which; a shell handed
    /// `Option<f64>` cannot separate *"not rotated"* from *"rotated in a
    /// way pdfcer declined to describe"* — and the second is exactly the
    /// case an operator most needs told about.
    ///
    /// The convenience is a **method**, not a second field:
    /// [`Self::appearance_rotation_degrees`]. Two fields that must agree
    /// about the same matrix is the `R243` shape — the agreement belongs in
    /// one function both readers call, and here that function is the
    /// accessor.
    ///
    /// # Why the rotation lives here at all
    ///
    /// §12.5.2 requires `/Rect` to be **upright**, so a rotated annotation
    /// cannot record its angle there. §12.5.5 step (a) transforms the
    /// appearance `/BBox` through this matrix *"to produce a quadrilateral
    /// with arbitrary orientation"*, and step (c) concatenates it with the
    /// placement matrix — so **this is the only place an annotation's
    /// orientation exists**, and it is where
    /// `crate::edit::EditSession::rotate_annotation` writes it.
    ///
    /// # `None`, and what it does and does not mean
    ///
    /// `None` when there is no selected normal appearance stream (see
    /// [`Self::appearance`], which distinguishes the reasons), when the
    /// stream carries no `/Matrix`, or when its `/Matrix` is not six
    /// resolvable numbers.
    ///
    /// The last two collapse deliberately, and against this struct's usual
    /// habit of separating absent from malformed: **Table 95 gives an
    /// absent `/Matrix` the identity as its default, and `pdfcer-render`
    /// treats a malformed one as the identity too.** Reporting them apart
    /// here would make the read model disagree with what the renderer will
    /// actually do, which is the worse of the two errors. A caller wanting
    /// the effective matrix substitutes the identity for `None` whenever
    /// [`Self::appearance`] is [`Appearance::Normal`].
    pub appearance_matrix: Option<[f64; 6]>,
    /// Whether `/Subtype` is `Popup` (§12.5.6.14). A `/Popup` is a reader
    /// UI window, **never** page content — a structural non-paint rule
    /// stronger than R43, checked before flags or appearance (risk X4).
    pub is_popup: bool,
    /// `/Contents` — the annotation's text, decoded per §7.9.2 (Table 164,
    /// Optional, PDF 1.0). `None` when the key is absent.
    ///
    /// # It is DUAL-PURPOSE, and a consumer must not assume "comment"
    ///
    /// §12.5.2: this is *"text displayed for the annotation, **or** (if the
    /// type does not display text) an alternate human-readable description"*
    /// for accessibility (§14.9.3). Which one it is depends on the subtype
    /// (§12.5.6.2): a `FreeText` DISPLAYS it, most markup types put it in the
    /// pop-up, and `Link`/`Movie`/`Widget`/`PrinterMark`/`TrapNet` use it
    /// purely as an accessibility alternate. So a UI labelling this "comment"
    /// is right for markup and wrong for a Link — modelled here without that
    /// interpretation, which belongs to whoever displays it.
    ///
    /// **Not resolved here:** §12.5.6.2 NOTE 2 says a markup annotation with
    /// a parent (`/IRT` reply) has its own `Contents` "shall be ignored".
    /// The `/IRT` link IS now modelled ([`Self::in_reply_to`],
    /// [`Self::reply_type`], added by Pass 38.5 so annotation *deletion*
    /// could reason about reply chains) — but the rule is still deliberately
    /// **not applied here**: this field stays the raw value the dictionary
    /// carries, and any consumer that wants the group-attribute resolution
    /// walks the link itself. Silently substituting a primary's `/Contents`
    /// for a subordinate's would make the model disagree with the file,
    /// which is the one thing `pdfcer-core`'s read half must never do.
    pub contents: Option<String>,
    /// `/T` — the annotation's title, conventionally the AUTHOR (Table 170,
    /// markup annotations only). `None` when absent.
    ///
    /// # Table 170, NOT Table 164 — this is not a common key
    ///
    /// `/T` is a **markup-annotation** key (§12.5.6), so it is legitimately
    /// absent on a `Link`, a `Widget` or a `PrinterMark`. Reading it here for
    /// every subtype is deliberate and harmless — an absent key is `None`,
    /// which is exactly the truth — but a consumer must not read `None` as
    /// "anonymous"; on a non-markup annotation it means "this subtype has no
    /// such concept".
    pub title: Option<String>,
    /// `/M` — the modification date, **raw and unparsed** (Table 164,
    /// Optional, PDF 1.1). `None` when absent.
    ///
    /// # Stored raw because the standard requires accepting anything
    ///
    /// §12.5.2 gives its type as "date **or text string**" and says a
    /// conforming reader *"shall accept and display a string in any format"*.
    /// Parsing to a date type would therefore have to either reject or
    /// silently mangle values the standard explicitly requires be accepted —
    /// so this is a `String`, and any future sort-by-date feature owns the
    /// decision about what to do with a value that is not a §7.9.4 date.
    pub mod_date: Option<String>,
    /// The `/OC` optional-content group/membership reference (§8.11.3.3), if
    /// the annotation carries one. Its default visibility is resolved against
    /// the catalog `/OCProperties /D` config: the annotation is visible only
    /// if the flags permit AND its OCG is ON (Pass 12.M2 authored-layer `/OC`
    /// honouring — decision 011 §2.4; full content-stream BDC/EMC `/OC` stays
    /// deferred). `None` when the annotation is on no layer.
    pub oc: Option<ObjId>,
    /// The `/OC` entry when it is a membership dictionary written in place
    /// rather than referenced (§8.11.3.3 allows either; §7.3.10), else
    /// `None`. Such an entry has no object number, so [`Self::oc`] is `None`
    /// beside it. Ask [`Self::oc_hidden`] for visibility, which reads both.
    pub oc_in_place: Option<Dict>,
    /// `/BS` — the dash pattern of a **dashed** border (§12.5.4, Table 166).
    /// `None` for a solid, beveled, inset or underlined border, for no `/BS`,
    /// and for a `/D` array §8.4.3.6 does not admit.
    ///
    /// `/S /D` with no `/D` reads as Table 166's default `[3]`; a `/D` array
    /// with `/S` absent reads as that pattern, as Acrobat draws it. This is
    /// the value restyle, resize, reshape and paste preserve. With no `/BS`
    /// it is `/Border`'s optional fourth element (Table 164).
    pub border_dash: Option<crate::style::BorderDash>,
    /// `/Popup` — this markup annotation's pop-up window companion
    /// (Table 170, Optional, PDF 1.3). `None` when the annotation has no
    /// pop-up, which includes every non-markup subtype.
    ///
    /// # Why the READ half models it: the popup cannot outlive its parent
    ///
    /// §12.5.6.14 is a `shall`: a pop-up annotation *"**shall not appear
    /// alone** but is associated with a markup annotation, its parent
    /// annotation"*. So this is not a decorative back-link — it is a
    /// **structural dependency**, and any operation that removes the
    /// parent must remove the pop-up in the same breath or leave the
    /// document violating that clause. Modelling it here rather than
    /// re-reading the dictionary at each call site is what lets
    /// `crate::edit::EditSession::delete_annotation` and any future
    /// mover/copier agree about the pair.
    ///
    /// The reference is surfaced **unresolved and unvalidated**: a
    /// `/Popup` pointing at a missing object, or at something that is not
    /// a `/Popup` annotation, is modelled as-is. Repairing it here would
    /// be the read half inventing structure (R27).
    pub popup: Option<ObjId>,
    /// `/IRT` — the annotation this one is *in reply to* (Table 170,
    /// Optional, PDF 1.5). `None` for an annotation that is not part of a
    /// thread or a group.
    ///
    /// # A reference with TWO meanings, disambiguated by [`Self::reply_type`]
    ///
    /// The same key builds two different structures (§12.5.6.2), and they
    /// behave differently under deletion, which is why both are modelled
    /// and neither is collapsed into the other:
    ///
    /// - **`/RT /R`** (a *reply*, and the default): an ordinary threaded
    ///   comment. It keeps its own author and text and is readable on its
    ///   own; losing its target costs the thread's shape, not its content.
    /// - **`/RT /Group`**: the target is the group **primary**, and
    ///   §12.5.6.2 says the subordinate's own `Contents`/`RC`+`DS`, `M`,
    ///   `C`, `T`, `Popup`, `CreationDate`, `Subj` and `Open` *"shall be
    ///   ignored"* in favour of the primary's. A subordinate whose primary
    ///   is gone therefore carries text a conforming reader is instructed
    ///   not to use.
    ///
    /// Surfaced unresolved, same as [`Self::popup`]: a dangling `/IRT` is
    /// modelled, not repaired.
    pub in_reply_to: Option<ObjId>,
    /// `/RT` — how [`Self::in_reply_to`] should be read (Table 170,
    /// Optional, PDF 1.6).
    ///
    /// `None` when the key is absent. **`None` is NOT the same as
    /// [`ReplyType::Reply`]** at the model level even though Table 170's
    /// default value is `R`: the absent case is a document fact this
    /// struct reports, and a consumer that wants the default applies it
    /// with [`Self::effective_reply_type`] rather than being unable to
    /// tell "the file said `R`" from "the file said nothing".
    pub reply_type: Option<ReplyType>,
    /// `/RC` — the annotation's **rich-text** comment (ISO 32000-1
    /// §12.5.6.2 Table 170, PDF 1.5; on a `/FreeText` also Table 174), an
    /// XHTML fragment in the §12.7.3.4 grammar. `None` when absent, or when
    /// the value is neither a string nor a stream.
    ///
    /// It is the styled twin of [`Self::contents`]: Table 170 makes it the
    /// text shown **in the pop-up window**, and on a `/FreeText` the text the
    /// appearance is generated from. The two can disagree in a file written
    /// by a tool that updated one and not the other; both are reported as
    /// the file carries them.
    ///
    /// Read for every subtype, on [`Self::title`]'s reasoning. A widget's
    /// `/MK` also has an `/RC` (its rollover caption), which is a different
    /// key in a different dictionary and is not this field.
    pub rich_contents: Option<RichText>,
    /// `/DS` — the **default style string** (§12.7.3.4; Table 174 on a
    /// `/FreeText`), a CSS2 declaration list such as
    /// `font: 12pt Helvetica; color:#000000`, decoded as a text string.
    /// `None` when absent or not a string.
    ///
    /// §12.7.3.4 makes it an input to appearance generation beside `/RC`:
    /// it supplies every style attribute a rich-text run does not set.
    /// Table 170 does not list `/DS` for markup annotations in general, but
    /// producers write it beside `/RC` on notes too, and §12.5.6.2's group
    /// attributes name the pair ("`RC` and `DS`"), so it is read for every
    /// subtype rather than gated on `/FreeText`.
    pub default_style: Option<String>,
    /// `/Open` — whether this annotation's window is **initially displayed
    /// open** (§12.5.6.4 Table 172 on a `/Text`, §12.5.6.14 Table 183 on a
    /// `/Popup`).
    ///
    /// # pdfcer WROTE this key and could not read it back
    ///
    /// `annot_author::sticky_note` has set `/Open` on both the note and its
    /// `/Popup` companion since `Pass 6.2`, and nothing in the crate ever
    /// read either one — a round trip through pdfcer's own model lost it.
    /// `pdfcer-gui` found it the way boundary defects are usually found: it
    /// needed the value, could not get it, and **parsed the dictionary
    /// behind the read model's back**, reporting the workaround under
    /// decision 058 rather than keeping it. Their words: *"the day
    /// `Annotation` grows the field, two places will answer the same
    /// question and one of them will be ours."* This is the field.
    ///
    /// # `Option<bool>`, for [`Self::reply_type`]'s reason
    ///
    /// Table 172's default is `false`, but **absent and explicitly-`false`
    /// are different facts about the document** and this struct reports
    /// facts. A consumer that wants the default applies it. The distinction
    /// is load-bearing for exactly the case that prompted the request:
    /// Table 170 gives geometric markup **no `/Open` of its own**, so a
    /// `/Square`'s window state lives only on its `/Popup`, and a reader
    /// that could not tell *"said closed"* from *"said nothing"* would
    /// silently shut every note some other producer authored open.
    ///
    /// # Where to look for a shape's state
    ///
    /// On the annotation itself for a `/Text`; on the companion for
    /// everything else. [`page_annotations`] returns the `/Popup` objects
    /// too, each with its own `open`, so pairing is a lookup of
    /// [`Self::popup`] rather than a second dictionary read.
    ///
    /// # It is a GROUP ATTRIBUTE, which a consumer must not miss
    ///
    /// §12.5.6.2: in an `/IRT` + `/RT /Group` annotation group, `/Open` is
    /// one of the entries that *"shall apply to the group as a whole"*, and
    /// **a subordinate's own value shall be IGNORED** in favour of the
    /// group primary's. This field reports what each annotation's own
    /// dictionary says; resolving the group is the consumer's step, and
    /// [`Self::in_reply_to`] plus [`Self::reply_type`] are what it needs.
    pub open: Option<bool>,
    /// `/A` — the **action performed when this annotation is activated**
    /// (§12.5.2 Table 164), as its `/S` type name. `None` when the
    /// annotation carries no `/A`.
    ///
    /// # Why the read model carries it, when R43 keeps most of Table 164 out
    ///
    /// Everything else pdfcer declines to model here is *cosmetic* — `/MK`'s
    /// colours, `/BE`'s border effect — and the argument for leaving it out
    /// is that nothing consumes it. `/A` is the opposite: it is the only
    /// entry in the annotation dictionary that says **what happens to the
    /// operator**, and until `Pass 133.0` it was the one thing
    /// `list-annotations` could not tell them. A widget that submits a form
    /// to a web server printed identically to a widget that does nothing.
    ///
    /// # The `/S` NAME only, deliberately — not the action dictionary
    ///
    /// The type is the whole disclosure: *`SubmitForm`* answers "what does
    /// this do to me", and the action's own parameters (`/F`, `/URI`,
    /// `/Flags`) do not change the answer. Modelling them would mean
    /// modelling twelve action types' worth of dictionaries into a reader
    /// whose one consumer prints a token — and would put a URL into a
    /// structure that gets logged, which is a different decision needing its
    /// own reason.
    ///
    /// **This does not follow `/Next`.** A chain is a document-level property
    /// and is counted by `crate::forms::scan_javascript`; making a
    /// per-annotation field mean "this one plus everything it leads to" would
    /// give one name to a set. What it does instead is say that the chain is
    /// there — see [`Self::action_chains`].
    pub action_type: Option<Vec<u8>>,
    /// Whether this annotation's `/A` carries a **`/Next`** (§12.6.1) — that
    /// is, whether activating it performs more than the one action
    /// [`Self::action_type`] names.
    ///
    /// # Why one bool, and why it is not optional polish
    ///
    /// Without it, `action_type` is a disclosure that can MISLEAD, which is
    /// worse than one that is absent. The worked case is in this project's
    /// own action fixture: a link whose `/A` is `/S /GoTo` — utterly benign,
    /// the most ordinary thing in a PDF — with a `/SubmitForm` hanging off
    /// its `/Next`. Reported as `action=GoTo` and nothing else, an operator
    /// reads *"this link goes to a page"* and is wrong.
    ///
    /// That is the same *"a check that under-reports reads as a clean bill of
    /// health"* shape as the `/AA`-only scan this field was added alongside,
    /// so fixing one while shipping the other would have been no fix at all.
    ///
    /// A bool rather than the chain's contents, deliberately: this says
    /// **"there is more here than the name above"** and sends the reader to
    /// `crate::forms::scan_javascript` for what it is. Summarising a whole
    /// chain into one annotation's line is the set-of-names problem again.
    pub action_chains: bool,
}

/// Optional-content evaluation lives in `pdfcer_model::optional_content`;
/// re-exported so existing `annot::` paths keep working.
pub use pdfcer_model::optional_content::{
    MAX_VE_DEPTH, UsageNotes, apply_print_usage, apply_view_usage, is_ocmd, oc_is_hidden,
    oc_object_is_hidden, oc_refs, optional_content_default_off,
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
    use crate::outline::DestView;
    use pdfcer_model::document::Document;
    use std::collections::BTreeSet;

    /// Assemble a classic-xref PDF from numbered object bodies (raw bytes,
    /// so stream objects can be built by the same helper). Object 1 is the
    /// catalog; the xref is generated from contiguous numbering.
    fn build_pdf(objects: &[(u32, Vec<u8>)]) -> Document {
        let mut buf = b"%PDF-1.7\n".to_vec();
        let mut offsets: Vec<(u32, usize)> = Vec::new();
        for (num, body) in objects {
            offsets.push((*num, buf.len()));
            buf.extend_from_slice(format!("{num} 0 obj\n").as_bytes());
            buf.extend_from_slice(body);
            buf.extend_from_slice(b"\nendobj\n");
        }
        let xref_at = buf.len();
        // Object numbers may be non-contiguous (annotation fixtures skip
        // ids for readability), so the xref spans 0..=max and any gap is a
        // free entry — mirroring `page_tree::tests::build_pdf`.
        let max_num = objects.iter().map(|(n, _)| *n).max().unwrap_or(0);
        let size = max_num + 1;
        buf.extend_from_slice(format!("xref\n0 {size}\n0000000000 65535 f\r\n").as_bytes());
        for num in 1..=max_num {
            match offsets.iter().find(|(n, _)| *n == num) {
                Some((_, off)) => {
                    buf.extend_from_slice(format!("{off:010} 00000 n\r\n").as_bytes());
                }
                None => buf.extend_from_slice(b"0000000000 65535 f\r\n"),
            }
        }
        buf.extend_from_slice(
            format!("trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n")
                .as_bytes(),
        );
        Document::from_bytes(buf).unwrap()
    }

    /// A stream object body.
    fn stream_object(dict_extra: &str, data: &[u8]) -> Vec<u8> {
        let mut out = format!("<< {dict_extra} /Length {} >>\nstream\n", data.len()).into_bytes();
        out.extend_from_slice(data);
        out.extend_from_slice(b"\nendstream");
        out
    }

    /// A one-page document whose single page carries the given raw
    /// `/Annots` array text and the given extra objects (numbered from 5).
    /// The page is object 3; its id is `ObjId::new(3, 0)`.
    fn doc_with_annots(annots: &str, extra: &[(u32, Vec<u8>)]) -> Document {
        let mut objects: Vec<(u32, Vec<u8>)> = vec![
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (
                2,
                b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 200 200] \
                  /Resources << >> >>"
                    .to_vec(),
            ),
            (
                3,
                format!("<< /Type /Page /Parent 2 0 R /Annots {annots} >>").into_bytes(),
            ),
        ];
        objects.extend_from_slice(extra);
        build_pdf(&objects)
    }

    const PAGE_ID: ObjId = ObjId::new(3, 0);

    /// A form-XObject appearance stream body (a valid `/N` target).
    fn ap_stream(extra: &str) -> Vec<u8> {
        stream_object(
            &format!("/Type /XObject /Subtype /Form /BBox [0 0 20 20] {extra}"),
            b"0 0 0 rg 0 0 20 20 re f",
        )
    }

    #[test]
    fn flag_bit_values_match_table_165() {
        // Off-by-one here silently mis-reads every flag: Hidden is bit 2 =
        // value 2, NOT 1<<2.
        assert_eq!(AnnotFlags::INVISIBLE, 1);
        assert_eq!(AnnotFlags::HIDDEN, 2);
        assert_eq!(AnnotFlags::PRINT, 4);
        assert_eq!(AnnotFlags::NO_ZOOM, 8);
        assert_eq!(AnnotFlags::NO_ROTATE, 16);
        assert_eq!(AnnotFlags::NO_VIEW, 32);
        assert!(AnnotFlags(2).hidden() && AnnotFlags(2).suppressed_on_screen());
        assert!(AnnotFlags(32).no_view() && AnnotFlags(32).suppressed_on_screen());
        assert!(
            !AnnotFlags(4).suppressed_on_screen(),
            "Print is screen-neutral"
        );
    }

    #[test]
    fn absent_annots_yields_nothing() {
        let doc = build_pdf(&[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (
                2,
                b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 10 10] \
                  /Resources << >> >>"
                    .to_vec(),
            ),
            (3, b"<< /Type /Page /Parent 2 0 R >>".to_vec()),
        ]);
        assert!(page_annotations(&doc, PAGE_ID).is_empty());
    }

    #[test]
    fn stream_n_is_selected_and_rect_normalized() {
        let doc = doc_with_annots(
            "[5 0 R]",
            &[
                (
                    5,
                    b"<< /Type /Annot /Subtype /Square /Rect [30 40 10 20] /AP << /N 6 0 R >> >>"
                        .to_vec(),
                ),
                (6, ap_stream("")),
            ],
        );
        let annots = page_annotations(&doc, PAGE_ID);
        assert_eq!(annots.len(), 1);
        let a = &annots[0];
        assert_eq!(a.subtype, b"Square");
        // §7.9.5: corners normalised min→max.
        let r = a.rect.unwrap();
        assert_eq!((r.llx, r.lly, r.urx, r.ury), (10.0, 20.0, 30.0, 40.0));
        assert_eq!(
            a.appearance,
            Appearance::Normal {
                stream_id: Some(ObjId::new(6, 0))
            }
        );
    }

    #[test]
    fn no_ap_is_none_by_subtype() {
        let doc = doc_with_annots(
            "[5 0 R]",
            &[(
                5,
                b"<< /Subtype /Circle /Rect [0 0 10 10] /IC [1 0 0] >>".to_vec(),
            )],
        );
        let a = &page_annotations(&doc, PAGE_ID)[0];
        // R43: an /IC-only Circle synthesises nothing — named-not-painted.
        assert_eq!(a.appearance, Appearance::None);
        assert_eq!(a.subtype_label(), "Circle");
    }

    #[test]
    fn as_selects_from_state_subdictionary() {
        // Checkbox: /N subdictionary keyed On/Off, /AS picks On.
        let doc = doc_with_annots(
            "[5 0 R]",
            &[
                (
                    5,
                    b"<< /Subtype /Widget /Rect [0 0 10 10] /AS /On \
                      /AP << /N << /On 6 0 R /Off 7 0 R >> >> >>"
                        .to_vec(),
                ),
                (6, ap_stream("")),
                (7, ap_stream("")),
            ],
        );
        let a = &page_annotations(&doc, PAGE_ID)[0];
        assert!(a.is_widget());
        assert_eq!(
            a.appearance,
            Appearance::Normal {
                stream_id: Some(ObjId::new(6, 0))
            }
        );
    }

    #[test]
    fn as_naming_absent_state_displays_nothing() {
        let doc = doc_with_annots(
            "[5 0 R]",
            &[
                (
                    5,
                    b"<< /Subtype /Widget /Rect [0 0 10 10] /AS /Maybe \
                      /AP << /N << /On 6 0 R /Off 7 0 R >> >> >>"
                        .to_vec(),
                ),
                (6, ap_stream("")),
                (7, ap_stream("")),
            ],
        );
        // §12.5.5 NOTE 3: state not found ⇒ display nothing.
        assert_eq!(
            page_annotations(&doc, PAGE_ID)[0].appearance,
            Appearance::StateUnresolved
        );
    }

    #[test]
    fn missing_as_multi_entry_displays_nothing_not_a_guess() {
        let doc = doc_with_annots(
            "[5 0 R]",
            &[
                (
                    5,
                    b"<< /Subtype /Widget /Rect [0 0 10 10] \
                      /AP << /N << /On 6 0 R /Off 7 0 R >> >> >>"
                        .to_vec(),
                ),
                (6, ap_stream("")),
                (7, ap_stream("")),
            ],
        );
        // No /AS against a multi-entry subdictionary: the RAG's negative
        // result — display nothing, never guess On/Off.
        assert_eq!(
            page_annotations(&doc, PAGE_ID)[0].appearance,
            Appearance::StateUnresolved
        );
    }

    #[test]
    fn missing_as_policy_offers_the_two_empirical_guesses_as_opt_ins() {
        // `AS-A1` (R169). The default above stays "paint nothing"; these
        // are the guesses the spec RAG explicitly forbids INSTALLING but
        // does not forbid OFFERING. `/On` is written first, so the
        // producer's first entry is object 6.
        let doc = doc_with_annots(
            "[5 0 R]",
            &[
                (
                    5,
                    b"<< /Subtype /Widget /Rect [0 0 10 10] \
                      /AP << /N << /On 6 0 R /Off 7 0 R >> >> >>"
                        .to_vec(),
                ),
                (6, ap_stream("")),
                (7, ap_stream("")),
            ],
        );
        assert_eq!(
            page_annotations_with(&doc, PAGE_ID, MissingAppearanceState::FirstEntry)[0].appearance,
            Appearance::Normal {
                stream_id: Some(ObjId::new(6, 0))
            },
            "`first_entry` must take the FILE's first key, not an \
             alphabetical one"
        );
        assert_eq!(
            page_annotations_with(&doc, PAGE_ID, MissingAppearanceState::OffElseNothing)[0]
                .appearance,
            Appearance::Normal {
                stream_id: Some(ObjId::new(7, 0))
            }
        );
        assert_eq!(
            page_annotations_with(&doc, PAGE_ID, MissingAppearanceState::PaintNothing)[0]
                .appearance,
            Appearance::StateUnresolved,
            "the default must be unchanged by the setting existing"
        );
        assert_eq!(
            page_annotations(&doc, PAGE_ID)[0].appearance,
            page_annotations_with(&doc, PAGE_ID, MissingAppearanceState::default())[0].appearance,
            "the convenience wrapper must be the default policy"
        );
    }

    #[test]
    fn off_else_nothing_falls_back_rather_than_guessing_twice() {
        // The guess is specifically "/Off", not "some entry". A
        // subdictionary with no /Off must go back to painting nothing —
        // falling through to the first entry would be a second, unnamed
        // guess stacked on the operator's chosen one.
        let doc = doc_with_annots(
            "[5 0 R]",
            &[
                (
                    5,
                    b"<< /Subtype /Widget /Rect [0 0 10 10] \
                      /AP << /N << /Yes 6 0 R /No 7 0 R >> >> >>"
                        .to_vec(),
                ),
                (6, ap_stream("")),
                (7, ap_stream("")),
            ],
        );
        assert_eq!(
            page_annotations_with(&doc, PAGE_ID, MissingAppearanceState::OffElseNothing)[0]
                .appearance,
            Appearance::StateUnresolved
        );
    }

    #[test]
    fn the_missing_as_policy_cannot_reach_a_well_formed_annotation() {
        // Blast-radius containment. The setting governs ONE malformed
        // configuration; a present /AS and a single-entry subdictionary
        // are both spec-determined and must be identical under all three
        // values, or the knob is wider than its documentation claims.
        let with_as = doc_with_annots(
            "[5 0 R]",
            &[
                (
                    5,
                    b"<< /Subtype /Widget /Rect [0 0 10 10] /AS /On \
                      /AP << /N << /On 6 0 R /Off 7 0 R >> >> >>"
                        .to_vec(),
                ),
                (6, ap_stream("")),
                (7, ap_stream("")),
            ],
        );
        let single = doc_with_annots(
            "[5 0 R]",
            &[
                (
                    5,
                    b"<< /Subtype /Widget /Rect [0 0 10 10] \
                      /AP << /N << /Only 6 0 R >> >> >>"
                        .to_vec(),
                ),
                (6, ap_stream("")),
            ],
        );
        for policy in [
            MissingAppearanceState::PaintNothing,
            MissingAppearanceState::FirstEntry,
            MissingAppearanceState::OffElseNothing,
        ] {
            assert_eq!(
                page_annotations_with(&with_as, PAGE_ID, policy)[0].appearance,
                Appearance::Normal {
                    stream_id: Some(ObjId::new(6, 0))
                },
                "{policy:?} disturbed a present /AS"
            );
            assert_eq!(
                page_annotations_with(&single, PAGE_ID, policy)[0].appearance,
                Appearance::Normal {
                    stream_id: Some(ObjId::new(6, 0))
                },
                "{policy:?} disturbed a single-entry subdictionary"
            );
        }
    }

    #[test]
    fn missing_as_single_entry_is_unambiguous() {
        let doc = doc_with_annots(
            "[5 0 R]",
            &[
                (
                    5,
                    b"<< /Subtype /Widget /Rect [0 0 10 10] \
                      /AP << /N << /Only 6 0 R >> >> >>"
                        .to_vec(),
                ),
                (6, ap_stream("")),
            ],
        );
        // One entry, no /AS: there are no alternatives to guess among, so
        // painting the sole appearance is unambiguous (not the forbidden
        // multi-entry guess).
        assert_eq!(
            page_annotations(&doc, PAGE_ID)[0].appearance,
            Appearance::Normal {
                stream_id: Some(ObjId::new(6, 0))
            }
        );
    }

    #[test]
    fn popup_is_flagged_structurally() {
        let doc = doc_with_annots(
            "[5 0 R]",
            &[(
                5,
                b"<< /Subtype /Popup /Rect [0 0 10 10] /Open true >>".to_vec(),
            )],
        );
        let a = &page_annotations(&doc, PAGE_ID)[0];
        assert!(
            a.is_popup,
            "/Popup must be flagged for the never-paint rule"
        );
    }

    #[test]
    fn non_dictionary_annots_entries_are_skipped() {
        // A dangling reference (null) and a bare number are not
        // annotations; the real one survives.
        let doc = doc_with_annots(
            "[99 0 R 42 5 0 R]",
            &[(5, b"<< /Subtype /Link /Rect [0 0 10 10] >>".to_vec())],
        );
        let annots = page_annotations(&doc, PAGE_ID);
        assert_eq!(annots.len(), 1);
        assert_eq!(annots[0].subtype, b"Link");
    }

    #[test]
    fn flags_decoded_from_f_integer() {
        let doc = doc_with_annots(
            "[5 0 R]",
            &[(
                5,
                // Hidden|Print = 2|4 = 6.
                b"<< /Subtype /Text /Rect [0 0 10 10] /F 6 >>".to_vec(),
            )],
        );
        let a = &page_annotations(&doc, PAGE_ID)[0];
        assert!(a.flags.hidden());
        assert!(a.flags.print());
        assert!(a.flags.suppressed_on_screen());
    }

    #[test]
    fn need_appearances_reads_acroform() {
        let doc = build_pdf(&[
            (
                1,
                b"<< /Type /Catalog /Pages 2 0 R /AcroForm << /NeedAppearances true >> >>".to_vec(),
            ),
            (
                2,
                b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 10 10] \
                  /Resources << >> >>"
                    .to_vec(),
            ),
            (3, b"<< /Type /Page /Parent 2 0 R >>".to_vec()),
        ]);
        assert!(need_appearances(&doc));
    }

    /// `/Contents`, `/T` and `/M` are modelled, and each is `None` when absent
    /// rather than an empty string — "no note" and "an empty note" are
    /// different facts and a UI captions them differently.
    #[test]
    fn contents_title_and_mod_date_are_modelled_and_absent_means_none() {
        let doc = doc_with_annots(
            "[4 0 R 5 0 R]",
            &[
                (
                    4,
                    b"<< /Type /Annot /Subtype /Square /Rect [0 0 10 10]                        /Contents (Check this dimension) /T (Ken) /M (D:20260806120000Z) >>"
                        .to_vec(),
                ),
                // No /Contents, no /T, no /M — the common case for a shape
                // pdfcer itself authored (Pass 6.1 sets none of them).
                (
                    5,
                    b"<< /Type /Annot /Subtype /Circle /Rect [0 0 10 10] >>".to_vec(),
                ),
            ],
        );
        let annots = page_annotations(&doc, PAGE_ID);
        assert_eq!(annots.len(), 2);

        assert_eq!(annots[0].contents.as_deref(), Some("Check this dimension"));
        assert_eq!(annots[0].title.as_deref(), Some("Ken"));
        assert_eq!(annots[0].mod_date.as_deref(), Some("D:20260806120000Z"));

        assert_eq!(annots[1].contents, None, "absent /Contents is None");
        assert_eq!(annots[1].title, None, "absent /T is None");
        assert_eq!(annots[1].mod_date, None, "absent /M is None");
    }

    /// A UTF-16BE `/Contents` decodes through the SAME §7.9.2 decoder every
    /// other text-string consumer uses.
    ///
    /// Non-vacuous by construction: the assertion is on a non-ASCII character
    /// that a naive byte-to-char conversion would mangle, so a second private
    /// lossy decoder could not pass this.
    #[test]
    fn a_utf16_contents_decodes_rather_than_mojibake() {
        // UTF-16BE BOM + "Ré" — 0xFEFF, 'R', 0x00E9.
        let doc = doc_with_annots(
            "[4 0 R]",
            &[(
                4,
                b"<< /Type /Annot /Subtype /Text /Rect [0 0 10 10]                    /Contents <FEFF005200E9> >>"
                    .to_vec(),
            )],
        );
        let annots = page_annotations(&doc, PAGE_ID);
        assert_eq!(annots[0].contents.as_deref(), Some("Ré"));
    }

    /// `/M` is stored VERBATIM, including a value that is not a §7.9.4 date.
    ///
    /// §12.5.2 gives its type as "date or text string" and requires a reader
    /// to "accept and display a string in any format" — so a parser that
    /// rejected or normalised this would violate the standard, and this test
    /// is what stops one being added later.
    #[test]
    fn a_non_date_mod_date_is_kept_verbatim_because_the_standard_demands_it() {
        let doc = doc_with_annots(
            "[4 0 R]",
            &[(
                4,
                b"<< /Type /Annot /Subtype /Square /Rect [0 0 10 10]                    /M (last Tuesday) >>"
                    .to_vec(),
            )],
        );
        let annots = page_annotations(&doc, PAGE_ID);
        assert_eq!(annots[0].mod_date.as_deref(), Some("last Tuesday"));
    }
    // ---- Table 99 `/P`, the OCMD visibility policy ----

    /// A document with one OCMD over two OCGs, `off` naming which of the
    /// two the default configuration hides, and `policy` the `/P` value
    /// (empty for "absent", which must behave as `AnyOn`).
    fn ocmd_is_hidden(policy: &str, first_off: bool, second_off: bool) -> bool {
        let p = if policy.is_empty() {
            String::new()
        } else {
            format!("/P /{policy}")
        };
        let mut off = String::from("/OFF [");
        if first_off {
            off.push_str("5 0 R ");
        }
        if second_off {
            off.push_str("6 0 R");
        }
        off.push(']');
        let objects: Vec<(u32, Vec<u8>)> = vec![
            (
                1,
                format!(
                    "<< /Type /Catalog /Pages 2 0 R /OCProperties \
                     << /OCGs [5 0 R 6 0 R] /D << {off} >> >> >>"
                )
                .into_bytes(),
            ),
            (
                2,
                b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 10 10] >>".to_vec(),
            ),
            (3, b"<< /Type /Page /Parent 2 0 R >>".to_vec()),
            (
                4,
                format!("<< /Type /OCMD /OCGs [5 0 R 6 0 R] {p} >>").into_bytes(),
            ),
            (5, b"<< /Type /OCG /Name (A) >>".to_vec()),
            (6, b"<< /Type /OCG /Name (B) >>".to_vec()),
        ];
        let doc = build_pdf(&objects);
        let graph = doc.view();
        let off_set = optional_content_default_off(&graph);
        oc_is_hidden(&graph, ObjId::new(4, 0), &off_set)
    }

    /// **`/P /AllOff` with every member off is VISIBLE.**
    ///
    /// The case that was inverted. Until `/P` was read, every OCMD was
    /// evaluated as `AnyOn`, so "show this when the layers are off" —
    /// which is the entire purpose of `AllOff` — produced exactly the
    /// opposite answer. A "no layers shown" placeholder would have been
    /// hidden precisely when it was meant to appear.
    #[test]
    fn an_all_off_membership_is_visible_when_every_member_is_off() {
        assert!(
            !ocmd_is_hidden("AllOff", true, true),
            "Table 99 /P /AllOff: visible iff all members are OFF"
        );
        assert!(
            ocmd_is_hidden("AllOff", true, false),
            "one member still on means not all off, so hidden"
        );
    }

    /// The default, and an absent `/P`, are both `AnyOn` — the behaviour
    /// every OCMD had before `/P` was read, pinned so implementing the
    /// other three policies cannot have moved it.
    #[test]
    fn an_absent_p_behaves_as_any_on() {
        for policy in ["", "AnyOn"] {
            assert!(ocmd_is_hidden(policy, true, true), "{policy:?}: none on");
            assert!(!ocmd_is_hidden(policy, true, false), "{policy:?}: one on");
            assert!(!ocmd_is_hidden(policy, false, false), "{policy:?}: both on");
        }
    }

    /// `AllOn` and `AnyOff` are each other's inverse over the same two
    /// groups, which is the property that catches the likeliest mistake:
    /// deriving the hidden-test by hand and swapping them.
    #[test]
    fn all_on_and_any_off_are_complementary() {
        for (a, b) in [(false, false), (true, false), (false, true), (true, true)] {
            assert_ne!(
                ocmd_is_hidden("AllOn", a, b),
                ocmd_is_hidden("AnyOff", a, b),
                "AllOn and AnyOff must disagree for off=({a}, {b})"
            );
        }
    }

    /// An unrecognised `/P` falls back to the default rather than
    /// inventing a fifth policy — Table 99 names exactly four.
    #[test]
    fn an_unknown_p_falls_back_to_the_default() {
        assert_eq!(
            ocmd_is_hidden("Sometimes", true, false),
            ocmd_is_hidden("AnyOn", true, false)
        );
    }

    /// An OCMD with no `/OCGs` is visible: there is nothing to test, and
    /// hiding content because a membership dictionary was empty would
    /// remove marks no clause asks to remove.
    #[test]
    fn an_empty_membership_is_visible() {
        let objects: Vec<(u32, Vec<u8>)> = vec![
            (
                1,
                b"<< /Type /Catalog /Pages 2 0 R /OCProperties \
                  << /OCGs [5 0 R] /D << /OFF [5 0 R] >> >> >>"
                    .to_vec(),
            ),
            (
                2,
                b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 10 10] >>".to_vec(),
            ),
            (3, b"<< /Type /Page /Parent 2 0 R >>".to_vec()),
            (4, b"<< /Type /OCMD /P /AllOn >>".to_vec()),
            (5, b"<< /Type /OCG /Name (A) >>".to_vec()),
        ];
        let doc = build_pdf(&objects);
        let graph = doc.view();
        let off_set = optional_content_default_off(&graph);
        assert!(!oc_is_hidden(&graph, ObjId::new(4, 0), &off_set));
    }
    // ---- §8.11.2.3 `/Intent` ----

    /// A doc whose single OCG is in `/D /OFF`, with `group_intent` on the
    /// group and `config_intent` on the configuration (empty string =
    /// the entry is absent).
    fn design_intent_off_set(group_intent: &str, config_intent: &str) -> usize {
        let g = if group_intent.is_empty() {
            String::new()
        } else {
            format!("/Intent {group_intent}")
        };
        let c = if config_intent.is_empty() {
            String::new()
        } else {
            format!("/Intent {config_intent}")
        };
        let objects: Vec<(u32, Vec<u8>)> = vec![
            (
                1,
                format!(
                    "<< /Type /Catalog /Pages 2 0 R /OCProperties \
                     << /OCGs [5 0 R] /D << /OFF [5 0 R] {c} >> >> >>"
                )
                .into_bytes(),
            ),
            (
                2,
                b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 10 10] >>".to_vec(),
            ),
            (3, b"<< /Type /Page /Parent 2 0 R >>".to_vec()),
            (4, b"<< /Type /OCG /Name (unused) >>".to_vec()),
            (5, format!("<< /Type /OCG /Name (A) {g} >>").into_bytes()),
        ];
        let doc = build_pdf(&objects);
        optional_content_default_off(&doc.view()).len()
    }

    /// **A `Design`-only group does not hide content in a `View`
    /// render.**
    ///
    /// §8.11.2.3: `/Design` is the author's structural organisation of
    /// artwork, and a configuration's intent set selects which groups
    /// participate in visibility at all. Until `/Intent` was read, a
    /// group marked `Design` and listed in `/OFF` blanked out content for
    /// a reader that had never asked to see design layers.
    #[test]
    fn a_design_only_group_does_not_hide_in_a_view_configuration() {
        assert_eq!(
            design_intent_off_set("/Design", ""),
            0,
            "the configuration defaults to /View, which /Design does not meet"
        );
        assert_eq!(
            design_intent_off_set("/Design", "/Design"),
            1,
            "a Design configuration DOES consider it"
        );
    }

    /// The defaults on both sides are `View`, so an ordinary document
    /// with no `/Intent` anywhere is unaffected — the case that must not
    /// have moved.
    #[test]
    fn absent_intent_on_both_sides_still_hides() {
        assert_eq!(design_intent_off_set("", ""), 1);
        assert_eq!(design_intent_off_set("/View", ""), 1);
    }

    /// Intent is a SET intersection, so a group naming both intents
    /// participates in either configuration.
    #[test]
    fn an_array_intent_intersects_rather_than_compares() {
        assert_eq!(design_intent_off_set("[/View /Design]", ""), 1);
        assert_eq!(design_intent_off_set("[/View /Design]", "/Design"), 1);
        assert_eq!(design_intent_off_set("[/Design]", ""), 0);
    }

    /// Table 101's `All` on the configuration considers every group
    /// whatever its intent.
    #[test]
    fn a_config_intent_of_all_considers_every_group() {
        assert_eq!(design_intent_off_set("/Design", "/All"), 1);
        assert_eq!(design_intent_off_set("/Anything", "/All"), 1);
    }

    /// **An EMPTY configuration intent array makes everything visible.**
    ///
    /// The one case where fewer intents means MORE visible content.
    /// §8.11.2.3 states it outright, and it is exactly the shape a
    /// "treat an empty array as no filter" reading gets backwards — that
    /// reading would hide the group instead.
    #[test]
    fn an_empty_config_intent_array_shows_everything() {
        assert_eq!(design_intent_off_set("/View", "[]"), 0);
        assert_eq!(design_intent_off_set("", "[]"), 0);
    }
    // ---- §8.11.2.2 `/VE` visibility expressions ----

    /// An OCMD carrying `ve` (raw PDF for the `/VE` value) plus an
    /// `/OCGs` + `/P` pair that would answer DIFFERENTLY, so every test
    /// below shows which of the two was actually consulted.
    ///
    /// Groups 5 and 6 exist; `off` says which are hidden. `/P /AllOn`
    /// with both listed means the fallback answers "visible only when
    /// both are on".
    fn ocmd_ve_hidden(ve: &str, five_off: bool, six_off: bool) -> bool {
        let mut off = String::from("/OFF [");
        if five_off {
            off.push_str("5 0 R ");
        }
        if six_off {
            off.push_str("6 0 R");
        }
        off.push(']');
        let ve_entry = if ve.is_empty() {
            String::new()
        } else {
            format!("/VE {ve}")
        };
        let objects: Vec<(u32, Vec<u8>)> = vec![
            (
                1,
                format!(
                    "<< /Type /Catalog /Pages 2 0 R /OCProperties \
                     << /OCGs [5 0 R 6 0 R] /D << {off} >> >> >>"
                )
                .into_bytes(),
            ),
            (
                2,
                b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 10 10] >>".to_vec(),
            ),
            (3, b"<< /Type /Page /Parent 2 0 R >>".to_vec()),
            (
                4,
                format!("<< /Type /OCMD /OCGs [5 0 R 6 0 R] /P /AllOn {ve_entry} >>").into_bytes(),
            ),
            (5, b"<< /Type /OCG /Name (A) >>".to_vec()),
            (6, b"<< /Type /OCG /Name (B) >>".to_vec()),
        ];
        let doc = build_pdf(&objects);
        let graph = doc.view();
        let off_set = optional_content_default_off(&graph);
        oc_is_hidden(&graph, ObjId::new(4, 0), &off_set)
    }

    /// **`/VE` overrides `/OCGs` + `/P`.**
    ///
    /// The fixture's `/P /AllOn` says "visible only when BOTH groups are
    /// on". The expression says `Or`, which is satisfied by one. With
    /// group B off, the two answers differ — so this test says which one
    /// pdfcer used, and §8.11.2.2 requires the expression.
    #[test]
    fn a_visibility_expression_overrides_the_p_policy() {
        assert!(
            !ocmd_ve_hidden("[/Or 5 0 R 6 0 R]", false, true),
            "Or is satisfied by A alone; /P /AllOn would have hidden it"
        );
        assert!(
            ocmd_ve_hidden("[/Or 5 0 R 6 0 R]", true, true),
            "with both off, Or is false and the content is hidden"
        );
    }

    /// `And` and `Not`, including the nesting that makes `/VE` worth
    /// having at all — no `/P` policy can express "A but not B".
    #[test]
    fn and_or_and_not_compose() {
        assert!(!ocmd_ve_hidden("[/And 5 0 R 6 0 R]", false, false));
        assert!(ocmd_ve_hidden("[/And 5 0 R 6 0 R]", false, true));
        assert!(ocmd_ve_hidden("[/Not 5 0 R]", false, false));
        assert!(!ocmd_ve_hidden("[/Not 5 0 R]", true, false));
        // A but not B — the case /P cannot express.
        let expr = "[/And 5 0 R [/Not 6 0 R]]";
        assert!(!ocmd_ve_hidden(expr, false, true), "A on, B off => visible");
        assert!(ocmd_ve_hidden(expr, false, false), "B on => hidden");
        assert!(ocmd_ve_hidden(expr, true, true), "A off => hidden");
    }

    /// **An expression pdfcer cannot evaluate falls back to `/P`,
    /// rather than defaulting to visible or hidden.**
    ///
    /// §8.11.2.2 NOTE 2 tells authors to supply `/OCGs` + `/P` alongside
    /// `/VE` precisely so a reader without expression support has
    /// something correct to use. So the fallback is the behaviour the
    /// standard designed for, not a repair pdfcer invented — and it is
    /// strictly better than the alternatives, which would either discard
    /// the author's `/P` or remove content because a *hint* was
    /// unreadable.
    ///
    /// Each malformation here is checked against the `/P /AllOn` answer
    /// with one group off — which is "hidden" — and against the `Or`
    /// answer, which would be "visible". Getting `/P`'s answer is the
    /// proof that the fallback ran.
    #[test]
    fn an_unevaluable_expression_falls_back_to_the_p_policy() {
        for bad in [
            "[/Xor 5 0 R 6 0 R]", // not one of the three operators
            "[/Not 5 0 R 6 0 R]", // Not takes exactly one operand
            "[/And]",             // an operator with no operands
            "[5 0 R 6 0 R]",      // no operator at all
            "42",                 // not an array
            "[/Or (text)]",       // an operand that is neither OCG nor expression
        ] {
            assert!(
                ocmd_ve_hidden(bad, false, true),
                "{bad} must fall back to /P /AllOn, which hides when B is off"
            );
        }
        // And the control: a WELL-FORMED Or over the same state is
        // visible, so the assertions above are detecting the fallback
        // rather than an evaluator that hides everything.
        assert!(!ocmd_ve_hidden("[/Or 5 0 R 6 0 R]", false, true));
    }

    /// An absent `/VE` is the ordinary case and must reach `/P`
    /// untouched.
    #[test]
    fn an_absent_ve_leaves_the_p_policy_alone() {
        assert!(ocmd_ve_hidden("", false, true), "/P /AllOn with B off");
        assert!(!ocmd_ve_hidden("", false, false), "/P /AllOn with both on");
    }

    /// **A self-referential expression terminates.**
    ///
    /// `/VE` operands may be indirect, so an array can reference itself
    /// — legal syntax describing an infinite tree, the same hazard
    /// `/Order` carries. Without the guard this recurses until the stack
    /// ends; with it the expression is unevaluable and `/P` answers.
    #[test]
    fn a_self_referential_expression_does_not_recurse_forever() {
        let objects: Vec<(u32, Vec<u8>)> = vec![
            (
                1,
                b"<< /Type /Catalog /Pages 2 0 R /OCProperties \
                  << /OCGs [5 0 R] /D << /OFF [5 0 R] >> >> >>"
                    .to_vec(),
            ),
            (
                2,
                b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 10 10] >>".to_vec(),
            ),
            (3, b"<< /Type /Page /Parent 2 0 R >>".to_vec()),
            (
                4,
                b"<< /Type /OCMD /OCGs [5 0 R] /P /AnyOn /VE 6 0 R >>".to_vec(),
            ),
            (5, b"<< /Type /OCG /Name (A) >>".to_vec()),
            // The expression's only operand is the expression.
            (6, b"[/Or 6 0 R]".to_vec()),
        ];
        let doc = build_pdf(&objects);
        let graph = doc.view();
        let off_set = optional_content_default_off(&graph);
        assert!(
            oc_is_hidden(&graph, ObjId::new(4, 0), &off_set),
            "the cycle makes the expression unevaluable, so /P /AnyOn answers: A is off, so hidden"
        );
    }
    // ---- §8.11.4.4 `/AS` + `/Usage` auto-state ----

    /// A doc whose `/D` carries one `View`-event usage application over
    /// group 5, with `categories` and the group's `/Usage` supplied raw.
    /// Group 5 starts ON (nothing in `/OFF`).
    fn usage_off_set(categories: &str, usage: &str, magnification: f32) -> BTreeSet<ObjId> {
        let objects: Vec<(u32, Vec<u8>)> = vec![
            (
                1,
                format!(
                    "<< /Type /Catalog /Pages 2 0 R /OCProperties << /OCGs [5 0 R] \
                     /D << /AS [ << /Event /View /Category {categories} /OCGs [5 0 R] >> ] >> >> >>"
                )
                .into_bytes(),
            ),
            (
                2,
                b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 10 10] >>".to_vec(),
            ),
            (3, b"<< /Type /Page /Parent 2 0 R >>".to_vec()),
            (4, b"<< /Type /OCG /Name (unused) >>".to_vec()),
            (
                5,
                format!("<< /Type /OCG /Name (A) /Usage {usage} >>").into_bytes(),
            ),
        ];
        let doc = build_pdf(&objects);
        let graph = doc.view();
        let mut off = optional_content_default_off(&graph);
        let _ = apply_view_usage(&graph, &mut off, magnification);
        off
    }

    /// **`/View /ViewState /OFF` hides a group the `/D` state showed.**
    ///
    /// The base case: `/D` says nothing about group 5, so it is ON, and
    /// the usage application turns it off.
    #[test]
    fn a_view_state_of_off_hides_a_group_the_default_config_shows() {
        assert!(
            usage_off_set("[/View]", "<< /View << /ViewState /OFF >> >>", 1.0)
                .contains(&ObjId::new(5, 0))
        );
        assert!(
            !usage_off_set("[/View]", "<< /View << /ViewState /ON >> >>", 1.0)
                .contains(&ObjId::new(5, 0))
        );
    }

    /// **`Zoom` is half-open: `min` inclusive, `max` EXCLUSIVE.**
    ///
    /// §8.11.4.4: *"If the current magnification level of the document
    /// is greater than or equal to `min` and less than `max`, the ON
    /// state shall be used; otherwise, OFF shall be used."*
    ///
    /// The exact-boundary pair is the whole point of this test. A layer
    /// banded `[1.0, 2.0)` is ON at exactly 100 % and OFF at exactly
    /// 200 %, and an implementation that used `<=` on the upper bound
    /// would differ from the standard at precisely one magnification —
    /// which nobody discovers by accident, because nobody zooms to
    /// exactly 200 % on purpose.
    #[test]
    fn zoom_bounds_are_half_open_at_both_ends() {
        let band = "<< /Zoom << /min 1.0 /max 2.0 >> >>";
        let hidden = |m| usage_off_set("[/Zoom]", band, m).contains(&ObjId::new(5, 0));
        assert!(hidden(0.999), "below min is OFF");
        assert!(!hidden(1.0), "AT min is ON — the bound is inclusive");
        assert!(!hidden(1.999), "inside the band is ON");
        assert!(hidden(2.0), "AT max is OFF — the bound is exclusive");
        assert!(hidden(2.001), "above max is OFF");
    }

    /// An absent bound is unbounded on that side (Table 102: `min`
    /// defaults to 0, `max` to infinity).
    #[test]
    fn an_absent_zoom_bound_is_unbounded() {
        let only_min = "<< /Zoom << /min 2.0 >> >>";
        assert!(!usage_off_set("[/Zoom]", only_min, 1000.0).contains(&ObjId::new(5, 0)));
        assert!(usage_off_set("[/Zoom]", only_min, 1.0).contains(&ObjId::new(5, 0)));
        let only_max = "<< /Zoom << /max 2.0 >> >>";
        assert!(!usage_off_set("[/Zoom]", only_max, 0.01).contains(&ObjId::new(5, 0)));
        assert!(usage_off_set("[/Zoom]", only_max, 2.0).contains(&ObjId::new(5, 0)));
    }

    /// An empty or inverted range is left to degrade to permanently-OFF
    /// rather than repaired.
    ///
    /// The standard imposes no `min <= max` constraint and states no
    /// recovery. Silently swapping the bounds would show content at
    /// magnifications the document's own numbers exclude — inventing an
    /// intent from a malformation.
    #[test]
    fn an_inverted_zoom_range_is_not_repaired() {
        let inverted = "<< /Zoom << /min 5.0 /max 2.0 >> >>";
        for m in [1.0, 3.0, 10.0] {
            assert!(
                usage_off_set("[/Zoom]", inverted, m).contains(&ObjId::new(5, 0)),
                "an empty range admits nothing, at any magnification"
            );
        }
    }

    /// **A category the group does not carry yields NO recommendation
    /// — it does not vote `OFF`.**
    ///
    /// §8.11.4.4's aggregation sentence, read alone, makes a missing
    /// sub-dictionary an `OFF`. Its own `Print` bullet ("left
    /// unchanged") and its own EXAMPLE ("shall not be affected by zoom
    /// level changes") both say otherwise, and the clause's stated
    /// rationale for multiple applications — combining documents "and
    /// have their behaviour preserved" — is impossible under
    /// absent-means-OFF, because merging would black out every layer
    /// lacking a merged category.
    ///
    /// Here the group has a `/View` saying ON and no `/Zoom` at all,
    /// while both categories are requested. Under absent-means-OFF the
    /// group would be hidden; under the implemented reading the `/Zoom`
    /// simply abstains.
    #[test]
    fn a_category_the_group_lacks_abstains_rather_than_voting_off() {
        let off = usage_off_set("[/View /Zoom]", "<< /View << /ViewState /ON >> >>", 1.0);
        assert!(
            !off.contains(&ObjId::new(5, 0)),
            "the absent /Zoom must not veto the present /View"
        );
    }

    /// **A group with no `/Usage` at all is left exactly as `/D` had
    /// it** — in both directions, which is what "left unchanged" means
    /// and what a blanket `OFF` would break.
    #[test]
    fn a_group_with_no_usage_dictionary_keeps_its_default_state() {
        let objects: Vec<(u32, Vec<u8>)> = vec![
            (
                1,
                b"<< /Type /Catalog /Pages 2 0 R /OCProperties << /OCGs [5 0 R 6 0 R] \
                  /D << /OFF [6 0 R] /AS [ << /Event /View /Category [/View] \
                  /OCGs [5 0 R 6 0 R] >> ] >> >> >>"
                    .to_vec(),
            ),
            (
                2,
                b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 10 10] >>".to_vec(),
            ),
            (3, b"<< /Type /Page /Parent 2 0 R >>".to_vec()),
            (4, b"<< /Type /OCG /Name (unused) >>".to_vec()),
            (5, b"<< /Type /OCG /Name (on, no usage) >>".to_vec()),
            (6, b"<< /Type /OCG /Name (off, no usage) >>".to_vec()),
        ];
        let doc = build_pdf(&objects);
        let graph = doc.view();
        let mut off = optional_content_default_off(&graph);
        let notes = apply_view_usage(&graph, &mut off, 1.0);
        assert!(!off.contains(&ObjId::new(5, 0)), "was ON, stays ON");
        assert!(off.contains(&ObjId::new(6, 0)), "was OFF, stays OFF");
        assert_eq!(notes.groups_managed, 0, "no category decided anything");
        assert_eq!(notes.applications, 1, "the application was still examined");
    }

    /// **The conjunction is global and order-independent: `OFF`
    /// dominates.**
    ///
    /// §8.11.4.4: *"If a given optional content group appears in more
    /// than one `OCGs` array, its state shall be ON only if all
    /// categories in all the usage application dictionaries it appears
    /// in shall have a state of ON."*
    ///
    /// This is the OPPOSITE algebra to the `/D` `/ON`//`/OFF` arrays in
    /// the same clause, where order decides (decision 038). Both orders
    /// are tested so a last-writer-wins implementation fails one of
    /// them, whichever way round it was written.
    #[test]
    fn two_applications_conjoin_with_off_dominating_in_either_order() {
        for (first, second) in [("/ON", "/OFF"), ("/OFF", "/ON")] {
            let objects: Vec<(u32, Vec<u8>)> = vec![
                (
                    1,
                    b"<< /Type /Catalog /Pages 2 0 R /OCProperties << /OCGs [5 0 R] /D << /AS [ \
                     << /Event /View /Category [/View] /OCGs [5 0 R] >> \
                     << /Event /View /Category [/Print] /OCGs [5 0 R] >> ] >> >> >>"
                        .to_vec(),
                ),
                (
                    2,
                    b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 10 10] >>".to_vec(),
                ),
                (3, b"<< /Type /Page /Parent 2 0 R >>".to_vec()),
                (4, b"<< /Type /OCG /Name (unused) >>".to_vec()),
                (
                    5,
                    format!(
                        "<< /Type /OCG /Name (A) /Usage << /View << /ViewState {first} >> \
                         /Print << /PrintState {second} >> >> >>"
                    )
                    .into_bytes(),
                ),
            ];
            let doc = build_pdf(&objects);
            let graph = doc.view();
            let mut off = optional_content_default_off(&graph);
            let _ = apply_view_usage(&graph, &mut off, 1.0);
            assert!(
                off.contains(&ObjId::new(5, 0)),
                "one OFF anywhere hides the group, whichever application carried it ({first}/{second})"
            );
        }
    }

    /// **A non-`View` event is counted and not applied.**
    ///
    /// §8.11.4.5 scopes a viewer's examination to `Event` `View`;
    /// `Print` and `Export` apply only for the duration of that
    /// operation and then revert. Applying a `/Print` dictionary at
    /// viewing time would hide content on screen that the document only
    /// asked to hide on paper.
    #[test]
    fn a_print_event_application_is_not_applied_when_viewing() {
        let objects: Vec<(u32, Vec<u8>)> = vec![
            (
                1,
                b"<< /Type /Catalog /Pages 2 0 R /OCProperties << /OCGs [5 0 R] /D << /AS [ \
                  << /Event /Print /Category [/View] /OCGs [5 0 R] >> ] >> >> >>"
                    .to_vec(),
            ),
            (
                2,
                b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 10 10] >>".to_vec(),
            ),
            (3, b"<< /Type /Page /Parent 2 0 R >>".to_vec()),
            (4, b"<< /Type /OCG /Name (unused) >>".to_vec()),
            (
                5,
                b"<< /Type /OCG /Name (A) /Usage << /View << /ViewState /OFF >> >> >>".to_vec(),
            ),
        ];
        let doc = build_pdf(&objects);
        let graph = doc.view();
        let mut off = optional_content_default_off(&graph);
        let notes = apply_view_usage(&graph, &mut off, 1.0);
        assert!(
            !off.contains(&ObjId::new(5, 0)),
            "a Print event does not act on screen"
        );
        assert_eq!(
            notes.non_view_events, 1,
            "and it is counted, not ignored silently"
        );
        assert_eq!(notes.applications, 0);
    }

    /// **`Event` and `Category` sharing names does not conflate them**
    /// (§8.11.4.4 NOTE 3).
    ///
    /// `<< /Event /View /Category [/Zoom] >>` is legal: the event says
    /// WHEN to apply, the category says WHICH usage entry to read. An
    /// implementation that keyed the category off the event name would
    /// read `/View` here and find nothing.
    #[test]
    fn a_view_event_can_request_a_zoom_category() {
        let off = usage_off_set("[/Zoom]", "<< /Zoom << /min 4.0 >> >>", 1.0);
        assert!(
            off.contains(&ObjId::new(5, 0)),
            "the Zoom category was read under a View event"
        );
    }

    /// **Categories pdfcer cannot evaluate are counted, not guessed.**
    ///
    /// `Language` and `User` need a locale and an identity pdfcer has no
    /// concept of; `CreatorInfo` and `PageElement` have no defined
    /// effect on state at all. Guessing at any of them would move
    /// content on the page for a reason pdfcer could not explain.
    #[test]
    fn unevaluable_categories_are_disclosed_rather_than_guessed() {
        let objects: Vec<(u32, Vec<u8>)> = vec![
            (
                1,
                b"<< /Type /Catalog /Pages 2 0 R /OCProperties << /OCGs [5 0 R] /D << /AS [ \
                  << /Event /View /Category [/Language /User] /OCGs [5 0 R] >> ] >> >> >>"
                    .to_vec(),
            ),
            (
                2,
                b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 10 10] >>".to_vec(),
            ),
            (3, b"<< /Type /Page /Parent 2 0 R >>".to_vec()),
            (4, b"<< /Type /OCG /Name (unused) >>".to_vec()),
            (
                5,
                b"<< /Type /OCG /Name (A) /Usage << /Language << /Lang (de-DE) >> \
                  /User << /Type /Ind /Name (someone) >> >> >>"
                    .to_vec(),
            ),
        ];
        let doc = build_pdf(&objects);
        let graph = doc.view();
        let mut off = optional_content_default_off(&graph);
        let notes = apply_view_usage(&graph, &mut off, 1.0);
        assert!(!off.contains(&ObjId::new(5, 0)), "state untouched");
        assert_eq!(notes.categories_unevaluable, 2);
        assert_eq!(notes.groups_managed, 0);
    }

    // -----------------------------------------------------------------
    // `/Link` destinations (§12.5.6.5, Table 173) — `Pass 222.0`
    // -----------------------------------------------------------------

    /// A two-page document whose page 1 carries the given `/Annots` text
    /// and whose catalog carries the given extra text (a `/Names` tree,
    /// typically). Page 1 is object 3, page 2 is object 4.
    ///
    /// Deliberately TWO pages: a one-page fixture cannot tell a correct
    /// `page_index` from a hard-coded `0`, which is the single most
    /// likely defect in a destination resolver and the reason a
    /// default-valued fixture cannot falsify a carry.
    fn two_page_doc_with_links(
        annots: &str,
        catalog_extra: &str,
        extra: &[(u32, Vec<u8>)],
    ) -> Document {
        let mut objects: Vec<(u32, Vec<u8>)> = vec![
            (
                1,
                format!("<< /Type /Catalog /Pages 2 0 R {catalog_extra} >>").into_bytes(),
            ),
            (
                2,
                b"<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /MediaBox [0 0 612 792] \
                  /Resources << >> >>"
                    .to_vec(),
            ),
            (
                3,
                format!("<< /Type /Page /Parent 2 0 R /Annots {annots} >>").into_bytes(),
            ),
            (4, b"<< /Type /Page /Parent 2 0 R >>".to_vec()),
        ];
        objects.extend_from_slice(extra);
        build_pdf(&objects)
    }

    /// Would catch: a `/GoTo` action's `/D` array not being followed at
    /// all — the exact gap pdfcer-gui reported, where `action_type` said
    /// `GoTo` and nothing could say where.
    ///
    /// Also pins the `/FitR` view through, because a viewer that lands on
    /// the right page at the wrong zoom is a visible defect, and pins the
    /// page index to **1** (the second page) so a hard-coded zero fails.
    #[test]
    fn a_goto_action_on_a_link_resolves_to_a_page_and_a_view() {
        let doc = two_page_doc_with_links(
            "[5 0 R]",
            "",
            &[(
                5,
                b"<< /Type /Annot /Subtype /Link /Rect [10 20 110 40] \
                  /A << /S /GoTo /D [4 0 R /FitR 76 119 687 558] >> >>"
                    .to_vec(),
            )],
        );
        let graph = doc.view();
        let reader = DestinationReader::new(&graph);
        let found = page_link_destinations(&graph, ObjId::new(3, 0), &reader);

        assert_eq!(found.links_without_destination, 0);
        assert_eq!(found.links.len(), 1);
        let link = &found.links[0];
        assert_eq!(link.annots_index, 0);
        assert_eq!(link.id, Some(ObjId::new(5, 0)));
        let rect = link.rect.expect("Table 173 makes /Rect required");
        assert!((rect.llx - 10.0).abs() < 1e-9 && (rect.ury - 40.0).abs() < 1e-9);
        match &link.destination {
            Destination::Page { page_index, view } => {
                assert_eq!(*page_index, 1, "the SECOND page, not a defaulted zero");
                match view {
                    DestView::FitR {
                        left,
                        bottom,
                        right,
                        top,
                    } => {
                        // Table 151 lets any of the four be null, so
                        // each is an Option — `Some` here is half the
                        // assertion, the value is the other half.
                        assert_eq!(*left, Some(76.0));
                        assert_eq!(*bottom, Some(119.0));
                        assert_eq!(*right, Some(687.0));
                        assert_eq!(*top, Some(558.0));
                    }
                    other => panic!("expected FitR, got {other:?}"),
                }
            }
            other => panic!("expected a resolved page, got {other:?}"),
        }
    }

    /// Would catch: the `/Names → /Dests` name-tree path not being walked
    /// for a LINK, which is the half a bookmark-only resolver would have
    /// silently lacked — every by-name link would look broken.
    #[test]
    fn a_link_by_name_resolves_through_the_names_tree() {
        let doc = two_page_doc_with_links(
            "[5 0 R]",
            "/Names << /Dests 6 0 R >>",
            &[
                (
                    5,
                    b"<< /Type /Annot /Subtype /Link /Rect [0 0 50 50] \
                      /A << /S /GoTo /D (chapter-two) >> >>"
                        .to_vec(),
                ),
                (
                    6,
                    b"<< /Names [(chapter-two) [4 0 R /XYZ 0 792 null]] >>".to_vec(),
                ),
            ],
        );
        let graph = doc.view();
        let reader = DestinationReader::new(&graph);
        assert_eq!(reader.named_destination_count(), 1);
        let found = page_link_destinations(&graph, ObjId::new(3, 0), &reader);

        assert_eq!(found.links.len(), 1);
        match &found.links[0].destination {
            Destination::Page { page_index, view } => {
                assert_eq!(*page_index, 1);
                // Table 151: a NULL zoom means "retain the current
                // magnification". A viewer that read it as 0 would zoom
                // the page out of existence.
                assert!(view.zoom_is_retain(), "null zoom must mean retain");
            }
            other => panic!("expected a resolved page, got {other:?}"),
        }
    }

    /// Would catch: a link's direct `/Dest` (rather than `/A`) being
    /// ignored. Table 173 permits either, and the two are mutually
    /// exclusive — a resolver that only read `/A` would break every link
    /// written the older way.
    #[test]
    fn a_link_may_carry_dest_directly_and_it_wins_over_an_action() {
        let doc = two_page_doc_with_links(
            "[5 0 R]",
            "",
            &[(
                5,
                // Malformed on purpose: Table 173 says /Dest "shall not
                // be present if an A entry is present". pdfcer takes
                // /Dest, matching the outline path, and COUNTS the
                // conflict rather than silently picking.
                b"<< /Type /Annot /Subtype /Link /Rect [0 0 50 50] \
                  /Dest [4 0 R /Fit] \
                  /A << /S /GoTo /D [3 0 R /Fit] >> >>"
                    .to_vec(),
            )],
        );
        let graph = doc.view();
        let reader = DestinationReader::new(&graph);
        let dict_obj = graph.resolved(ObjId::new(5, 0));
        let dict = dict_obj.as_dict().expect("annotation dictionary");
        let (resolved, diagnostics) = reader.destination_with_diagnostics(&graph, dict);

        assert_eq!(diagnostics.dest_and_action_both_present, 1);
        match resolved {
            Some(Destination::Page { page_index, .. }) => {
                assert_eq!(page_index, 1, "/Dest wins, so page 2 not page 1");
            }
            other => panic!("expected /Dest to win, got {other:?}"),
        }
    }

    /// Would catch: a `/URI` link being reported as a page jump, or as
    /// nothing at all. Both are wrong in opposite directions — the first
    /// navigates the operator somewhere arbitrary, the second hides that
    /// the link exists.
    #[test]
    fn a_uri_link_is_disclosed_as_a_non_navigation_never_as_a_page() {
        let doc = two_page_doc_with_links(
            "[5 0 R]",
            "",
            &[(
                5,
                b"<< /Type /Annot /Subtype /Link /Rect [0 0 50 50] \
                  /A << /S /URI /URI (https://example.invalid/) >> >>"
                    .to_vec(),
            )],
        );
        let graph = doc.view();
        let reader = DestinationReader::new(&graph);
        let found = page_link_destinations(&graph, ObjId::new(3, 0), &reader);

        assert_eq!(found.links.len(), 1);
        assert_eq!(found.links_without_destination, 0);
        match &found.links[0].destination {
            Destination::NonNavigation { action, .. } => {
                assert_eq!(
                    action.as_ref().map(Name::as_bytes),
                    Some(&b"URI"[..]),
                    "the action type is the disclosure"
                );
            }
            other => panic!("a /URI is not a page jump, got {other:?}"),
        }
    }

    /// Would catch: a link with neither `/Dest` nor `/A` being dropped
    /// silently, which would make a page of wholly-broken links
    /// indistinguishable from a page with no links.
    ///
    /// Sabotage note: deleting the `links_without_destination` increment
    /// makes this test fail on the counter alone — the `links` vector is
    /// empty either way, which is exactly why the counter had to exist.
    #[test]
    fn a_link_that_goes_nowhere_is_counted_not_dropped() {
        let doc = two_page_doc_with_links(
            "[5 0 R 6 0 R]",
            "",
            &[
                (
                    5,
                    b"<< /Type /Annot /Subtype /Link /Rect [0 0 50 50] >>".to_vec(),
                ),
                // A non-link annotation on the same page must not be
                // counted by either field.
                (
                    6,
                    b"<< /Type /Annot /Subtype /Square /Rect [0 0 9 9] >>".to_vec(),
                ),
            ],
        );
        let graph = doc.view();
        let reader = DestinationReader::new(&graph);
        let found = page_link_destinations(&graph, ObjId::new(3, 0), &reader);

        assert!(found.links.is_empty());
        assert_eq!(
            found.links_without_destination, 1,
            "the /Square must not be counted; the broken /Link must be"
        );
    }

    /// Would catch: `annots_index` being the position in the RESULT
    /// rather than in `/Annots`, which would make every
    /// `delete-annotation` built on it address the wrong object once a
    /// page held anything other than links.
    #[test]
    fn annots_index_is_the_array_position_not_the_result_position() {
        let doc = two_page_doc_with_links(
            "[5 0 R 6 0 R 7 0 R]",
            "",
            &[
                (
                    5,
                    b"<< /Type /Annot /Subtype /Square /Rect [0 0 9 9] >>".to_vec(),
                ),
                (
                    6,
                    b"<< /Type /Annot /Subtype /Widget /Rect [0 0 9 9] \
                      /A << /S /GoTo /D [4 0 R /Fit] >> >>"
                        .to_vec(),
                ),
                (
                    7,
                    b"<< /Type /Annot /Subtype /Link /Rect [0 0 9 9] \
                      /A << /S /GoTo /D [4 0 R /Fit] >> >>"
                        .to_vec(),
                ),
            ],
        );
        let graph = doc.view();
        let reader = DestinationReader::new(&graph);
        let found = page_link_destinations(&graph, ObjId::new(3, 0), &reader);

        assert_eq!(found.links.len(), 1, "the /Widget is deliberately excluded");
        assert_eq!(
            found.links[0].annots_index, 2,
            "third in /Annots, first in the result"
        );

        // …but the same widget IS reachable through the per-annotation
        // route, which is the documented division of labour.
        let widget = page_annotations(&graph, ObjId::new(3, 0))
            .into_iter()
            .find(Annotation::is_widget)
            .expect("the widget is on the page");
        assert!(
            matches!(
                widget.destination(&graph, &reader),
                Some(Destination::Page { page_index: 1, .. })
            ),
            "a pushbutton's /A is resolvable, just not by page_link_destinations"
        );
    }

    /// Would catch: a destination naming an object that is not a page
    /// being reported as `Page { page_index: 0 }` — the residue of a page
    /// delete, presented as a working link to the front of the document.
    #[test]
    fn a_link_to_a_deleted_page_is_unmapped_never_page_zero() {
        let doc = two_page_doc_with_links(
            "[5 0 R]",
            "",
            &[
                (
                    5,
                    // Object 6 is a plain dictionary, not a page in the tree.
                    b"<< /Type /Annot /Subtype /Link /Rect [0 0 50 50] \
                  /A << /S /GoTo /D [6 0 R /Fit] >> >>"
                        .to_vec(),
                ),
                (6, b"<< /Type /Whatever >>".to_vec()),
            ],
        );
        let graph = doc.view();
        let reader = DestinationReader::new(&graph);
        assert!(
            reader.page_tree_error().is_none(),
            "the tree itself is fine"
        );
        let found = page_link_destinations(&graph, ObjId::new(3, 0), &reader);

        match &found.links[0].destination {
            Destination::UnmappedPage { page, .. } => {
                assert_eq!(*page, Some(ObjId::new(6, 0)), "the failed id is kept");
            }
            other => panic!("expected UnmappedPage, got {other:?}"),
        }
    }
}
