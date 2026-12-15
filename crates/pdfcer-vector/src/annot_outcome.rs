//! What the annotation edit verbs take and report: ink edits and reshapes,
//! resize options, review states, text-annotation style changes and the
//! forecasts a reshape preview gives. Re-exported by `pdfcer_core::edit`.

use pdfcer_forms::annot_author::StampLabelFit;
use pdfcer_model::object::ObjId;
use pdfcer_model::page_tree;

use std::collections::BTreeMap;

use pdfcer_session::kind::{InkEditKind, VertexEditKind};

use crate::{Bounds, Point};

/// An edit to one `/Ink` annotation's `/InkList` (`Pass 278.0`).
///
/// # Why `/Ink` has its own edit type instead of joining [`VertexEdit`]
///
/// `/InkList` (§12.5.6.13, Table 182) is an array **of** arrays — one point
/// list per stroke — so a point inside it needs **two** indices, and
/// [`VertexEdit`] carries one. Widening `VertexEdit` with an optional stroke
/// would have made every existing `/Polygon` caller's index mean "the stroke
/// index is `None`", which is a sentence about `/Ink` appearing in code that
/// has nothing to do with it.
///
/// It is also a **relaxation**: `reshape_annotation` refused `/Ink` by name,
/// and decision 144's corollary is that a capability which relaxes a
/// constraint gets a **new name** while only one that tightens may be added in
/// place. Tightening turns silent wrong answers into refusals; relaxing turns
/// refusals into silent answers, and a caller that was relying on the refusal
/// has no way to notice.
///
/// # Why there are stroke operations and not only point operations
///
/// The requesting shell asked for this and gave the reason: *"a stroke that
/// arrived from another producer may not be simplified, and per-point anchors
/// on a 400-point stroke are unusable as a UI regardless of what the engine
/// offers."* [`Self::ReplaceStroke`] and [`Self::MoveStroke`] let a front end
/// offer "reshape this stroke" or "nudge this stroke" without pretending 400
/// anchors are a control. What anchors it draws, and how it decimates them, is
/// its problem and not this crate's.
///
/// Not `Copy`: [`Self::ReplaceStroke`] owns its point list.
#[derive(Debug, Clone, PartialEq)]
pub enum InkEdit {
    /// Move point `point` of stroke `stroke` by a page-space `(dx, dy)`.
    MovePoint {
        /// Which stroke of the `/InkList`.
        stroke: usize,
        /// Which point within that stroke.
        point: usize,
        /// Page-space x displacement, points.
        dx: f64,
        /// Page-space y displacement, points.
        dy: f64,
    },
    /// Insert a new point immediately after `after`, at page-space `at`.
    ///
    /// `after == len - 1` extends the stroke past its current end, which is
    /// the "keep drawing where I stopped" gesture. An ink stroke is open by
    /// definition, so unlike a `/Polygon` there is no closing segment to
    /// split.
    InsertPoint {
        /// Which stroke.
        stroke: usize,
        /// The index of the first point of the segment being split.
        after: usize,
        /// Where the new point goes, page space, points.
        at: Point,
    },
    /// Remove point `point` from stroke `stroke`.
    ///
    /// Refused at a floor of two: a one-point stroke has no segment to draw,
    /// and §12.5.6.13's "points along the path … connected by straight lines
    /// or curves" describes a path, not a dot. Use [`Self::RemoveStroke`] to
    /// get rid of the whole stroke — a verb that says what it does rather than
    /// a remove that silently becomes one.
    RemovePoint {
        /// Which stroke.
        stroke: usize,
        /// Which point within it.
        point: usize,
    },
    /// Replace one stroke's entire point list.
    ///
    /// The shape a front end uses after letting the operator redraw a stroke,
    /// or after simplifying one. The other strokes are untouched, which is
    /// what makes this different from deleting the annotation and authoring a
    /// new one: `/C`, `/CA`, `/BS`, `/T`, `/Popup`, the object id and every
    /// key pdfcer does not own all survive.
    ReplaceStroke {
        /// Which stroke.
        stroke: usize,
        /// Its new points, in order. At least two.
        points: Vec<(f64, f64)>,
    },
    /// Translate every point of one stroke by `(dx, dy)`.
    ///
    /// Distinct from [`EditSession::move_annotation`], which moves **all** the
    /// strokes because it moves the whole annotation.
    MoveStroke {
        /// Which stroke.
        stroke: usize,
        /// Page-space x displacement, points.
        dx: f64,
        /// Page-space y displacement, points.
        dy: f64,
    },
    /// Remove a whole stroke from the `/InkList`.
    ///
    /// Refused when it is the last one: an `/Ink` with an empty `/InkList`
    /// draws nothing and is not a shape the standard describes. Deleting the
    /// annotation is [`EditSession::delete_annotation`], and it is a different
    /// promise to the operator — it takes the comment, the reply thread and
    /// the pop-up with it.
    RemoveStroke {
        /// Which stroke.
        stroke: usize,
    },
}

impl InkEdit {
    /// Which of the six this is, without its payload — what rides in the
    /// undo log.
    #[must_use]
    pub const fn kind(&self) -> InkEditKind {
        match self {
            Self::MovePoint { .. } => InkEditKind::PointMoved,
            Self::InsertPoint { .. } => InkEditKind::PointInserted,
            Self::RemovePoint { .. } => InkEditKind::PointRemoved,
            Self::ReplaceStroke { .. } => InkEditKind::StrokeReplaced,
            Self::MoveStroke { .. } => InkEditKind::StrokeMoved,
            Self::RemoveStroke { .. } => InkEditKind::StrokeRemoved,
        }
    }

    /// Which stroke of the `/InkList` this edit names.
    ///
    /// Every variant names exactly one, which is what makes an undo label able
    /// to say *which* stroke without the payload.
    #[must_use]
    pub const fn stroke(&self) -> usize {
        match self {
            Self::MovePoint { stroke, .. }
            | Self::InsertPoint { stroke, .. }
            | Self::RemovePoint { stroke, .. }
            | Self::ReplaceStroke { stroke, .. }
            | Self::MoveStroke { stroke, .. }
            | Self::RemoveStroke { stroke } => *stroke,
        }
    }
}

/// What a vertex edit did — or, from [`crate::edit::Dimensions::vertex_edit_preview`],
/// what it would do (`Pass 107.0`).
///
/// # This IS the rule-4 disclosure, and it is the reason the verb returns
/// anything at all
///
/// A vertex edit re-measures. The number the ce dimension prints changes as a
/// direct consequence of the drag, and project rule 4's obligation is that
/// pdfcer never goes silent about something it computed — while decision 059
/// forbids marking anything on the page. Both are satisfied by the same thing:
/// the shape and its new label render exactly as they will render after Save,
/// and the *change* is stated off-canvas from these fields.
///
/// `Self::previous_label` is carried for one reason: a status line reading
/// *"12.40 m → 13.85 m"* is a disclosure, and one reading *"13.85 m"* is just
/// the number, which the operator can already see baked into the drawing. The
/// shell cannot reconstruct the old value after the fact — the geometry it was
/// derived from is gone.
/// What [`EditSession::paste_objects`] did — and what
/// [`EditSession::paste_preview`] says it *would* do (`Pass 120.0`).
///
/// One type for both, for the same reason [`TransformOutcome`] is: the preview
/// is the verb's own planner run without the commit, so a caller comparing the
/// two compares the same fields.
#[derive(Debug, Clone, PartialEq)]
pub struct PasteOutcome {
    /// How many content objects were placed.
    pub objects_pasted: u64,
    /// How many **annotations** were placed (`Pass 120.4`) — markup and ce
    /// dimensions. An annotation the clip carries but this cut will not paste
    /// (a widget) is **not** counted here and earns a disclosure instead, so
    /// this number and `clip.annotation_count()` disagreeing is the signal
    /// that something was refused.
    pub annotations_pasted: u64,
    /// How many resource bindings the destination page gained.
    ///
    /// **Not noise, and worth showing somewhere.** Every paste adds fresh
    /// `/Resources` entries — a font, an XObject, an `/ExtGState` — because
    /// reusing the source's name would make correctness depend on a
    /// coincidence the destination page does not preserve. A shell that pastes
    /// the same clip forty times and wonders why the file grew has the answer
    /// here.
    pub resources_added: u64,
    /// The page-space bounds the pasted content occupies **after** `at` is
    /// applied — computed by mapping all four corners, so it is right for a
    /// rotation and not only for a translation.
    ///
    /// This is what a shell draws its paste outline from, which is why
    /// [`EditSession::paste_preview`] exists at all.
    pub bbox: Bounds,
    /// How many pasted annotations were replies whose reply link was not
    /// carried ([`ObjectClip::replies_unthreaded`](crate::ObjectClip::replies_unthreaded),
    /// `Pass 253.4`). They arrive as standalone comments; a non-zero count
    /// also adds a line to [`Self::disclosures`].
    pub replies_unthreaded: u64,
    /// Keys pasted annotations lost because they named an object in the
    /// source document, by key name (`StructParent`, `Popup`, `IRT`), with
    /// how many annotations lost each. A non-zero `StructParent` or `Popup`
    /// count also adds a line to [`Self::disclosures`]; `IRT` is the count
    /// [`Self::replies_unthreaded`] already discloses.
    pub dropped_keys: BTreeMap<String, u64>,
    /// Every operator-facing disclosure, verbatim. Empty for an ordinary
    /// paste.
    pub disclosures: Vec<String>,
}

/// What [`EditSession::add_markup_as_content`] drew.
#[derive(Debug, Clone, PartialEq)]
pub struct MarkupContentOutcome {
    /// The page objects the shape became, as indices into
    /// [`EditSession::page_objects`] after the call. They are the last
    /// objects on the page; this is the range a shell selects to hand the new
    /// shape to the move, transform and delete verbs. A shape can be more
    /// than one object (an arrow's line and its head).
    pub objects: std::ops::Range<usize>,
    /// The paste the shape was committed through: its page-space bounds, the
    /// resource bindings the page gained, and every disclosure.
    pub paste: PasteOutcome,
}

/// What [`EditSession::adopt_widget`] did — returned rather than inferred,
/// because two of these facts are invisible from the widget afterwards.
///
/// `renamed` and `acroform_created` cannot be recovered by re-reading the
/// document: a widget whose `/T` was changed looks exactly like one that
/// always had that name, and an `/AcroForm` pdfcer just created looks exactly
/// like one that was always there. A shell that wants to tell the operator
/// *"this control was renamed to avoid a clash"* has only this struct to
/// learn it from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdoptOutcome {
    /// The adopted field's object id.
    ///
    /// The **same id as the widget**, and that is not an oversight: a merged
    /// field-widget (§12.7.3.1) is one dictionary serving as both, so there
    /// is no separate field object to return. A shell holding a widget id
    /// and a field id for this control is holding the same number twice.
    pub field_id: ObjId,
    /// The field's fully qualified name after adoption.
    pub name: String,
    /// `/FT` as a bare name — `"Tx"`, `"Btn"`, `"Ch"`, `"Sig"`.
    ///
    /// `None` means the widget carries no `/FT`. Legal (§12.7.3.1 makes the
    /// key inheritable) but consequential once adopted at the top level,
    /// where there is no ancestor left to inherit from: the field has no
    /// type at all, and a viewer cannot decide how to render or fill it.
    /// Worth surfacing.
    pub field_type: Option<String>,
    /// Whether `/T` was changed — i.e. the caller supplied a `name` that
    /// differed from the widget's own.
    pub renamed: bool,
    /// Whether the document had no `/AcroForm` and pdfcer created one.
    ///
    /// A document that gains its first form field also gains `/DR` and
    /// `/DA`, and becomes a form document in a way a shell may want to
    /// mention — it changes what other tools will offer to do with the file.
    pub acroform_created: bool,
}

/// A property the original annotation carried that pdfcer's regenerated
/// appearance does **not** reproduce.
///
/// The disclosure half of [`EditSession::set_markup_style`], and the
/// reason that verb regenerates rather than refuses. Regeneration draws
/// the shape pdfcer models; anything the file expressed *outside* that
/// model is gone from the new appearance even though its dictionary key
/// survives. Silently dropping a cloudy border while reporting "colour
/// changed" is exactly what rule 4 forbids, so each one is named.
///
/// Note what this is **not**: it is not a warning that the edit failed,
/// and it is not a gate. The edit happened. This says what it cost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum DroppedProperty {
    /// `/BE` — a border effect (§12.5.4, Table 167): the "cloudy"
    /// hand-drawn outline Acrobat offers.
    ///
    /// **NARROWED 2026-08-18 by `Pass 82.0`.** This read *"pdfcer authors
    /// straight edges only, so a regenerated appearance is a plain
    /// outline."* The first clause is now false — pdfcer authors cloudy
    /// borders, via [`MarkupSpec::Cloud`] and `Square { border_effect }`.
    ///
    /// **The drop is still real, and it is narrower than it was.** It is
    /// not about what pdfcer can draw; it is about what survives a
    /// **round trip through a spec**. Reconstructing a `MarkupSpec` from
    /// an existing annotation deliberately does **not** read `/BE` back
    /// (see `annot_author`'s spec reader), so a **foreign** cloudy
    /// annotation — one Acrobat authored — that pdfcer then regenerates
    /// comes back a plain outline. A cloud pdfcer authored itself is
    /// unaffected, because its intensity is in the spec it was built
    /// from.
    ///
    /// **NARROWED BY `Pass 98.0` (2026-08-19) — this is no longer
    /// reported for the case it was written about.**
    ///
    /// A cloudy `/BE << /S /C >>` on a `/Square` or a `/Polygon` is now
    /// **read back** into the spec and re-baked, so nothing is dropped and
    /// nothing is disclosed. This variant now fires only where pdfcer
    /// genuinely cannot carry the effect: on `/Circle`, `/PolyLine`,
    /// `/Line` and `/Ink`, whose specs have no border-effect field, and on
    /// a `/BE` whose `/S` is not `/C` (Table 167's solid default, or a name
    /// from a future extension).
    ///
    /// The superseded reasoning is kept because it explains the shape of
    /// the fix rather than merely being wrong: *"`MarkupStyle` carries
    /// colour and width and has no `border_effect` field, so
    /// `set_markup_style` cannot express one … so this variant reports a
    /// foreign `/BE` that was never in a pdfcer spec to begin with."* That
    /// was exactly right, and `Pass 98.0` closed it from the other end —
    /// by putting the `/BE` **into the spec** on the way in, so the
    /// restyle re-authors it without `MarkupStyle` ever needing a field
    /// for it.
    ///
    /// Where it still fires, the old consequence still holds: the `/BE`
    /// key is left in the dictionary, so a reader that synthesizes from
    /// properties still sees it — but pdfcer's own `/AP` does not draw it,
    /// and under R43 that is what gets painted.
    BorderEffect,
    /// `/BS` `/S` named a border style pdfcer does not author — `/B`
    /// beveled, `/I` inset or `/U` underline (§12.5.4, Table 166).
    ///
    /// **NARROWED BY `Pass 258.0`, exactly as [`Self::BorderEffect`] was
    /// by `Pass 98.0`.** `/S /D` (dashed) has left that list: a dashed
    /// border is now read back and re-authored, so reporting it here would
    /// be a FALSE disclosure — and rule 4 cuts both ways. The superseded
    /// wording was *"pdfcer authors `/S /S` (solid) only"*, which was true
    /// when it was written.
    BorderStyle,
    /// `/BS` `/D` — an explicit dash array that could **not** be carried.
    ///
    /// **ALSO NARROWED BY `Pass 258.0`.** It used to fire for every dash,
    /// on the reasoning that the array was *"carried by the dictionary, not
    /// by the regenerated appearance"* — which described the DEFECT rather
    /// than a property of the format, and the defect was that a dashed mark
    /// silently solidified on its first restyle. It now fires only where
    /// the pattern is genuinely gone: an array §8.4.3.6 does not admit
    /// (negative, or every element zero), or a caller that cleared it.
    DashPattern,
    /// `/RD` — rectangle differences (§12.5.6.8): an inner rectangle
    /// inset from `/Rect`. pdfcer derives its geometry from `/Rect` (or
    /// from the explicit geometry keys) directly.
    RectDifferences,
    /// `/LE` named a line ending outside ISO 32000-2 Table 179 (every
    /// style in the table is drawn). It regenerates as no ending.
    LineEnding,
    /// The original `/AP` `/N` was **replaced**, and its bytes were not
    /// what pdfcer would have drawn from the annotation's own declared
    /// properties — so whatever it drew beyond the shape (a shadow, a
    /// gradient, a raster, text) is not in the new one.
    ///
    /// ## This is MEASURED, not assumed, and the measurement is the point
    ///
    /// The first cut of this verb raised the flag on **every**
    /// regeneration, on the reasoning that pdfcer cannot tell a faithful
    /// stroke from an elaborate one without interpreting the stream.
    /// Driving the CLI showed what that costs: recolouring a square pdfcer
    /// had authored *seconds earlier* printed a warning about shadows and
    /// gradients. A disclosure that fires on the overwhelmingly common
    /// path is one an operator learns to skip, which spends the credibility
    /// the genuinely-lossy case needs.
    ///
    /// So it is now decided by **rebuilding the appearance from the
    /// annotation's UNMODIFIED properties and comparing bytes**. Identical
    /// bytes mean pdfcer (or something byte-equivalent) drew it, and
    /// regenerating is provably lossless. Anything else — different
    /// content, a compressed stream, a stream pdfcer cannot slice — is
    /// foreign and is reported. The comparison costs one extra
    /// [`annot_author::build_appearance`] call over a small stream, which
    /// is what makes the precise answer affordable.
    ///
    /// It still errs toward reporting: a foreign appearance that merely
    /// *looks* like pdfcer's still trips this if a single byte differs.
    /// Over-reporting on an edge is the safe direction; the fix was to
    /// stop over-reporting on the CENTRE.
    ForeignAppearance,
}

/// How [`EditSession::set_markup_style`] wrote the new appearance stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum AppearanceWrite {
    /// The existing `/AP` `/N` stream object was rewritten **in place**,
    /// keeping its object number. The minimal-diff best case: no object
    /// is created, `/Size` does not move, and the annotation's `/AP`
    /// entry does not change.
    InPlace(ObjId),
    /// The annotation had no `/AP` at all, so one was created and wired
    /// up. The annotation now paints where before R43 meant it did not.
    Created(ObjId),
    /// The existing `/AP` `/N` stream was **shared with another
    /// annotation** (§12.5.2 permits subsidiary objects to be shared),
    /// so it was copied rather than rewritten: the other annotation keeps
    /// the appearance it had, and this one points at a new stream.
    CopiedOnWrite {
        /// The shared stream that was left alone.
        from: ObjId,
        /// The new stream this annotation now points at.
        to: ObjId,
    },
}

/// What [`EditSession::set_markup_style`] did to one annotation.
#[derive(Debug, Clone, PartialEq)]
pub struct MarkupStyleChange {
    /// The annotation's object id — **unchanged**, which is the whole
    /// point of the verb. Its `/NM`, its position in `/Annots` (and so
    /// its z-order), its `/M`, and any `/IRT` reply thread hanging off it
    /// all survive, which a delete-and-re-add workaround would silently
    /// break.
    pub annot_id: ObjId,
    /// The `/Rect` before, §7.9.5-normalized.
    pub rect_before: Option<page_tree::Rect>,
    /// The `/Rect` after. Differs from `rect_before` when the stroke
    /// width changed on a subtype whose rectangle is derived from its
    /// geometry — see [`MarkupStyle::width`].
    pub rect_after: page_tree::Rect,
    /// How the appearance stream was written.
    pub appearance: AppearanceWrite,
    /// Properties the regenerated appearance does not reproduce, in the
    /// order they were detected. Empty is the common case.
    pub dropped: Vec<DroppedProperty>,
}

/// What a markup reshape **would** do — the pure half of
/// [`AnnotationReshape`], returned by
/// [`EditSession::reshape_annotation_preview`] without writing anything
/// (`Pass 255.0`).
///
/// Every refusal the real verb can make, the preview makes first, through
/// the same code — so a shell can grey a handle, and the CLI can
/// `--dry-run`, and both are answering the question the real invocation
/// would answer. What it cannot know is how the appearance stream will be
/// *written* (in place, copied, created), because that depends on
/// allocating an object number, which a `&self` query does not do; that
/// is why [`AnnotationReshape`] carries the extra fields rather than this
/// struct carrying `Option`s.
#[derive(Debug, Clone, PartialEq)]
pub struct ReshapeForecast {
    /// The annotation — unchanged in identity, as with every in-place
    /// markup verb.
    pub annot_id: ObjId,
    /// Its `/Subtype`, lossily decoded (`Polygon`, `PolyLine`, `Line`).
    pub subtype: String,
    /// Which operation this is.
    pub edit: VertexEditKind,
    /// Vertex count before. A `/Line` reports 2.
    pub vertices_before: usize,
    /// Vertex count after: `before` for a move, `+1`/`-1` otherwise.
    pub vertices_after: usize,
    /// The `/Rect` before, §7.9.5-normalised, as the file had it.
    pub rect_before: Option<page_tree::Rect>,
    /// The `/Rect` after — recomputed from the new geometry **by the same
    /// bake that authored it**. For a revision cloud this is the full
    /// bulged outline, not the vertex hull: a cloudy `/Polygon` has no
    /// `/RD` in either ISO edition, so the outline is the only rectangle
    /// there is to record.
    pub rect_after: page_tree::Rect,
    /// `true` when the annotation carries a `/Measure` dictionary
    /// (§12.9) whose stated measurement pdfcer did **not** recompute.
    ///
    /// # Disclosed rather than done, and why
    ///
    /// A `/Line` or `/PolyLine` authored as a measurement by another tool
    /// carries its value as `/Contents` text and, usually, as a caption
    /// baked into `/AP`. Moving an endpoint changes the true distance;
    /// Acrobat recomputes the number and — a sourced user complaint —
    /// silently clobbers any manual override in doing so. pdfcer's markup
    /// bake draws no caption and reads no `/Measure`, so it neither
    /// recomputes nor clobbers: the geometry moves, `/Measure` and
    /// `/Contents` survive verbatim, and **this flag says the text may now
    /// be stale**. A ce dimension (rule 15) is not affected — it is
    /// refused here and re-measured by its own verbs.
    pub measure_not_recomputed: bool,
}

/// What [`EditSession::reshape_annotation`] did to one annotation
/// (`Pass 255.0`). The [`ReshapeForecast`] fields plus how the write
/// went.
#[derive(Debug, Clone, PartialEq)]
pub struct AnnotationReshape {
    /// The annotation's object id — unchanged.
    pub annot_id: ObjId,
    /// Its `/Subtype`.
    pub subtype: String,
    /// Which operation this was.
    pub edit: VertexEditKind,
    /// Vertex count before.
    pub vertices_before: usize,
    /// Vertex count after.
    pub vertices_after: usize,
    /// The `/Rect` before.
    pub rect_before: Option<page_tree::Rect>,
    /// The `/Rect` after, from the re-bake. See
    /// [`ReshapeForecast::rect_after`] for the cloud note.
    pub rect_after: page_tree::Rect,
    /// How the appearance stream was written — the same three cases as a
    /// restyle.
    pub appearance: AppearanceWrite,
    /// Properties the regenerated appearance does not reproduce, as
    /// [`EditSession::set_markup_style`] reports them. A foreign
    /// appearance is always named here, because pdfcer cannot show that
    /// re-baking it was lossless.
    pub dropped: Vec<DroppedProperty>,
    /// See [`ReshapeForecast::measure_not_recomputed`].
    pub measure_not_recomputed: bool,
    /// Whether `/M` was rewritten. `true` only when the caller supplied a
    /// date: pdfcer reads no clock (determinism — the same edit on the
    /// same file produces the same bytes), so the three convenience
    /// wrappers leave `/M` exactly as it was and say so here.
    pub mod_date_written: bool,
}

/// What an [`InkEdit`] would do to one `/Ink` annotation — the answer
/// [`EditSession::reshape_ink_preview`] returns, and the measured half of
/// [`InkReshape`] (`Pass 278.0`).
///
/// # This is the rule-4 disclosure for a gesture that changes artwork
///
/// An ink reshape re-bakes the appearance from the new `/InkList`, and on a
/// stroke pdfcer did not draw that **replaces another producer's artwork with
/// pdfcer's rendering of it**. The geometry the operator dragged has changed,
/// so carrying the old appearance is not an option — it would paint the stroke
/// where it no longer is. What is not optional is *saying so*, which is
/// [`Self::appearance_was_pdfces`], answered by the **preview** so a front end
/// can say it before the drag rather than after.
///
/// **pdfcer draws an `/InkList` as a polyline, not as a smoothed curve.**
/// §12.5.6.13 says the points "shall be connected by straight lines or curves
/// in an implementation-dependent way", so both readings conform, and pdfcer
/// takes the straight-line one — which means a point drag moves exactly the
/// two segments either side of it, and a front end that previews with a
/// polyline is exactly right rather than approximately right. On a stroke
/// whose original appearance was smoothed by another producer, re-baking
/// visibly straightens it, and `appearance_was_pdfces` is `false` exactly
/// there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InkForecast {
    /// The annotation's object id — unchanged by every one of these edits.
    pub annot_id: ObjId,
    /// Which operation this is.
    pub edit: InkEditKind,
    /// Which stroke of the `/InkList` it touches.
    pub stroke: usize,
    /// How many strokes the `/InkList` holds before.
    pub strokes_before: usize,
    /// How many it holds after. Differs only for
    /// [`InkEditKind::StrokeRemoved`].
    pub strokes_after: usize,
    /// How many points the touched stroke holds before.
    pub stroke_points_before: usize,
    /// How many it holds after — `0` for [`InkEditKind::StrokeRemoved`],
    /// because the stroke is gone rather than empty.
    pub stroke_points_after: usize,
    /// Total points across every stroke, before.
    pub points_before: usize,
    /// Total points across every stroke, after.
    pub points_after: usize,
    /// The `/Rect` before.
    pub rect_before: Option<page_tree::Rect>,
    /// The `/Rect` after, recomputed from the new geometry plus half the
    /// stroke width. An ink `/Rect` is **derived, never preserved**: a stroke
    /// dragged outside the old box would otherwise be clipped by §12.5.5's
    /// placement, and a shell that re-uses the old rectangle to decide what to
    /// repaint would leave a trail.
    pub rect_after: page_tree::Rect,
    /// Whether the appearance on disk is one **pdfcer** would have drawn from
    /// the unmodified geometry.
    ///
    /// `false` means the artwork is another producer's and the edit will
    /// replace it with pdfcer's polyline rendering. Reported separately from
    /// [`InkReshape::dropped`] because it is the fact an operator would want
    /// in one sentence, and because a front end may want to say it once, up
    /// front, on a document it did not author.
    pub appearance_was_pdfces: bool,
}

/// What [`EditSession::reshape_ink`] did (`Pass 278.0`).
///
/// Everything the preview could already answer is in [`Self::forecast`]; the
/// three fields beside it are the ones only a write can know.
#[derive(Debug, Clone, PartialEq)]
pub struct InkReshape {
    /// The counts, the rectangles and the appearance provenance — identical to
    /// what [`EditSession::reshape_ink_preview`] returned for the same edit,
    /// which is what makes a preview trustworthy rather than merely
    /// available.
    pub forecast: InkForecast,
    /// How the appearance stream was written — the same three cases as a
    /// restyle.
    pub appearance: AppearanceWrite,
    /// Properties the regenerated appearance does not reproduce, as
    /// [`EditSession::set_markup_style`] reports them.
    pub dropped: Vec<DroppedProperty>,
    /// Whether `/M` was rewritten. `true` only when the caller supplied a
    /// date: pdfcer reads no clock, so the six convenience wrappers leave
    /// `/M` exactly as it was and say so here.
    pub mod_date_written: bool,
}

/// What [`EditSession::add_text_annotation_reporting`] authored, and what it
/// DECIDED (`Pass 291.0`).
///
/// Every field but [`Self::annot_id`] is a disclosure: something the
/// appearance generator worked out that the caller did not state. A shell
/// that shows none of them is not wrong about the annotation — it is silent
/// about the parts of it nobody asked for, which is what project rule 4 is
/// about.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextAnnotOutcome {
    /// The new annotation object (the note itself, never its `/Popup`).
    pub annot_id: ObjId,
    /// The `/Rect` actually written — which is **not** always the rectangle
    /// the caller passed: [`pdfcer_forms::annot_author::StampFit::GrowToText`]
    /// widens it to hold the label.
    pub rect: page_tree::Rect,
    /// What the stamp fit policy did to the label, for a `/Stamp`; `None`
    /// for every other subtype.
    ///
    /// Read [`StampLabelFit::is_inference`] rather
    /// than the presence of the option: a `Some(AsRequested { .. })` means
    /// the label fitted at the size that was asked for, and disclosing THAT
    /// would be reporting the operator's own instruction back at them.
    pub stamp_label_fit: Option<StampLabelFit>,
    /// `Some(size)` when variable-text auto-size (VT1) chose the size — a
    /// `/FreeText` whose `/DA` asked for `0 Tf`.
    ///
    /// ⚠ Always `None` for a `/Stamp`, and that is not a bug to fix here: a
    /// stamp's fitted size is written as an explicit size, so the auto-size
    /// machinery never engages. `stamp_label_fit` is the stamp's answer.
    pub applied_autosize: Option<f64>,
    /// How many characters had no `WinAnsi` code and were substituted with
    /// `?` — the named Base-14-Latin limit, disclosed rather than silently
    /// mangling the label.
    pub unencodable_chars: usize,
}

/// Which properties travel with the geometry when an annotation is **resized**
/// (`Pass 151.0`) — pdfcer's equivalent of a drawing program's selector-bar companion
/// toggles.
///
/// # Why these are options rather than answers
///
/// Operator ruling, 2026-08-28, after a consuming project answered pdfcer's own
/// design question with *"stroke width does not scale"* and backed it with
/// three sound arguments:
///
/// > *"default should be what it said, but there should be an option that they
/// > do scale with resize. A drawing program has options for this and I want the same."*
///
/// The general form, worth keeping: **convergence among reference
/// implementations argues for a DEFAULT, not against an OPTION.** A drawing program puts
/// four of these on the selector tool's control bar; Illustrator ships *Scale
/// Strokes & Effects* **off** — which means Illustrator *has* the toggle. The
/// existence of the control is the industry answer; its default is a separate
/// question.
///
/// # The discriminator behind the two defaults, which look inconsistent
///
/// **Is the property a LENGTH IN THE SPACE BEING TRANSFORMED?**
///
/// - `/RD` is an inset — a length — so it scales **by default**.
/// - A border width is a **convention**: on a CAD drawing a line weight is a
///   drafting standard that means something to whoever reads the print. It does
///   **not** scale by default.
///
/// The same test explains why [`EditSession::move_annotation`] scales neither:
/// a translation changes no length at all.
/// # Why this carries builders as well as public fields
///
/// `#[non_exhaustive]` means a consumer **cannot** write
/// `ResizeOptions { scale_stroke_width: true, ..Default::default() }` — the
/// struct-expression form is refused outside the defining crate, `..` and all.
/// Without [`Self::with_scale_stroke_width`] and its siblings the flags would
/// be readable, documented, tested from inside this crate, and **unreachable
/// by the shells they exist for**.
///
/// That was not spotted by review. It was spotted by an out-of-crate
/// integration test failing to compile, because `#[non_exhaustive]` is inert
/// within the crate that defines it — every in-crate use compiles happily
/// while the consumer is locked out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ResizeOptions {
    /// Scale `/BS` `/W` (and `/Border`'s width element) by the same factor as
    /// the geometry. **Default `false`.**
    ///
    /// a drawing program's *Scale stroke width*; Illustrator's *Scale Strokes &
    /// Effects*. Both ship it off, and so does this.
    pub scale_stroke_width: bool,
    /// Leave `/RD` (rect differences) **unscaled**. Default `false`, i.e. `/RD`
    /// **does** scale.
    ///
    /// Spelled as an opt-OUT rather than an opt-in so that
    /// [`Self::default()`] is the correct behaviour for both fields — an inset
    /// is a length in the space being scaled, so leaving it fixed while the
    /// `/Rect` doubles changes the annotation's proportions.
    pub keep_rect_differences: bool,
    /// Proceed when the appearance cannot be rebuilt, accepting that the
    /// artwork will be **distorted** by §12.5.5's placement matrix. Default
    /// `false` — such a resize is **refused by name** instead.
    ///
    /// # The trap this exists for, and why pdfcer refuses where a drawing program does not
    ///
    /// An annotation's artwork is placed through §12.5.5's matrix **A**, which
    /// a resize makes a scale. That is a matrix applied *after* stroking, so
    /// the drawn stroke scales with it **whatever `/BS` `/W` says** — and under
    /// a non-uniform scale it becomes anisotropic, which no scalar stroke width
    /// can express. PDF has one `w`, not one per axis.
    ///
    /// This is not a pdfcer limitation. A drawing program hit the identical thing in SVG
    /// (Launchpad #1335376, closed **Invalid** — declared correct spec
    /// behaviour), and its actual response is to **silently produce a distorted
    /// stroke** (ux#339).
    ///
    /// pdfcer's answer is to **rebuild the appearance** from the scaled geometry
    /// wherever it drew that appearance itself, which makes both stroke-width
    /// states exactly satisfiable. Where it did not — a foreign `/AP` —
    /// rebuilding would replace somebody else's artwork with pdfcer's rendering
    /// of it, so it is not attempted.
    ///
    /// # What this flag is NOT needed for
    ///
    /// A **uniform** scale with [`Self::scale_stroke_width`] **on** is
    /// satisfied exactly by carrying the foreign appearance — the matrix
    /// scales the drawn stroke by exactly the requested factor. That case
    /// proceeds without this flag, because refusing it would refuse a resize
    /// that comes out right. The flag is for the two cases that genuinely
    /// cannot be satisfied: a uniform scale with stroke scaling **off**, and
    /// any **non-uniform** scale.
    ///
    /// Whichever branch ran is reported in
    /// [`AnnotationResize::appearance`].
    pub allow_appearance_distortion: bool,
}

impl ResizeOptions {
    /// The defaults: nothing that is not a length in the transformed space
    /// travels with the geometry, and an appearance pdfcer did not draw is not
    /// distorted without being asked.
    ///
    /// Identical to [`Self::default()`]; provided because a consumer reaching
    /// for `ResizeOptions::new().with_scale_stroke_width(true)` should not
    /// have to know which of the two spellings this crate happens to prefer.
    ///
    /// ```
    /// use pdfcer_core::edit::ResizeOptions;
    /// assert_eq!(ResizeOptions::new(), ResizeOptions::default());
    /// ```
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Scale `/BS` `/W` by the same factor as the geometry (default `false`).
    ///
    /// a drawing program's *Scale stroke width*; Illustrator's *Scale Strokes &
    /// Effects*. Both ship it off, and so does this.
    ///
    /// ```
    /// use pdfcer_core::edit::ResizeOptions;
    /// let opts = ResizeOptions::new().with_scale_stroke_width(true);
    /// assert!(opts.scale_stroke_width);
    /// assert!(!opts.keep_rect_differences, "the other flags are untouched");
    /// ```
    #[must_use]
    pub fn with_scale_stroke_width(mut self, yes: bool) -> Self {
        self.scale_stroke_width = yes;
        self
    }

    /// Leave `/RD` unscaled (default `false`, i.e. `/RD` **does** scale).
    ///
    /// ```
    /// use pdfcer_core::edit::ResizeOptions;
    /// assert!(ResizeOptions::new().with_keep_rect_differences(true).keep_rect_differences);
    /// ```
    #[must_use]
    pub fn with_keep_rect_differences(mut self, yes: bool) -> Self {
        self.keep_rect_differences = yes;
        self
    }

    /// Proceed when carrying a foreign appearance would contradict the other
    /// options, accepting the distortion (default `false` — refused by name).
    ///
    /// ```
    /// use pdfcer_core::edit::ResizeOptions;
    /// let opts = ResizeOptions::new().with_allow_appearance_distortion(true);
    /// assert!(opts.allow_appearance_distortion);
    /// ```
    #[must_use]
    pub fn with_allow_appearance_distortion(mut self, yes: bool) -> Self {
        self.allow_appearance_distortion = yes;
        self
    }
}

/// What happened to an annotation's appearance during a resize
/// (`Pass 151.0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ResizedAppearance {
    /// The annotation had no `/AP`, so there was nothing to rebuild or
    /// distort. It paints from its geometry keys in any reader that
    /// regenerates, and paints nothing in one that does not (`R43`).
    None,
    /// pdfcer **re-authored** the appearance at the new size from the scaled
    /// geometry. The stroke is drawn at whatever width the options selected,
    /// exactly — no anisotropy, no residual.
    Rebuilt,
    /// The existing appearance was **carried** under a **uniform** scale, and
    /// §12.5.5's placement matrix will scale it — artwork and drawn stroke
    /// alike, by the same factor.
    ///
    /// # This is not always a compromise
    ///
    /// Reached two ways, and they are not equally good:
    ///
    /// * With [`ResizeOptions::scale_stroke_width`] **on**, this outcome is
    ///   **exact**. The matrix scales the stroke by precisely the factor the
    ///   caller asked to scale it by, so carrying the appearance produces the
    ///   requested result and no option had to be waived. `resize_annotation`
    ///   takes this branch on its own — it does **not** require
    ///   [`ResizeOptions::allow_appearance_distortion`].
    /// * With it **off**, the stroke scales against the caller's wish, so the
    ///   branch is only reached by setting
    ///   [`ResizeOptions::allow_appearance_distortion`].
    ///
    /// A shell distinguishes the two by looking at the options it passed;
    /// [`AnnotationResize::stroke_width`] is `Some` in the first case and
    /// `None` in the second.
    CarriedUniform,
    /// The existing appearance was carried under a **non-uniform** scale, so
    /// its stroke is now anisotropic and no scalar `/BS` `/W` describes it.
    ///
    /// A distinct variant rather than a boolean beside `CarriedUniform`
    /// because a shell should be able to say *"the border is now oval"*
    /// without recomputing which case it was in.
    CarriedDistorted,
}

/// What a [`resize_annotation`](EditSession::resize_annotation) call did
/// (`Pass 151.0`).
#[derive(Debug, Clone, PartialEq)]
pub struct AnnotationResize {
    /// `/Subtype`, for the operator's message.
    pub subtype: String,
    /// The `/Rect` before.
    pub from: page_tree::Rect,
    /// The `/Rect` after.
    pub to: page_tree::Rect,
    /// Which geometry keys were found and scaled, in the order tried.
    pub geometry_keys_scaled: Vec<String>,
    /// What happened to the appearance.
    pub appearance: ResizedAppearance,
    /// `Some((before, after))` when `/BS` `/W` was scaled, `None` when it was
    /// left alone — including when the annotation carries no border width.
    ///
    /// A shell should say *"border width left at 1.0 pt"* on `None`: an
    /// operator who scaled a square 3× and expected a heavier border needs
    /// telling it stayed.
    pub stroke_width: Option<(f64, f64)>,
    /// Whether `/RD` was present, and whether it was scaled.
    pub rect_differences_scaled: Option<bool>,
}

/// A review status a state annotation can carry (§12.5.6.3, Table 171;
/// ISO 32000-2 Table 174 — renumbered, word-identical).
///
/// # One enum for two vocabularies, so the pairing cannot be got wrong
///
/// The standard defines **two state models with disjoint value sets**, and
/// Table 171 makes `/StateModel` *"Required if `State` is present"*. Keeping
/// the model as a second argument would let a caller write `Accepted` under
/// the `Marked` model — the one combination that is non-conforming — and
/// nothing would catch it. Here each variant knows its own model
/// ([`Self::model`]), so the pair is correct by construction and the
/// authoring verb has no way to emit a mismatch.
///
/// # British spelling, verbatim
///
/// `Cancelled`, not `Canceled`. The standard's spelling is the wire format.
///
/// # `None` is a VALUE, not an absence
///
/// `Review`'s `None` means *"this user has explicitly set no status"* and is
/// written into the file as the text string `None`. It is the model's
/// default, but writing it is a different act from omitting `/State`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ReviewState {
    /// `Review` model — the comment was accepted.
    Accepted,
    /// `Review` model — the comment was rejected.
    Rejected,
    /// `Review` model — the comment was cancelled. **British spelling**, as
    /// the standard writes it.
    Cancelled,
    /// `Review` model — the comment was completed.
    Completed,
    /// `Review` model — no status. The model's default, and a writable
    /// value in its own right.
    None,
    /// `Marked` model — the comment is marked.
    Marked,
    /// `Marked` model — the comment is not marked. The model's default.
    Unmarked,
}

impl ReviewState {
    /// The `/StateModel` this state belongs to, as the text string the file
    /// carries.
    ///
    /// Derived rather than supplied — see the type's own note for why.
    #[must_use]
    pub const fn model(self) -> &'static str {
        match self {
            Self::Marked | Self::Unmarked => "Marked",
            _ => "Review",
        }
    }

    /// The `/State` value, as the text string the file carries.
    ///
    /// # Examples
    ///
    /// ```
    /// use pdfcer_core::edit::ReviewState;
    ///
    /// assert_eq!(ReviewState::Cancelled.as_str(), "Cancelled");
    /// assert_eq!(ReviewState::Cancelled.model(), "Review");
    /// assert_eq!(ReviewState::Marked.model(), "Marked");
    /// ```
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Accepted => "Accepted",
            Self::Rejected => "Rejected",
            Self::Cancelled => "Cancelled",
            Self::Completed => "Completed",
            Self::None => "None",
            Self::Marked => "Marked",
            Self::Unmarked => "Unmarked",
        }
    }
}

/// What [`EditSession::add_review_state`] authored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewStateAdded {
    /// The state annotation created.
    pub state_id: ObjId,
    /// The annotation whose status this describes — the ROOT of the chain,
    /// which is what a caller asked about.
    pub target_id: ObjId,
    /// What this state annotation's `/IRT` actually points at.
    ///
    /// # Not always `target_id`, and that is the standard's doing
    ///
    /// §12.5.6.3, a `shall`: *"Additional state changes shall be made by
    /// adding text annotations **in reply to the previous reply** for a
    /// given user."* So the SECOND status this author sets chains onto their
    /// own previous one rather than onto the target, and the chain per user
    /// is what carries their history.
    ///
    /// This field is how a caller can see that happened. The failure it
    /// guards against is invisible on screen: a star of state annotations
    /// all pointing at the target renders identically to a correct chain.
    pub attached_to: ObjId,
    /// How deep the chain for this author now is — `1` for their first
    /// status on this target.
    pub chain_depth: usize,
    /// The state written.
    pub state: ReviewState,
}

/// What [`EditSession::add_replace_text`] authored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReplaceTextAdded {
    /// The `/Caret` — the group's primary, carrying the replacement text.
    pub caret_id: ObjId,
    /// The `/StrikeOut` over the replaced text, grouped under the caret.
    pub strike_out_id: ObjId,
}

/// What [`EditSession::add_reply`] authored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplyAdded {
    /// The reply annotation.
    pub reply_id: ObjId,
    /// The annotation it replies to — its `/IRT`.
    pub parent_id: ObjId,
    /// The page it was placed on, 0-based.
    pub page_index: usize,
    /// Whether the PARENT already had a `/Popup` before this call.
    ///
    /// # Asked for by name, and the reason is worth keeping
    ///
    /// §12.5.6.14 makes a pop-up structural, and `pdfcer-gui` now **draws**
    /// them. Their words: *"a reply that quietly acquired a second window at
    /// a second location is something we would rather be told about than
    /// discover on a screenshot."* This pair of booleans is that telling.
    pub parent_had_popup: bool,
    /// Whether the REPLY was given a `/Popup` of its own.
    pub reply_has_popup: bool,
}

/// What [`EditSession::set_text_annot_style`] did.
// `Eq` is gone as of `Pass 292.0`: this struct now carries a `Rect` and a
// `StampLabelFit`, both of which hold `f64`. `PartialEq` is the honest bound
// for a type with floating-point fields, and nothing compared these for total
// equality.
#[derive(Debug, Clone, PartialEq)]
pub struct TextAnnotStyleChange {
    /// The annotation restyled.
    pub annot_id: ObjId,
    /// Its `/Subtype`.
    pub subtype: String,
    /// Whether `/Name` was rewritten.
    pub icon_written: bool,
    /// Whether `/C` was rewritten.
    pub color_written: bool,
    /// Whether a new label size was written (`Pass 292.0`) — `/DA` on a
    /// `/Stamp`, the `Tf` operand on a `/FreeText`.
    pub font_size_written: bool,
    /// The `/Rect` **after** the re-bake.
    ///
    /// Not always the rectangle the annotation had. A stamp whose label was
    /// enlarged past its box widens under
    /// [`pdfcer_forms::annot_author::StampFit::GrowToText`] (the default), so a
    /// caller that keeps its own copy of the geometry must take this one.
    /// Read it with [`Self::stamp_label_fit`], which says WHY it moved.
    pub rect_after: page_tree::Rect,
    /// What the fit policy did to a stamp's label during this re-bake;
    /// `None` for every other subtype (`Pass 292.0`).
    ///
    /// Gate any disclosure on
    /// [`StampLabelFit::is_inference`] — a label that
    /// fitted at the size the caller asked for decided nothing, and saying so
    /// would report the operator's own instruction back at them.
    pub stamp_label_fit: Option<StampLabelFit>,
    /// How the regenerated appearance was written — the same three-way
    /// answer [`AppearanceWrite`] gives every other regenerating verb, so a
    /// shell can tell an in-place rewrite from a copy-on-write that left
    /// another annotation's stream alone.
    pub appearance: AppearanceWrite,
    /// The `/FreeText`'s previous appearance was **not one pdfcer would
    /// have drawn**, and re-baking replaced it.
    ///
    /// # Measured, and it is the same measurement as `multiline`
    ///
    /// A `/FreeText`'s layout is not in the file (§12.5.6.6 has no
    /// multiline key), so it is recovered by baking the annotation's own
    /// text both ways and comparing against the bytes on disk. When
    /// **neither** matches, the appearance came from somewhere else — a
    /// designer's stream with a shadow, a gradient, an image — and this
    /// verb has just overwritten it with pdfcer's plainer rendering.
    ///
    /// One measurement, two facts: which layout drew it, and whether
    /// pdfcer drew it at all. Both `set_markup_note` and this verb decline
    /// such a box: this one refuses with
    /// [`EditError::FreeTextAppearanceForeign`] unless the caller set
    /// [`TextAnnotStyle::redraw_as_plain`], and then this is `true`.
    ///
    /// **Also `true` for a `/Stamp` whose appearance pdfcer could not
    /// read back (`Pass 292.0`).** The measurement is different but the fact
    /// is the same one: a stamp whose label cannot be recovered from its own
    /// appearance is a stamp pdfcer did not draw — Acrobat's custom stamps
    /// are artwork, not a laid-out label — and this verb has just replaced
    /// that artwork with pdfcer's plainer rendering.
    ///
    /// A stamp is not refused: the operator asked for a colour or a size,
    /// and R43 makes the change invisible unless `/AP` moves, and a stamp
    /// has no wrapping or rich text to lose. So it proceeds and says so, and
    /// a shell that offers an undo is offering the right thing.
    ///
    /// `false` for a `/Text` sticky note, whose appearance is icon-driven.
    pub appearance_was_foreign: bool,
    /// The rich-text keys (`RC`, `DS`) removed from a `/FreeText` redrawn
    /// under [`TextAnnotStyle::redraw_as_plain`]; empty otherwise.
    pub rich_text_dropped: Vec<String>,
    /// Whether `/CA` was written or removed.
    pub opacity_written: bool,
    /// Whether a `/FreeText`'s fill, border width or dash was rewritten.
    pub frame_written: bool,
    /// Whether a `/FreeText`'s text colour or face was rewritten.
    pub text_style_written: bool,
    /// Whether a `/Stamp`'s label was replaced or reset.
    pub label_written: bool,
    /// Whether a `/FreeText` gained a `/BS` it did not have: the width or
    /// dash changed and the source named its border in neither `/BS` nor
    /// `/Border` (ISO 32000-1 §12.5.4).
    pub border_style_added: bool,
    /// Keys a `/FreeText` keeps in its dictionary that pdfcer's redrawn
    /// appearance does not depict: `LE` (a callout ending other than
    /// `None`, `OpenArrow` or `ClosedArrow`, Table 179), `CL` (a callout
    /// line that is not 4 or 6 numbers) and `BE` (a cloudy border; pdfcer
    /// draws it straight). Empty when the redraw depicts every key.
    pub keys_not_drawn: Vec<String>,
}

/// What [`EditSession::place_page_artwork`] placed, and what it decided
/// (`Pass 293.0`).
///
/// Every field but the two ids is a disclosure. A stamp placement makes four
/// decisions the caller did not state — how the artwork was scaled into their
/// rectangle, what was left behind on the source page, and how much of the
/// document grew — and project rule 4 makes each of them reportable rather
/// than discoverable.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlacedArtwork {
    /// The new `/Stamp` annotation.
    pub annot_id: ObjId,
    /// The form XObject its `/AP` `/N` points at — the imported artwork.
    ///
    /// Exposed because a caller placing the same stamp repeatedly will want
    /// to know that each placement imports its own copy today. Sharing one
    /// form between placements is a legal and obvious optimisation, and it is
    /// deliberately NOT done yet: it would make deleting one stamp able to
    /// break another, which is a bigger change than this Pass.
    pub form_id: ObjId,
    /// The `/Rect` written — §7.9.5-normalised, so a caller that passed
    /// corners in the other order gets back the rectangle that was actually
    /// stored.
    pub rect: page_tree::Rect,
    /// The horizontal factor §12.5.5's appearance algorithm applies to the
    /// artwork: `rect.width / bbox.width`.
    pub scale_x: f64,
    /// The vertical factor: `rect.height / bbox.height`.
    pub scale_y: f64,
    /// The two factors differ, so the artwork is **squashed or stretched**.
    ///
    /// The disclosure that matters most here. The operator dragged a
    /// rectangle; the stamp page is whatever size its author drew. Nothing
    /// warns them that the aspect ratios disagreed, and a signature stamped
    /// 30 % wider than it was drawn is a signature that does not look like
    /// the operator's. A shell that offers a "keep the artwork's proportions"
    /// control reads this to know when it mattered.
    pub distorted: bool,
    /// How many objects the import copied into this document — the artwork's
    /// resource closure: fonts, images, colour spaces, nested forms.
    ///
    /// A stamp is usually small; a stamp page that references a 4 MB embedded
    /// font is not, and an operator stamping a 5.6 MB drawing is entitled to
    /// know which act grew the file.
    pub objects_imported: usize,
    /// How many resource names had to be renamed to avoid a collision with
    /// the target page's: **always `0`**.
    ///
    /// Reported rather than omitted because "no renaming happened" and
    /// "renaming is not reported" are different claims that an absent field
    /// cannot distinguish. It is zero by construction, not by luck: a form
    /// XObject carries its own `/Resources` (§8.10.2 Table 96), so the
    /// imported artwork's names and the page's never meet.
    pub resources_renamed: usize,
    /// Annotations on the SOURCE page that were not carried.
    ///
    /// An annotation is not page content — it lives beside it — so the
    /// artwork of a stamp page that carries comments arrives without them.
    /// Counted, because a stamp designed with an annotation as part of its
    /// look would arrive incomplete and nothing on the page would say why.
    pub source_annotations_ignored: usize,
    /// Form-field WIDGETS on the source page that were not carried.
    ///
    /// ⚠ This is the dynamic-stamp number. Adobe's `Dynamic.pdf` stamps put
    /// their date and author text in AcroForm fields recomputed by
    /// JavaScript at placement; pdfcer imports the artwork, not the machinery,
    /// so a dynamic stamp places its **design-time** text — correct as a
    /// picture, wrong as a promise. Non-zero here is the signal to say so.
    pub source_widgets_ignored: usize,
    /// The source page had a transparency `/Group` and it travelled with the
    /// artwork (§8.10.2 Table 96 allows one on a form XObject).
    ///
    /// `false` means the page had none, not that one was dropped.
    pub transparency_group_carried: bool,
}
