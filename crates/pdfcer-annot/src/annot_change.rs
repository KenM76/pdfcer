//! What the annotation flag, layer, order, move and rotate verbs report:
//! the outcome types of `pdfcer_core::edit::AnnotationsMut`, re-exported from
//! `pdfcer_core::edit` under their existing paths.

use pdfcer_model::object::{Name, ObjId, Object};
use pdfcer_model::page_tree;

use crate::annot::AnnotFlags;

/// What a `AnnotationsMut::rotate_annotation` call did
/// (`Pass 155.0`).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct AnnotationRotate {
    /// `/Subtype`, for the operator's message.
    pub subtype: String,
    /// The rotation applied, in degrees anticlockwise — echoed back because
    /// the caller may have supplied any real number and this is what was used.
    pub degrees: f64,
    /// The `/Rect` before.
    pub from: page_tree::Rect,
    /// The `/Rect` after. **Usually LARGER**, and that is not a defect: a
    /// rotated shape's upright bounding box grows, and §12.5.2 requires
    /// `/Rect` to be upright. The artwork does not grow.
    ///
    /// **THAT LAST SENTENCE WAS FALSE FROM THE SECOND ROTATION ONWARDS
    /// UNTIL `Pass 155.1` (2026-09-07), AND IT IS PRESERVED HERE RATHER
    /// THAN QUIETLY REPLACED** (R216). It read *"The artwork does not
    /// grow; only the rectangle that bounds it does"* and it was correct
    /// for exactly one rotation of an unrotated annotation. `pdfcer-gui`
    /// refuted it with rendered pixels — four 15° turns drew a `/Square`
    /// **1.93× wider and 1.42× taller** than one 60° turn — after the
    /// operator reported it himself: *"the rotate bug in the review
    /// objects where the object gets larger with each enactment of the
    /// tool."*
    ///
    /// The cause was that this rectangle was derived from the **previous
    /// rectangle**, so each turn bounded an already-grown box while the
    /// appearance's `/Matrix` only accumulated the angle; §12.5.5 step (c)
    /// then scaled the artwork **up** to fill the surplus. It is now
    /// derived from the artwork — see [`Self::rect_derived_from`], which
    /// names which of three rules was used, and
    /// [`RectDerivation::PreviousRect`], which is the one case where the
    /// old behaviour survives because nothing better exists.
    pub to: page_tree::Rect,
    /// Which geometry keys were rotated, in the order tried.
    pub geometry_keys_rotated: Vec<String>,
    /// **Which rule produced [`Self::to`]** (`Pass 155.1`).
    ///
    /// This is a rule-4 disclosure, not diagnostics: pdfcer chose between
    /// three derivations on evidence the caller cannot see, and only one of
    /// the three composes. A shell that offers a rotate grip needs to know
    /// which it got — see [`RectDerivation::PreviousRect`].
    pub rect_derived_from: RectDerivation,
    /// `true` if the appearance stream's `/Matrix` was updated — which is how
    /// a rotation is expressed, per §12.5.5.
    pub appearance_matrix_updated: bool,
    /// `true` if `/RD` is present and was **left alone**.
    ///
    /// Rect differences are four insets measured along the `/Rect`'s own axes
    /// (Table 175: left, top, right, bottom). Under a rotation that is not a
    /// multiple of 90° there is no axis-aligned inset that expresses the
    /// rotated result, so pdfcer does not invent one.
    pub rect_differences_untouched: bool,
}

/// Which rule `AnnotationsMut::rotate_annotation` used to derive the new
/// `/Rect` (`Pass 155.1`).
///
/// # Why the caller is told, rather than this being an internal detail
///
/// §12.5.2 forces `/Rect` upright, so a rotation cannot be expressed by
/// moving the rectangle — it goes into the appearance's `/Matrix` (§12.5.5)
/// and the rectangle must be re-derived to match. **What it can be derived
/// FROM depends on what the annotation carries**, and the three sources are
/// not equally good: two compose exactly under repeated rotation and one
/// cannot. A shell offering a rotate grip is entitled to know which it got,
/// because the third one degrades the object every time it is used.
///
/// This is the disclosure half of the defect `Pass 155.1` fixed: the old
/// code used the third rule unconditionally and said nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum RectDerivation {
    /// **From the appearance stream's `/BBox` through the composed
    /// `/Matrix`** — §12.5.5 step (a). The best case and the common one:
    /// the rectangle is exactly the box the ink now occupies, so step (c)'s
    /// fit matrix stays a pure translation and the artwork is drawn at its
    /// true size.
    ///
    /// Any anisotropic scale the *previous* placement was applying (a
    /// producer whose `/Rect` deliberately stretches its own appearance) is
    /// measured and re-applied, so this rule does not quietly un-stretch a
    /// foreign annotation. That factor is invariant under the rule, which
    /// is what makes N turns of θ/N agree with one turn of θ.
    Artwork,
    /// **From the rotated geometry keys** (`/L`, `/Vertices`, `/QuadPoints`,
    /// `/CL`, `/InkList`), plus the border allowance the old rectangle
    /// carried beyond the old geometry.
    ///
    /// Used when there is no usable appearance stream. The geometry is
    /// rotated exactly, so its bound is a function of the total angle alone
    /// and this composes too. The allowance is re-applied as a **single
    /// scalar** — the largest of the four old insets — because four
    /// per-side insets do not survive a rotation that is not a quarter
    /// turn, the same reason `/RD` is left alone
    /// ([`AnnotationRotate::rect_differences_untouched`]).
    Geometry,
    /// **From the previous `/Rect`** — the upright bound of its four rotated
    /// corners.
    ///
    /// **This one does NOT compose, and it is reported so a caller can
    /// stop.** It is used only when the annotation has neither a usable
    /// appearance stream nor any rotated geometry — a `/Square` or
    /// `/Circle` with no `/AP`, whose artwork *is* the rectangle. There is
    /// nowhere in such an annotation to record an orientation, so no rule
    /// can do better; the rectangle genuinely grows on every turn, and so
    /// does whatever a reader regenerates inside it.
    ///
    /// A shell that wants a composable rotate grip on such an annotation
    /// must give it an appearance first.
    PreviousRect,
}

/// What `AnnotationsMut::set_annotation_flags` changed (ISO 32000-1 §12.5.3
/// Table 165).
///
/// Carries **before and after as whole flag words** rather than a list of
/// what moved. The bits interact — `NoView` with `Print` means *prints but is
/// not on screen* — so a per-bit diff would describe the edit and not the
/// resulting state, and the resulting state is what an operator is looking
/// at. A caller wanting the diff XORs the two.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct AnnotationFlagsChange {
    /// The `/Subtype`, so a message names something findable on the page.
    pub subtype: String,
    /// The complete `/F` word before the call. An absent `/F` reads as `0`,
    /// which is Table 165's own default and not an invention.
    pub before: AnnotFlags,
    /// The complete `/F` word after it — exactly what was asked for; this
    /// verb neither masks nor validates bits it does not model, because
    /// Table 165 leaves bits 12+ reserved and a producer may legitimately
    /// carry one pdfcer has no name for.
    pub after: AnnotFlags,
}

/// What `AnnotationsMut::set_annotation_open` did.
///
/// Two booleans rather than one, because `/Open` lives on up to two objects
/// and a caller has to be able to tell which were reached — see the verb for
/// why the state is a property of the PAIR.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct AnnotationOpenChange {
    /// The annotation addressed.
    pub annot_id: ObjId,
    /// Its `/Subtype`, for a message.
    pub subtype: String,
    /// The state requested.
    pub open: bool,
    /// What the ANNOTATION's own `/Open` said before the call.
    ///
    /// `None` for "the key was absent" as well as for "it held something
    /// that was not a boolean" — the same posture
    /// [`crate::annot::Annotation::open`] takes, and for the same reason:
    /// Table 172's default is `false`, and reporting a definite prior
    /// `false` for a key the file never carried would be an invention.
    ///
    /// It does not report the `/Popup`'s prior value. Where the two
    /// disagreed, the pair was already inconsistent, and this verb's job is
    /// to end that rather than to narrate it.
    pub was: Option<bool>,
    /// Whether `/Open` was written on the annotation itself.
    ///
    /// `false` for every subtype but `/Text` and `/Popup`: Table 169 gives
    /// no other annotation the key, and adding it would be noise a later
    /// reader could mistake for meaning. A `/Square`'s window state lives on
    /// its companion — see [`Self::popup_written`].
    pub annotation_written: bool,
    /// Whether `/Open` was written on the `/Popup` companion.
    ///
    /// `false` when the annotation has none. **That is not a failure**: an
    /// annotation without a pop-up has no window to open, and this verb
    /// deliberately does not manufacture one, because choosing its `/Rect`
    /// would be authoring rather than a state change.
    ///
    /// When BOTH are `false` the call was a no-op and **no undo entry was
    /// pushed** — the state was not refused, there was simply nowhere to put
    /// it. A shell offering this over a mixed selection can send everything
    /// and read this pair, rather than filtering by subtype and keeping its
    /// own copy of which shapes have windows.
    pub popup_written: bool,
}

/// What a page's `/Tabs` entry (ISO 32000-1 §7.7.3.3 Table 30, values in
/// §12.5.1; ISO 32000-2 Table 31 adds two) says about how its annotations
/// are to be tabbed through — read, never inferred.
///
/// This exists because `AnnotationsMut::reorder_annotations` permutes the
/// `/Annots` array, and **array order governs the tab order only when
/// `/Tabs` lets it**. A page that declares `/R`, `/C` or `/S` derives its
/// tab order from geometry or from the structure tree, so reordering its
/// array changes the paint order and nothing the operator was trying to
/// change. The verb reorders anyway — the caller asked for the array — and
/// discloses which of these the page carries so the shell can say *"this
/// page tabs by row; the order you arranged is not the order a reader will
/// use"* rather than let the operator find out by tabbing.
///
/// Values other than the two 1.x names and the three 2.0 names are kept
/// verbatim in [`Self::Other`] rather than collapsed to "unknown": a
/// disclosure that names the value the file actually carries is checkable
/// against the file; one that says "something else" is not.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum PageTabs {
    /// No `/Tabs` entry. Table 30/31 carries no `Default value:` line —
    /// conspicuously, on a table where the standard states defaults for
    /// `CropBox`, `Rotate` and others — and neither edition names a fallback
    /// anywhere, so the file states **no tab order at all**. In practice
    /// readers use `/Annots` order, but that is a fact about implementations
    /// (spec corpus `iso32000__ref__annots_array_order.md` `TAB-N1`), not
    /// about the file.
    Absent,
    /// `/R` — row order (PDF 1.5).
    Row,
    /// `/C` — column order (PDF 1.5).
    Column,
    /// `/S` — structure order (PDF 1.5): the order the annotations appear in
    /// the structure tree. `/Annots` order is irrelevant to tabbing.
    Structure,
    /// `/A` — annotations-array order (PDF 2.0): the order of `/Annots`
    /// **is** the tab order. The one value under which a reorder does
    /// exactly what the operator meant, and says so.
    ArrayOrder,
    /// `/W` — widget order (PDF 2.0): widgets first, in `/Annots` order.
    ///
    /// What follows them is **contested inside ISO 32000-2 itself**
    /// (`TAB-A1` in the spec corpus): Table 31 says the other annotations
    /// follow *"in the same array ordering"*, §12.5.1 says *"in row order"*.
    /// Both are body text; no erratum exists. pdfcer reads Table 31 — the
    /// tail in `/Annots` order — and says so here rather than stating one
    /// side as settled; [`Self::array_order_governs`] answers `Widgets`
    /// for this value for exactly that reason.
    WidgetOrder,
    /// Any other name, verbatim (UTF-8-lossy).
    Other(String),
}

impl PageTabs {
    /// Read a `/Tabs` value. `None` (no entry) is [`Self::Absent`].
    /// Workspace-internal (hidden): the page-handle and PDF/UA readers in
    /// `pdfcer-core` share it with the reorder verb.
    #[doc(hidden)]
    pub fn from_entry(entry: Option<&Object>) -> Self {
        match entry.and_then(Object::as_name).map(Name::as_bytes) {
            None => Self::Absent,
            Some(b"R") => Self::Row,
            Some(b"C") => Self::Column,
            Some(b"S") => Self::Structure,
            Some(b"A") => Self::ArrayOrder,
            Some(b"W") => Self::WidgetOrder,
            Some(other) => Self::Other(String::from_utf8_lossy(other).into_owned()),
        }
    }

    /// How much of the tab order the `/Annots` array order governs under
    /// this value, **as the file states it**.
    ///
    /// `Absent` answers [`ArrayOrderGoverns::Nothing`]: the array order is
    /// what a reader *tends* to use when the file says nothing, but the
    /// question here is what the file states, and an absent entry states
    /// nothing. `/W` answers [`ArrayOrderGoverns::Widgets`] because the
    /// standard contradicts itself about the rest (see [`Self::WidgetOrder`]);
    /// a single `bool` could not carry that honestly.
    #[must_use]
    pub fn array_order_governs(&self) -> ArrayOrderGoverns {
        match self {
            Self::ArrayOrder => ArrayOrderGoverns::Everything,
            Self::WidgetOrder => ArrayOrderGoverns::Widgets,
            _ => ArrayOrderGoverns::Nothing,
        }
    }
}

/// What a `AnnotationsMut::reorder_annotations` call
/// moved, what it left where it was, and what the page says about tabbing.
///
/// Every field is a **disclosure**. The verb's contract is *"move the
/// references and nothing else"*, and the fields exist so the caller can
/// tell whether "nothing else" included something the operator would have
/// wanted moved — a direct-dictionary entry that has no identity to name, or
/// a `/Tabs` value under which the new order is not the tab order at all.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct AnnotsReorder {
    /// How many entries the page's `/Annots` holds after the reorder — the
    /// same number as before; this verb never adds or drops one.
    pub entries: usize,
    /// How many entries ended up at a different index than they started.
    /// `0` means the order given was the order the page already had, and no
    /// command was recorded.
    pub moved: usize,
    /// Of [`Self::moved`], how many are **not** form widgets.
    ///
    /// `/Annots` order is paint order for every annotation, not only the
    /// ones an operator tabs through. Moving a `/Link` or a markup past
    /// another changes which one is drawn on top where they overlap — a side
    /// effect of arranging a tab order that the operator did not ask for and
    /// cannot see in a list of fields. Zero is the common case and means the
    /// reorder touched nothing but widgets.
    pub non_widgets_moved: usize,
    /// Entries that are **not indirect references** — a dictionary written
    /// directly into the array (Table 164 permits it; producers rarely do
    /// it) or a non-dictionary value. They have no object id to be named
    /// by, so `new_order` cannot list them, and they stay at the index they
    /// had. Non-zero is the *"it could not fully take"* signal the shell
    /// should surface.
    pub pinned: usize,
    /// The page's `/Tabs` entry, as found. Not written by this verb.
    pub tabs: PageTabs,
    /// `true` when the page shared an indirect `/Annots` array with another
    /// page and pdfcer copied it before reordering, so the other page keeps
    /// its order (the same X7 copy-on-write the append path performs).
    pub array_copied: bool,
    /// `true` when the page carries a `/TrapNet` annotation, which was held
    /// in its slot rather than permuted: ISO 32000-1 §12.5.6.21 requires it
    /// to be the last entry. A caller that listed it last had that entry
    /// accepted and ignored.
    pub trap_net_pinned: bool,
    /// `true` when the trap network's `/AnnotStates` array (Table 366) was
    /// permuted alongside `/Annots` so the two stay index-parallel — the one
    /// case in which this verb writes an annotation dictionary.
    pub annot_states_permuted: bool,
    /// How many `/GoToE` target dictionaries elsewhere in the document had
    /// an integer `/A` pointing into this page's `/Annots` (Table 202) and
    /// were re-indexed to the annotation's new position, so the embedded-
    /// file link still names the annotation its author chose.
    pub goto_e_targets_reindexed: usize,
}

/// What a `AnnotationsMut::move_annotation` call translated,
/// and everything an operator could not otherwise see (`Pass 149.0`).
///
/// Every field is a **disclosure**, not a statistic. A move that silently
/// left half an annotation's geometry behind renders correctly today and
/// wrong in the next tool that regenerates the appearance from the keys —
/// which is the whole reason this type enumerates what it touched rather
/// than returning `()`.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct AnnotationMove {
    /// `/Subtype`, for the operator's message.
    pub subtype: String,
    /// The `/Rect` before and after.
    pub from: page_tree::Rect,
    /// The `/Rect` after the translation.
    pub to: page_tree::Rect,
    /// Which geometry keys were found and translated, in the order tried.
    ///
    /// **Empty is a real and correct answer** — a `/Text` sticky note or a
    /// `/Stamp` carries no geometry key at all, and its `/Rect` *is* its
    /// geometry. A caller must not read empty as failure.
    pub geometry_keys_moved: Vec<String>,
    /// `true` when the annotation carries an `/AP` that was deliberately
    /// **left untouched**.
    ///
    /// This is the load-bearing disclosure of the whole verb. See
    /// `AnnotationsMut::move_annotation` for why not rewriting it is correct
    /// rather than lazy: §12.5.5 recomputes matrix **A** from the appearance
    /// `BBox` and the new `/Rect`, so a pure translation of `/Rect`
    /// translates the painted artwork by exactly the same vector, with no
    /// stretch and no re-authoring. Rewriting the stream would instead risk
    /// destroying an appearance pdfcer did not author.
    pub appearance_carried: bool,
    /// `true` when the annotation carries `/RD` (rect differences), which
    /// were **not** translated.
    ///
    /// Correct, and worth saying out loud because it looks like an omission:
    /// §12.5.6.x `/RD` is a set of four **inset distances**, not coordinates.
    /// Translating them would move the inner box relative to `/Rect` — i.e.
    /// deform the annotation while claiming to have moved it.
    pub rect_differences_untouched: bool,
    /// The `/Popup` this annotation owns, if any — **not moved**.
    ///
    /// A popup is a separate annotation with its own `/Rect` and its own
    /// position, which §12.5.6.14 leaves to the reader. Moving the parent
    /// does not drag it, and a shell that wants them to travel together
    /// issues a second move.
    pub popup_left_behind: Option<ObjId>,
}

/// What `AnnotationsMut::set_annotation_layer` did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct AnnotationLayerChange {
    /// Whether anything was written. `false` records no undo entry.
    pub changed: bool,
    /// The annotation's `/Subtype`, for the report.
    pub subtype: String,
    /// The `/OC` reference before: a layer, a membership dictionary, or
    /// `None` when the annotation was on no layer.
    pub before: Option<ObjId>,
    /// The layer it is on now; `None` for no layer.
    pub after: Option<ObjId>,
    /// Whether its `/Popup` companion was given the same `/OC`.
    pub popup_written: bool,
}
/// How much of a page's tab order its `/Annots` array order governs — the
/// answer to [`PageTabs::array_order_governs`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArrayOrderGoverns {
    /// The file states no relationship between array order and tabbing
    /// (`/Tabs` absent, `/R`, `/C`, `/S`, or an unknown value).
    Nothing,
    /// `/Tabs /W`: the widgets' visit order is the array order; the other
    /// annotations' is contested in the standard.
    Widgets,
    /// `/Tabs /A`: every annotation is visited in array order.
    Everything,
}
