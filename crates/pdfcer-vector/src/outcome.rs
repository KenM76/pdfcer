//! What the object edit verbs report: transform, paint and in-form surgery
//! outcomes. Re-exported by `pdfcer_core::edit`.

use pdfcer_model::object::{Dict, ObjId};
use pdfcer_session::history::ObjectWrite;

/// What `EditSession::transform_objects` did — and what
/// `EditSession::transform_preview` says it *would* do (`Pass 113.0`).
///
/// One type for both, deliberately: the preview is the verb's own planner run
/// without the commit, so a caller comparing the two is comparing the same
/// fields rather than two shapes it has to reconcile.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct TransformOutcome {
    /// How many objects were wrapped.
    ///
    /// **Not necessarily the length of the caller's index list.** Duplicate
    /// indices, and an object whose byte span is contained inside another
    /// selected object's, are collapsed by the planner — because wrapping a
    /// contained span twice would apply the transform to those marks twice,
    /// which is the one arithmetic error here that renders as *almost* right.
    /// A shell that shows "12 objects moved" needs this number rather than its
    /// own count.
    pub objects_transformed: u64,
    /// Whether a singular transform was **clamped** rather than applied
    /// ([`SingularPolicy::Clamp`](crate::SingularPolicy::Clamp)).
    ///
    /// Always `false` under the default policy, which refuses instead. When
    /// true, the selection is not the size the operator's gesture asked for —
    /// it asked for zero — so a shell that ignores this shows a drag that
    /// visibly did not land where the pointer was.
    pub clamped: bool,
    /// Every operator-facing disclosure, verbatim.
    pub disclosures: Vec<String>,
    /// The caller's indices of the objects whose line weight could not be
    /// kept under `TransformOptions::scale_stroke_width` `false` (a form
    /// XObject, or a path whose run holds an operator the operand rewrite
    /// cannot carry): their stroke scaled with them. Always empty when
    /// stroke widths scale. Sorted, one entry per object.
    pub stroke_width_changed: Vec<usize>,
}

impl TransformOutcome {
    /// The outcome of a transform plan; `not_kept` holds positions in
    /// `indices`, the caller's selection.
    pub(crate) fn from_plan(
        planned: crate::PlannedEdit,
        not_kept: &[usize],
        indices: &[usize],
    ) -> Self {
        Self {
            objects_transformed: planned.operators_touched as u64,
            clamped: planned.disclosures.iter().any(|d| d.contains("CLAMPED")),
            disclosures: planned.disclosures,
            stroke_width_changed: positions_to_indices(not_kept, indices),
        }
    }
}

/// Map positions in a selection to the caller's indices, sorted and
/// deduplicated.
#[doc(hidden)]
pub fn positions_to_indices(positions: &[usize], indices: &[usize]) -> Vec<usize> {
    let mut out: Vec<usize> = positions
        .iter()
        .filter_map(|&p| indices.get(p).copied())
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// What `EditSession::set_object_paint` did, per object (`Pass 219.0`).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct PaintOutcome {
    /// Paint-order indices that were recoloured.
    pub changed: Vec<usize>,
    /// Objects left alone, each with the reason — see [`PaintRefusal`].
    ///
    /// A SEPARATE LIST, not a count, because the consuming shell asked for
    /// exactly this: *"a selection of twelve strokes where three are in a
    /// colour space pdfcer will not rewrite needs to say 'nine changed', not
    /// 'done'."*
    pub refused: Vec<PaintRefusal>,
    /// What the operator is told (rule 4) about a page edit. The in-form
    /// verbs put theirs on [`FormSurgeryOutcome::disclosures`] instead.
    pub disclosures: Vec<String>,
}

/// Why one object was not recoloured.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct PaintRefusal {
    /// The object's paint-order index.
    pub object: usize,
    /// Why, in a form a shell can show without inventing wording.
    pub reason: PaintRefusalReason,
    /// The colour-space resource name from `cs`/`CS`, when there was one.
    /// Present so a shell can name the ink rather than say "some space".
    pub space: Option<Vec<u8>>,
}

/// The kinds of refusal `EditSession::set_object_paint` and
/// `EditSession::set_object_stroke_style` issue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PaintRefusalReason {
    /// The object's paint is in a colour space pdfcer does not decode —
    /// `/Separation`, `/DeviceN`, `/ICCBased`, `/Indexed`, `/Lab`.
    ///
    /// THE REFUSAL THAT MATTERS. A CAD sheet's strokes are frequently named
    /// spot inks, and writing `DeviceRGB` over one would look right on screen
    /// and **destroy the plate**. Refused rather than converted, and named
    /// rather than counted, so an operator learns which lines and why.
    UndecodedColourSpace,
    /// The object is painted with a PATTERN (§8.7.3), which has no colour at
    /// all. Distinct from the above because replacing a pattern with a flat
    /// colour is a different act from replacing an ink pdfcer cannot read, and
    /// a shell should offer them differently.
    Pattern,
    /// The object is not a path — text and images carry their colour
    /// elsewhere and are not recoloured by this verb.
    NotAPath,
    /// The object already has the value asked for, so nothing was written
    /// (`EditSession::set_object_stroke_style` on an image or form whose
    /// opacity in force is the one requested).
    Unchanged,
}

impl PaintOutcome {
    /// Assemble an outcome; for the session's other paint verbs, which sit
    /// outside this crate and cannot name the private-field constructor.
    #[doc(hidden)]
    #[must_use]
    pub const fn from_parts(
        changed: Vec<usize>,
        refused: Vec<PaintRefusal>,
        disclosures: Vec<String>,
    ) -> Self {
        Self {
            changed,
            refused,
            disclosures,
        }
    }
}

impl PaintRefusal {
    /// Assemble a refusal; see [`PaintOutcome::from_parts`].
    #[doc(hidden)]
    #[must_use]
    pub const fn from_parts(
        object: usize,
        reason: PaintRefusalReason,
        space: Option<Vec<u8>>,
    ) -> Self {
        Self {
            object,
            reason,
            space,
        }
    }
}

/// What an edit **inside a form XObject** did, and the one thing about it the
/// operator must be told (`Pass 188.0`).
///
/// # `invocations` is the whole point of this type
///
/// A form XObject has **one set of bytes**, and §8.10.1 explicitly allows it
/// to be drawn many times — naming CAD output as its own illustration. So an
/// edit to an object inside a form necessarily changes **every place that form
/// is drawn**, on every page. pdfcer cannot prevent that structurally: there is
/// exactly one stream object to write.
///
/// Decision 076 ruled that this is **edit-in-place, disclosed**, with
/// `EditSession::unshare_form` as the operator's option, and `Pass 188.0`
/// carries that ruling over from text editing to geometry unchanged. This
/// struct is the disclosure half. A shell turns it into an offer —
/// *"this drawing is used on 12 pages; make this page's copy separate?"* —
/// which is the good outcome, and is available precisely **because** the
/// unshare is not compulsory.
///
/// Per project rule 4 the edit is not gated on that offer and the drawn result
/// is not marked: the disclosure lives off-canvas and Save is the commit
/// point.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct FormSurgeryOutcome {
    /// The form XObject whose stream was rewritten.
    pub form: ObjId,
    /// How many `Do` invocations of that form the document contains — i.e.
    /// how many places on paper this one edit changed.
    ///
    /// `1` means the edit was local after all. Anything higher is the number a
    /// shell should put in front of the operator.
    pub invocations: usize,
    /// Across how many pages those invocations fall.
    ///
    /// Reported separately from [`Self::invocations`] because they answer
    /// different operator questions: a title block drawn once on each of
    /// twelve sheets is 12/12, and a hatch pattern drawn forty times on one
    /// sheet is 40/1. The first is *"you changed every sheet"*; the second is
    /// *"you changed one sheet forty times over"*, which is not alarming.
    pub pages: usize,
    /// Everything the planner disclosed, plus the reach sentence when the form
    /// is drawn more than once.
    pub disclosures: Vec<String>,
    /// For the transform verbs, the caller's leaf indices of the objects whose line weight could not be
    /// kept under `TransformOptions::scale_stroke_width` `false` (a form
    /// XObject, or a path whose run holds an operator the operand rewrite
    /// cannot carry): their stroke scaled with them. Empty for every
    /// other form verb. Sorted, one entry per object.
    pub stroke_width_changed: Vec<usize>,
}

impl FormSurgeryOutcome {
    /// An outcome with no stroke-width report; the transform verbs fill that
    /// field afterwards.
    #[doc(hidden)]
    #[must_use]
    pub const fn from_parts(
        form: ObjId,
        invocations: usize,
        pages: usize,
        disclosures: Vec<String>,
    ) -> Self {
        Self {
            form,
            invocations,
            pages,
            disclosures,
            stroke_width_changed: Vec::new(),
        }
    }
}

/// What a form edit commits besides the form's new content.
#[doc(hidden)]
#[derive(Debug, Default)]
pub struct FormExtras {
    /// Resource objects written in the same command.
    pub writes: Vec<ObjectWrite>,
    /// The form's dictionary, when a binding went inside it.
    pub form_dict: Option<Dict>,
    /// Disclosures to report beyond the planner's.
    pub disclosures: Vec<String>,
}

/// What `EditSession::set_object_paint_in_form` and
/// `EditSession::set_object_stroke_style_in_form` did.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct FormPaintOutcome {
    /// Per leaf: `changed` and `refused` hold **leaf indices** (into
    /// [`crate::PageObjects::leaves`]), as passed in.
    pub paint: PaintOutcome,
    /// The form rewritten and how far it reaches; `None` when nothing
    /// changed (every leaf refused, or nothing to set).
    pub reach: Option<FormSurgeryOutcome>,
}
