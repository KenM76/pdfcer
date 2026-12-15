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
