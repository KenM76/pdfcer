//! # `pdfcer-edit-error` -- the error every edit-session verb reports.
//!
//! `EditError` is the one error type of `pdfcer-core`'s `EditSession`. It
//! lives here, above every feature crate, so the `From` conversions from each
//! feature crate's own verb error (module `from`) sit next to it.
//! `pdfcer-core` re-exports it as `edit::EditError`.
#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented
)]

mod from;
#[cfg(feature = "signing")]
pub use from::apply_error;
pub use from::session_error;

use pdfcer_annot::flatten_refusal::AnnotFlattenRefusalReason;
use pdfcer_annot::verbs::AnnotationGroupError;
use pdfcer_attach::verbs::layer_order::dotted_path;
use pdfcer_metadata::{InfoKeyProblem, ReservedInfoKey};
use pdfcer_model::object::ObjId;
use pdfcer_model::page_tree::PageTreeError;
use pdfcer_pageops::page_box::PageBox;
use pdfcer_pageops::separation::SeparationSplitRefused;
use pdfcer_session::kind::VertexEditKind;
pub use pdfcer_session::session::ENCRYPTED_EDIT_REFUSED;

/// Why an edit could not be performed.
///
/// Every variant names a condition the operator (or the calling front
/// end) can act on. There is deliberately no catch-all "edit failed".
#[derive(Debug, Clone, thiserror::Error)]
#[non_exhaustive]
pub enum EditError {
    /// `EditSession::set_info_entry` was given a key it does not edit.
    #[error("/Info key {key:?} is not editable as text")]
    InfoKeyReserved {
        /// Which key.
        key: ReservedInfoKey,
    },
    /// `EditSession::set_info_entry` was given a key no PDF name can be.
    #[error("not a usable /Info key: {problem:?}")]
    InvalidInfoKey {
        /// What is wrong with it.
        problem: InfoKeyProblem,
    },
    /// `EditSession::delete_outline_item` was given the outline ROOT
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
    /// `EditSession::move_outline_item` was asked to move a bookmark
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
    /// `ResizeOptions::allow_appearance_distortion` was not set.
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
    /// `EditSession::resize_annotation` was asked to resize an annotation
    /// whose appearance is a **fixed-size marker** (`Pass 277.0`).
    ///
    /// # Why this is a refusal about the KIND, not about the artwork
    ///
    /// `EditError::ResizeAppearanceNotRebuildable` says *"pdfcer did not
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
    /// `ResizeOptions::allow_appearance_distortion` would be the wrong
    /// consent to take here. It means *"I accept a distorted appearance"*, and
    /// a conforming reader does not distort this one — it **ignores** the new
    /// size. An option whose name describes an outcome that will not happen is
    /// worse than no option.
    ///
    /// `pdfcer_render` draws it the same way: the appearance keeps its own
    /// size, pivoted on the `/Rect` upper-left corner.
    ///
    /// Position is the property this annotation does have:
    /// `EditSession::move_annotation` is the verb for it.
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
    /// An `InkEdit` named a stroke the `/InkList` does not have
    /// (`Pass 278.0`).
    ///
    /// Separate from `EditError::AnnotationVertexIndexOutOfRange` because an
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
    /// An `InkEdit` named a point that stroke does not have (`Pass 278.0`).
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
    /// `InkEdit::RemoveStroke` is the verb for getting rid of the stroke,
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
    /// `InkEdit::RemoveStroke` or `InkEdit::ReplaceStroke` would have left
    /// the `/InkList` empty or the stroke degenerate (`Pass 278.0`).
    ///
    /// An `/Ink` with no strokes paints nothing and describes nothing; the
    /// annotation still exists, still holds a `/Contents` and still appears in
    /// a comment list, so the file would carry an invisible comment anchored
    /// nowhere. Deleting the annotation is
    /// `EditSession::delete_annotation` — a different promise, because it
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
    /// `EditSession::respan_text_markup` was given an annotation that is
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
    /// A `LinkTarget::Uri` cannot be written as a URI action
    /// (§12.6.4.7 requires 7-bit ASCII).
    #[error("the link address cannot be written: {reason}")]
    LinkUriInvalid {
        /// Why, for the operator.
        reason: &'static str,
    },
    /// A `LinkBorder::width` is not a finite number above zero. For no
    /// border, pass `None`.
    #[error("a link border width must be above zero, got {given}; pass no border for none")]
    LinkBorderWidthInvalid {
        /// The width given.
        given: f64,
    },
    /// `EditSession::replace_image` was given a page object that is not an
    /// image: a path, text, or a form XObject.
    #[error("page object {index} is {kind}, not an image")]
    ReplaceImageOnOther {
        /// The object index.
        index: usize,
        /// `"path"`, `"text"` or `"form"`.
        kind: &'static str,
    },
    /// `EditSession::deskew_image` or `EditSession::detect_image_skew`
    /// cannot work on this image; `reason` says why (an inline image, a soft
    /// mask, an undecodable codestream, an angle out of range).
    #[error("this image cannot be deskewed: {reason}")]
    DeskewUnsupported {
        /// Why, in a sentence fragment.
        reason: String,
    },
    /// `EditSession::upscale_image` cannot work on this image; `reason`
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
    /// `PageObjects::leaves` (`Pass 188.0`).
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
    /// Its own variant rather than `Self::PageOutOfRange`, because the two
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
    /// `Document::next_object_number`).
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
    /// `Document::suppressed_object_count`.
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
    /// root holds `/Kids`), which `EditSession::attach_file` does not yet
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
    /// `GroupDeletion::Refuse`.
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
    /// `EditSession::rotate_annotation`'s job and it refuses widgets for the
    /// mirror-image reason.
    #[error(
        "a widget's rotation is /MK /R (ISO 32000-1 12.5.6.19 Table 189), which shall be a multiple of 90 degrees; {degrees} is not one, and pdfcer will not round it into a rotation you did not ask for"
    )]
    WidgetRotationNotQuarterTurn {
        /// The angle that was asked for.
        degrees: i64,
    },
    /// `EditSession::turn_widget` was asked for a non-zero multiple of 90:
    /// that is `/MK /R`, which `EditSession::rotate_widget` writes so that a
    /// regenerating viewer keeps it.
    #[error(
        "{degrees} degrees is a quarter turn; use rotate_widget, which writes it as /MK /R (ISO 32000-1 12.5.6.19) where every viewer keeps it"
    )]
    WidgetTurnIsQuarterTurn {
        /// The angle that was asked for.
        degrees: f64,
    },
    /// `EditSession::turn_widget` found no normal appearance stream with a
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
    /// `EditSession::turn_widget` would have to copy an appearance stream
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
    /// `EditSession::set_button_action` was called on a field that is not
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
    /// `Self::ButtonActionHideTargetNotTerminal` takes for a hide target,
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
    /// `AdvisoryHelper::Keystroke`
    /// handed to the validate verb: the classifier keeps such a helper's NAME
    /// and discards its arguments, so re-emitting it would drop the filter
    /// while reporting success. See
    /// `form_script::emit`.
    #[error("pdfcer cannot write that script for {name}: {why}")]
    FieldScriptNotEmittable {
        /// The fully-qualified field name.
        name: String,
        /// The refusal, from
        /// `NotEmittable::describe`.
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
    /// to do something different. `SubmitFormat` makes most of the gates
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
    /// `forms::parse_acroform` models it as a field — correctly, since the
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
    /// on. That rule is not new — `pdfcer_dimension::DimensionModel::set_group_visible`
    /// has enforced it since `Pass 12.M2`.
    ///
    /// # What is new is SAYING SO
    ///
    /// The model enforced it by returning `true` — "still visible" — and
    /// `crate::edit::DimensionsMut::toggle_dimension_layer` passed that back as `Ok(true)`,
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
    /// This is the same shape as `Self::DimensionGroupIsDefault` — a rule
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
    /// one `pdfcer_dimension::DimensionModel::new` guarantees exists. The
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
    /// `GroupDeletion::Reassign` named the group being deleted.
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
    /// (`DimensionKind::extension_reach`),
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
    /// `DimensionKind::Angular`'s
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
    /// `crate::edit::DimensionsMut::set_centre_mark` was asked to clear the mark of a
    /// standalone centre mark, which is nothing without it; removing one is
    /// `crate::edit::DimensionsMut::delete_dimension`.
    #[error(
        "ce dimension {id} is a standalone centre mark; it cannot lose its mark, delete the ce dimension instead"
    )]
    CentreMarkRequired {
        /// The dimension id.
        id: u32,
    },
    /// `crate::edit::DimensionsMut::set_centre_mark` named a ce dimension that carries no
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
    /// `crate::edit::DimensionsMut::add_dimension` or `crate::edit::DimensionsMut::set_centre_mark`.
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
    /// `crate::edit::Dimensions::vertex_edit_preview` answers the same question without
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
    /// (`pdfcer_dimension::sidecar::usable_page_value`), deliberately the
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
        /// `pdfcer_dimension::ToleranceError` itself uses.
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
    /// (`pdfcer_dimension::author_dimension_with_label`), and
    /// `pdfcer_fonts::vartext::encode_winansi` substitutes `?` for anything outside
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
    /// `EditSession::MAX_DIMENSION_LABEL` characters (`Pass 175.0`).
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
    /// The resolver now exists (`pdfcer_forms::forms_author::resolve_field_path`),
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
    FieldAuthoring(#[from] pdfcer_forms::forms_author::FormAuthorError),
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
    /// The index is into the field's widgets as `forms::Field::widgets`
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
    /// `EditSession::add_outline_item` was given a `parent` that is not an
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
    /// `EditSession::add_outline_item` (§12.3.2.2).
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
    /// `EditSession::adopt_widget` was given an object that is not a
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
    /// `EditSession::move_widget_to_field` named a field that is not a
    /// radio-button group; only a radio member's identity is its on-state,
    /// so only radio members can change group (§12.7.4.2.3).
    #[error("`{fqn}` is not a radio-button group, so a button cannot move into or out of it")]
    NotARadioGroup {
        /// The field's fully-qualified name.
        fqn: String,
    },
    /// `EditSession::move_widget_to_field` was asked to move a widget into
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
    /// Wraps `pdfcer_pageops::PageOpError` so
    /// `PageOps::copy_pages` can
    /// hand back what the assembler said without this enum growing a variant
    /// per assembler refusal. Transparent, so the operator reads the
    /// assembler's own sentence rather than a wrapper's paraphrase of it.
    #[error(transparent)]
    PageOp(#[from] pdfcer_pageops::PageOpError),
    /// A **cut** would remove something the clipboard cannot carry back
    /// (`Pass 168.0`).
    ///
    /// # Why cut refuses where copy does not
    ///
    /// Copying an annotation pdfcer does not model costs nothing: the original
    /// stays on the page, the clip carries a
    /// `ClipAnnotation::Unsupported` marker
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
    /// `MAX_UNDO_DEPTH`. A selection larger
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
        /// The ceiling, which is `MAX_UNDO_DEPTH`.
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
    /// A hand-signature mark (`pdfcer_vector::hand_sig`) could not be written.
    /// Nothing was added.
    #[error(transparent)]
    HandSignature(#[from] pdfcer_vector::hand_sig::HandSignatureError),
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
    /// position is a path of child indices into `crate::layers::Layers::order`.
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
    /// opens and `HiddenLayerPolicy::Refuse` was given: removing what it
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
    /// than `pdfcer_dimension::MAX_PLACES` decimal places, or a denominator
    /// outside `1..=``pdfcer_dimension::MAX_DENOMINATOR`. Refused because
    /// the sidecar reader would refuse the record it produced.
    #[error(
        "{fraction:?} cannot be stored: at most {} decimal places, a denominator 1 to {}",
        pdfcer_dimension::MAX_PLACES,
        pdfcer_dimension::MAX_DENOMINATOR
    )]
    DimensionFormatOutOfRange {
        /// The format that was asked for.
        fraction: pdfcer_dimension::FractionMode,
    },
    /// The ce-dimension model refused: every group or ce dimension id has
    /// been given out in this document (ids are never reused).
    #[error(transparent)]
    DimensionModel(#[from] pdfcer_dimension::ModelError),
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
    /// operation lands here. See `pdfcer_sign::signature`.
    ///
    /// A certification signature **without** the `/Perms` entry is
    /// detection only; those edits proceed and report
    /// `SignatureImpact::Invalidated` instead.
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
    /// Reachable only through `PageOpsMut::delete_pages_with` with
    /// `SeparationPolicy::Refuse`; the default policy repairs the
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
    /// A `MarkupNote::modified` date string is not a PDF date (§7.9.4)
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
    /// `EditSession::move_annotation` was called on an annotation that has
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
    /// `EditSession::move_annotation` found no usable `/Rect` to translate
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
    /// `EditSession::set_annotation_rotation` was asked for an **absolute**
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
    /// `crate::annot::Annotation::appearance_rotation_degrees`).
    ///
    /// **`EditSession::rotate_annotation` still works on both**, because a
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
    /// `FieldEdit::appearance` named a `FieldFont::Resource` that is not
    /// in the `/AcroForm` `/DR` `/Font` dictionary.
    ///
    /// # Refused rather than written and hoped for
    ///
    /// `/DA` names a font by a resource key (§12.7.3.3). A key that does not
    /// resolve does not fail loudly — the reader substitutes, and the field
    /// draws in a face nobody chose while looking entirely normal. pdfcer
    /// will not author that.
    ///
    /// Use `FieldFont::Standard` for one of the standard 14, which pdfcer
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
    /// its widgets share; restyle the field with `FieldEdit::with_appearance`.
    #[error(
        "{name:?} is an existing field, so this adds a widget to it, and a widget draws in its field's /DA; nothing was changed. Drop the appearance, or restyle the field with edit-field"
    )]
    FieldAppearanceOnMerge {
        /// The fully-qualified name given.
        name: String,
    },
    /// `FieldEdit::quadding` was given a value ISO 32000-1 §12.7.4.3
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
    /// `MarkupOptions::opacity` was outside `0.0..=1.0`, or was `NaN` or
    /// infinite (`Pass 81.1`).
    ///
    /// **Refused rather than clamped**, which is the opposite of what
    /// `MarkupStyle::opacity` does, and the asymmetry is the point. A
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
    /// points (see `pdfcer_dimension::DimensionKind::anchor_point_count`).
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
    /// **Distinct from `Self::EmptyGeometry` on purpose (R27).** "Empty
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
    /// `EditSession::unembed_fonts` selected no font it could act on.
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
    /// `EditSession::embed_fonts` selected no font it could act on.
    ///
    /// The mirror of `Self::NoFontsToUnembed` and an error for the same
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
    /// `EditSession::convert_to_pdfa` was asked to convert a signed
    /// document without `crate::preflight::PdfaConversion::allow_signed`:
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
    VariableText(#[from] pdfcer_fonts::vartext::VarTextError),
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
    /// `PageOpsMut::set_page_tabs` was asked for `/Tabs /A` or `/W`,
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
        version: pdfcer_model::PdfVersion,
    },
    /// `PageOpsMut::set_page_tabs` would make a document that declares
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
    /// `PageOpsMut::set_page_tabs` was given `PageTabs::Other`. Neither
    /// edition defines a value beyond `R`/`C`/`S`/`A`/`W`, so there is no
    /// meaning to write.
    #[error("/Tabs /{value} is not a value ISO 32000 defines, so pdfcer will not write it")]
    TabsValueUndefined {
        /// The name that was requested.
        value: String,
    },
    /// `EditSession::set_document_language` was given a tag not shaped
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
    /// `EditSession::set_display_doc_title` found no title to show: no
    /// `dc:title` in the XMP metadata, no `/Info /Title`, and none supplied.
    /// pdfcer never invents one.
    #[error(
        "the document has no title (no dc:title in its XMP metadata and no /Info /Title), so \
         there is nothing for the title bar to show; supply a title"
    )]
    DocumentTitleMissing,
    /// `EditSession::mark_untagged_as_artifacts` needs a structure tree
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
    /// `EditSession::write_pdfua_identification` withheld the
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
    /// `EditSession::add_validation_material` was given a blob that cannot
    /// be stored in `/DSS`. Nothing was written.
    #[cfg(feature = "signing")]
    #[error("{} {} of those supplied cannot go into /DSS: {reason}", kind.as_str(), index.saturating_add(1))]
    ValidationMaterialUnreadable {
        /// Which kind of blob.
        kind: pdfcer_sign::sign::ltv::MaterialKind,
        /// Its 0-based position among the supplied blobs of that kind.
        index: usize,
        /// Why, in words.
        reason: String,
    },
    /// `EditSession::add_validation_material` on a document with no
    /// signature: validation material validates signatures.
    #[error(
        "the document has no signature, so there is nothing for validation material to validate"
    )]
    NoSignatureToValidate,
    /// `EditSession::add_validation_material` under a certification that
    /// permits no changes (`/P 1`), without
    /// `pdfcer_sign::sign::ltv::ValidationMaterial::allow_under_no_changes_certification`.
    #[error(
        "the document is certified with no changes permitted (/P 1); the spec exempts a /DSS \
         update from that (ETSI EN 319 142-1 5.4.2.3), but Acrobat is reported to treat one as a \
         change, so pdfcer refuses unless told to proceed"
    )]
    DssUnderNoChangesCertification,
    /// `EditSession::delete_redaction_mark` was given an object that is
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
    /// `EditSession::delete_annotation` was given an object that is not
    /// listed in any page's `/Annots` array (§12.5.2).
    ///
    /// Refused by name for the same reason
    /// `EditError::NotARedactionMark` is: annotations are addressed by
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
    /// `EditSession::flatten_annotations` was asked to burn an annotation
    /// it will not burn; nothing was written.
    #[error("annotation {id} cannot be flattened: {reason}")]
    AnnotationNotFlattenable {
        /// The annotation that was asked for.
        id: ObjId,
        /// Why it is refused.
        reason: AnnotFlattenRefusalReason,
    },
    /// `EditSession::flatten_transparency` was given a raster resolution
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
    /// `EditSession::flatten_transparency` could not flatten a page;
    /// nothing was written.
    #[error("page {} could not be flattened: {reason}", page.saturating_add(1))]
    TransparencyFlattenFailed {
        /// The 0-based page.
        page: usize,
        /// What went wrong.
        reason: String,
    },
    /// `EditSession::delete_annotation` was given a `/Widget`.
    ///
    /// # Refused rather than routed, and that asymmetry is deliberate
    ///
    /// The general verb routes `/Redact` marks and ce dimensions to their
    /// own deletion verbs, so routing widgets to
    /// `EditSession::delete_field` would look like the consistent
    /// choice. It is not, because **the widget-shaped question has two
    /// different right answers and the caller has to pick**: §12.7.3.2
    /// lets one field own widgets on several pages, so deleting *this
    /// widget* (`EditSession::delete_widget`) and deleting *the field
    /// this widget belongs to* (`EditSession::delete_field`) are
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
    /// `EditSession::delete_annotation` was given an annotation whose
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
    /// `Self::AnnotationLocked` rather than a spelling of it: it *"does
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
    /// `crate::annot::AnnotFlags::locked_contents` since annotations
    /// shipped; **nothing consulted it** until this variant existed, which
    /// is what a flag with no display consequence looks like when it is
    /// unenforced — every document behaves identically except the ones
    /// where it matters.
    ///
    /// # Recovery
    ///
    /// Clear the flag first. That is a *property* change, which
    /// `LockedContents` explicitly does **not** restrict — so unlike
    /// `Self::AnnotationLocked`, the remedy here is reachable inside
    /// pdfcer: `EditSession::set_annotation_flags`.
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
    ///   address and `VertexEdit` carries one index. The capability
    ///   itself ships: `EditSession::reshape_ink` and its six named
    ///   wrappers, which this refusal names.
    /// - **`/Line`, insert or remove.** A Line has exactly two endpoints
    ///   (§12.5.6.7 `/L`); a three-point open path *is* a `/PolyLine`, not
    ///   a Line with an extra vertex. Moving either endpoint is supported.
    /// - **`/Square` / `/Circle`.** Defined by `/Rect`, not by vertices —
    ///   `EditSession::resize_annotation` is the verb.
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
    /// `EditSession::delete_annotation` was given a `/TrapNet`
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
    /// Distinct from `Self::FieldNotFound`, and the distinction is the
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
    /// `EditSession::fill_text_field_downgrading_rich_text` — clear bit 26,
    /// DELETE `/RV`, write `/V`, regenerate a plain appearance. That is fully
    /// conformant (the field simply stops being a rich-text field), needs no
    /// XHTML engine, and is a deliberate act the operator asks for rather than
    /// something that happens to their document silently. Or
    /// `EditSession::fill_rich_text_field`, which writes `/RV` and `/V`
    /// together.
    #[error(
        "field {name:?} holds rich (formatted) text; writing plain text into it would leave its stored formatting in charge of what readers display — use the explicit convert-to-plain-text fill or a rich-text fill instead"
    )]
    FieldIsRichText {
        /// The fully-qualified name that was requested.
        name: String,
    },
    /// `EditSession::fill_rich_text_field` named a field without `/Ff`
    /// bit 26 (`RichText`). The fill does not convert a plain field.
    #[error("field {name:?} is not a rich-text field, so it cannot hold formatted text")]
    FieldNotRichText {
        /// The fully-qualified name that was requested.
        name: String,
    },
    /// `EditSession::fill_rich_text_field` was given a value that is not
    /// readable rich text (§12.7.3.4 Table 223).
    #[error("the rich text for field {name:?} could not be read: {source}")]
    InvalidRichText {
        /// The fully-qualified name that was requested.
        name: String,
        /// Why it could not be read.
        #[source]
        source: pdfcer_forms::richtext::RichTextError,
    },
    /// A `/FreeText` restyle was refused because the appearance on disk is
    /// not one pdfcer can reproduce, so its wrapping cannot be recovered and
    /// a re-bake would replace another program's drawing (pdfcer-gui request
    /// G148). Set `TextAnnotStyle::redraw_as_plain` to redraw it anyway.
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
    /// `MarkerStyle::redraw_as_plain` to redraw it anyway.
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
    /// `TextAnnotStyle::redraw_as_plain` to drop `/RC` and `/DS` and redraw.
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
    FormData(#[from] pdfcer_forms::fdf::FdfError),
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
    /// `EditSession::reorder_annotations` was given an order that is not
    /// a permutation of the page's indirect `/Annots` entries.
    ///
    /// Refused rather than repaired, for the reason
    /// `Self::NotAPermutation` gives for pages: an order that omits an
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
    /// `EditSession::reorder_annotations` was asked to put a `/TrapNet`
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
    /// `pdfcer_vector::VectorEditError` names which.
    #[error(transparent)]
    VectorEdit(#[from] pdfcer_vector::VectorEditError),
    /// Objects could not be grouped, or a form could not be ungrouped
    /// (`EditSession::group_objects`, `EditSession::ungroup_form`).
    #[error(transparent)]
    Group(#[from] pdfcer_vector::GroupError),
    /// Annotations could not be grouped or ungrouped
    /// (`EditSession::group_annotations`,
    /// `EditSession::ungroup_annotations`).
    #[error(transparent)]
    AnnotationGroup(#[from] AnnotationGroupError),
    /// A clipboard copy or paste was refused (`Pass 120.0`) — an unresolvable
    /// resource on the source page, a payload from a newer build, or an
    /// inconsistent one. The inner `pdfcer_vector::ClipError` names which.
    ///
    /// Kept separate from `Self::VectorEdit` rather than folded into it: a
    /// clipboard refusal is about a PAYLOAD, and a shell showing it has a
    /// different recovery to offer (re-copy, or tell the operator which build
    /// wrote the clip) from the one it offers for a stale selection index.
    #[error(transparent)]
    Clip(#[from] pdfcer_vector::ClipError),
    /// A basic vector edit could not read the page's content stream to
    /// decompose it (Pass 9c-min) — a decode/tokenize failure identical to
    /// the one the renderer would hit on the same page.
    #[error("the page content could not be read for a vector edit: {0}")]
    VectorEditContent(#[source] pdfcer_model::content::ContentError),
    /// A basic vector edit named a page that has no `/Contents` stream to
    /// edit (an empty page).
    #[error("page {page_index} has no /Contents stream to vector-edit")]
    VectorEditNoContents {
        /// The 0-based page index.
        page_index: usize,
    },
    /// `EditSession::mark_redaction_outside` was given a kept rectangle
    /// covering the whole page, so nothing lies outside it to mark.
    #[error("the kept area covers the whole page; nothing lies outside it to redact")]
    RedactOutsideNothing {
        /// The 0-based page index.
        page_index: usize,
    },
    /// An image was asked to be placed in a rectangle with no area.
    ///
    /// Its own variant rather than a reuse of
    /// `Self::FieldRectDegenerate`: the two are the same *shape* of
    /// mistake but the operator gestures that produce them are unrelated
    /// (a click-without-drag on the canvas versus a mistyped `--rect`), and
    /// the message a front end should show differs. §8.9.4 maps the image
    /// onto the unit square, and scaling that square by zero produces a
    /// singular matrix — the same degenerate-transform hole §12.5.5 leaves
    /// for a zero-extent appearance box, and one every reader resolves
    /// differently.
    /// `EditSession::set_markup_style` was pointed at an annotation
    /// whose appearance pdfcer cannot regenerate.
    #[error(transparent)]
    MarkupSpec(#[from] pdfcer_forms::annot_author::SpecReadError),
    /// `EditSession::set_markup_style` was pointed at a **ce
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
    /// already exists: `crate::edit::DimensionsMut::set_dimension_style` restyles a ce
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
    /// A `MarkupStyle` property was set on a `/Subtype` that has no such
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
    /// `MarkupStyleSupport` answers the same question in advance, which
    /// is how a shell avoids ever seeing this.
    #[error(
        "annotation {id} is a /{subtype} and has no {property}; ISO 32000-1 §12.5.6 gives that property to other subtypes only — ask MarkupStyleSupport::for_subtype before offering the control"
    )]
    StylePropertyNotApplicable {
        /// The annotation that was asked to change.
        id: ObjId,
        /// Its `/Subtype`, as a displayable string.
        subtype: String,
        /// Which `MarkupStyle` field did not apply — `"border width"`,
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
    ///   `crate::writer::serialize`'s real-number emitter substitutes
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
    /// `MediaBoxChange::size_advisory` and written, never declined.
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
    /// `PageOpsMut::set_crop_boxes` was asked for a crop box that would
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
    /// `PageOpsMut::set_page_boxes` was asked for a bleed, trim or art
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
    /// `PageOpsMut::set_page_boxes` was given two edits for the same box
    /// on the same page; which should win is not guessed.
    #[error("page {page_index}: {} is edited twice in one call", target.key())]
    PageBoxRepeated {
        /// The 0-based page.
        page_index: usize,
        /// The repeated box.
        target: PageBox,
    },
    /// A page selected for `PageOpsMut::scale_pages` carries ce
    /// dimensions: scaling would desynchronise them from the `/PieceInfo`
    /// sidecar that is their authoritative model.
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
    /// `PageOpsMut::scale_pages` was refused before writing anything.
    #[error(transparent)]
    ScaleRefused(#[from] pdfcer_pageops::ScaleRefusal),
    /// A Bates stamp request that cannot be written
    /// (`EditSession::stamp_bates`).
    #[error(transparent)]
    Bates(#[from] pdfcer_pagemarks::bates::BatesError),
    /// An XFA field value that cannot be written
    /// (`EditSession::fill_xfa_field`).
    #[error(transparent)]
    XfaFill(#[from] pdfcer_xfa::XfaFillError),
    /// `EditSession::materialize_xfa` on a document that is not a dynamic
    /// XFA form.
    #[error("the document is not a dynamic XFA form")]
    XfaNotDynamic,
    /// `EditSession::materialize_xfa` on a signed document: replacing its
    /// pages would orphan the signatures.
    #[error("the form carries {signatures} signature(s); writing its pages would orphan them")]
    XfaSigned {
        /// Signature dictionaries found.
        signatures: usize,
    },
    /// `EditSession::alias_ink` with a name it cannot alias.
    #[error("cannot alias the ink \"{name}\": {reason}")]
    InkNameRefused {
        /// The name refused; empty for an empty name.
        name: String,
        /// One clause.
        reason: &'static str,
    },
    /// `EditSession::alias_ink` could not alias safely, and changed
    /// nothing: its search was cut short, or a rename would change an
    /// object a refused `DeviceN` space shares.
    #[error("cannot alias the ink: {reason}")]
    InkAliasRefused {
        /// One sentence.
        reason: String,
    },
    /// `EditSession::convert_colours` cannot run: no usable destination
    /// profile, no output intent to take one from, or no source selected.
    #[error("cannot convert colours: {reason}")]
    ColourConversionRefused {
        /// One sentence.
        reason: String,
    },
    /// A 3D model that cannot be embedded
    /// (`ThreeDMut::add_3d_annotation`).
    #[error(transparent)]
    ThreeD(#[from] pdfcer_threed::ThreeDEmbedError),
    /// A header or footer that cannot be written
    /// (`EditSession::stamp_running_text`).
    #[error(transparent)]
    RunningText(#[from] pdfcer_pagemarks::running_text::RunningTextError),
    /// Printer's marks that cannot be drawn
    /// (`EditSession::add_printer_marks`).
    #[error(transparent)]
    PrinterMarks(#[from] pdfcer_pagemarks::printer_marks::PrinterMarksError),
}
