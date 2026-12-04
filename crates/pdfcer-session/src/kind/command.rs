//! [`CommandKind`]: the label of every command the log records.

use pdfcer_model::object::ObjId;

use super::{AnnotKind, DimensionEnd, InfoField, InkEditKind, VertexEditKind};

/// What an undo-stack entry did, in structured form.
///
/// Deliberately **not** a display string. Decision 002 R1 keeps every
/// user-facing string in `pdfce-gui`'s `ui_text` catalog, and R4 makes
/// core diagnostics structured data a front end maps to its own text —
/// so `pdfcer-core` returning "Set title" would put an English string in
/// the wrong crate and make it invisible to a future localization.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum CommandKind {
    /// A bookmark was appended to the document outline (§12.3.3).
    ///
    /// Carries nothing: an undo-control label wants *"add bookmark"*,
    /// and the title is a `String`, which `CommandKind`'s `Copy + Eq`
    /// bound does not allow.
    AddOutlineItem,
    /// `EditSession::set_outline_title`, `EditSession::delete_outline_item`
    /// or `EditSession::move_outline_item` changed an existing bookmark.
    ///
    /// Distinct from adding one: undoing an add removes the item, undoing an
    /// edit restores the previous title or the previous position of an item
    /// that stays.
    EditOutlineItem,
    /// A named destination was defined in the `/Names` `/Dests` name tree
    /// (§12.3.2.3).
    AddNamedDestination,
    /// An existing widget annotation was registered as a form field
    /// (§12.7.3). Undoing it de-registers the field; the widget itself
    /// stays on the page, which is where it was before.
    AdoptWidget,
    /// An entire document was merged into this one (`Pass 106.0`).
    ///
    /// Filed as `106.0`, though commit `9f663f9`'s subject line says
    /// "Pass 104.0" and cannot be changed. `104.0` was already the
    /// ce-dimension group verbs (`ad960f2`), shipped earlier the same day —
    /// the engineer asserted a Pass ID from memory instead of grepping the
    /// ledger, and the librarian caught the collision at filing time.
    /// **`git log` and `ROADMAP.md` therefore disagree about this one Pass;
    /// the ROADMAP is right.**
    ///
    /// Distinct from [`Self::InsertPages`] because undoing it removes the
    /// merged field tree as well as the pages, and an undo label that said
    /// "insert pages" would understate what is about to be reversed.
    MergeDocument {
        /// How many pages arrived.
        count: usize,
    },
    /// The catalog's `/Names` → `/Pages` name tree was written, making the
    /// document a stamp collection (`Pass 288.0`).
    SetNamedPages,
    /// A document-information field was given a value.
    SetInfoField(InfoField),
    /// A document-information field was removed.
    ClearInfoField(InfoField),
    /// A non-standard document-information entry was given a value.
    SetInfoEntry,
    /// A non-standard document-information entry was removed.
    ClearInfoEntry,
    /// One page's `/Rotate` was set. The index is into
    /// `EditSession::pages`' document-order list.
    SetPageRotation {
        /// 0-based page index.
        page_index: usize,
        /// The rotation that was applied, normalized to {0, 90, 180, 270}.
        degrees: u16,
    },
    /// One page's `/MediaBox` was set (§7.7.3.3).
    ///
    /// Carries only the page index, for two reasons. `CommandKind` is
    /// `Copy + Eq` and a `crate::page_tree::Rect` is `f64`-valued, so
    /// it cannot be `Eq`; and an undo-control label wants *which page
    /// resized*, not the four numbers — the numbers are in the
    /// `MediaBoxChange` the verb already returned.
    SetMediaBox {
        /// 0-based page index, into `EditSession::pages`' document-order
        /// list.
        page_index: usize,
    },
    /// An existing annotation's style was changed in place — its colour,
    /// interior, width, opacity or line endings — keeping its object
    /// identity (`Pass` for `pdfcer-gui`'s Format tab).
    ///
    /// Distinct from [`Self::AddAnnotation`] because undo means something
    /// different: undoing an add removes the annotation, undoing a style
    /// change puts the previous style back on an annotation that stays.
    SetMarkupStyle,
    /// One vertex of an existing markup annotation was moved, inserted or
    /// removed, and its appearance re-baked from the new geometry
    /// (`Pass 255.0`, `pdfcer-gui` request 2026-09-05).
    ///
    /// Distinct from [`Self::SetMarkupStyle`] for the Undo label's sake:
    /// "Undo reshape" and "Undo restyle" are different promises to the
    /// operator even though both rewrite the same two objects. Distinct
    /// from [`Self::EditDimensionVertex`] because that one re-measures a
    /// ce dimension and this one never touches a `/Measure`.
    ReshapeAnnotation {
        /// Which of the three vertex operations it was.
        edit: VertexEditKind,
    },
    /// A text markup's `/QuadPoints` were replaced and its appearance
    /// re-baked by `EditSession::respan_text_markup` (pdfcer-gui request
    /// G152).
    RespanTextMarkup,
    /// `EditSession::set_link_target`.
    SetLinkTarget,
    /// `EditSession::set_link_border`.
    SetLinkBorder,
    /// A placed image's pixels were replaced by `EditSession::replace_image`
    /// (pdfcer-gui request G156).
    ReplaceImage,
    /// A placed image was straightened by `EditSession::deskew_image`
    /// (pdfcer-gui request G165).
    DeskewImage,
    /// A placed image's samples were enlarged by
    /// `EditSession::upscale_image` (pdfcer-gui request G198).
    UpscaleImage,
    /// One `/Ink` stroke, or one point inside one stroke, was edited and the
    /// annotation's appearance re-baked from the new `/InkList`
    /// (`Pass 278.0`, `pdfcer-gui` request 2026-09-08).
    ///
    /// Distinct from [`Self::ReshapeAnnotation`] because an `/InkList` is a
    /// list **of** lists: an undo label that said "reshape" without saying
    /// which stroke would be describing a different gesture from the one the
    /// operator made.
    ReshapeInk {
        /// Which of the six ink operations it was.
        edit: InkEditKind,
        /// Which stroke of the `/InkList` it touched.
        stroke: usize,
    },
    /// A signature field with its (still zero-filled) signature dictionary
    /// was staged by `EditSession::sign` (`Pass 10.9`). The command exists
    /// so the session's history stays truthful about the objects it holds;
    /// the SIGNED bytes are what `sign` returns, and a session that keeps
    /// editing after a sign should be re-opened on them (see the verb).
    AddSignatureField,
    /// Several pages were given the same `/MediaBox` in one operation.
    ///
    /// Carries only a count, for the reason [`Self::ReorderPages`] does:
    /// §11.3 makes one gesture one undo entry however many pages moved,
    /// and a control labelling Undo needs a magnitude, not a list.
    SetMediaBoxes {
        /// How many page objects the one operation actually rewrote —
        /// pages that already had the requested size are not counted,
        /// because nothing was written for them.
        count: usize,
    },
    /// Pages' `/CropBox` was set or reset in one operation
    /// (`EditSession::set_crop_boxes`).
    SetCropBoxes {
        /// How many page objects were rewritten.
        count: usize,
    },
    /// Pages' crop, bleed, trim or art boxes were set or reset in one
    /// operation (`EditSession::set_page_boxes`).
    SetPageBoxes {
        /// How many page objects were rewritten.
        count: usize,
    },
    /// Pages were resized with their crop boxes following
    /// (`EditSession::resize_pages`).
    ResizePages {
        /// How many page objects were rewritten.
        count: usize,
    },
    /// Pages' content was scaled to a new sheet size in one operation
    /// (`EditSession::scale_pages`).
    ScalePages {
        /// How many pages the one operation scaled.
        count: usize,
    },
    /// Pages were removed from the document (Pass 3.2).
    DeletePages {
        /// How many pages the one operation removed.
        count: usize,
    },
    /// Pages from another document were inserted into this one.
    ///
    /// Carries a count for the same reason [`Self::ReorderPages`] does: a
    /// front end labelling the Undo control needs a magnitude, and the
    /// insertion is **one** undo entry however many pages arrived.
    InsertPages {
        /// How many pages the one operation added.
        count: usize,
    },
    /// The document's page order changed (Pass 3.2).
    ///
    /// Carries only a count, because §11.3 makes a reorder **one**
    /// undo entry however many pages moved (*"reordering 50 pages in one
    /// drag operation"* is its named example) and a front end labelling
    /// the Undo control needs a magnitude, not a permutation.
    ReorderPages {
        /// How many pages ended up somewhere different.
        count: usize,
    },
    /// A page range's labels were set
    /// (`EditSession::set_page_labels`).
    SetPageLabels {
        /// How many ranges the document's label tree holds afterwards.
        ranges: usize,
    },
    /// The document's page labels were removed
    /// (`EditSession::clear_page_labels`).
    ClearPageLabels,
    /// One page's `/Annots` array was put in a new order
    /// (`EditSession::reorder_annotations`).
    ///
    /// Carries a count for the same reason [`Self::ReorderPages`] does: a
    /// drag that rearranges a whole tab order is **one** undo entry, and
    /// the Undo control wants a magnitude, not the permutation.
    ReorderAnnotations {
        /// How many annotations ended up at a different index.
        count: usize,
    },
    /// One page's `/Tabs` entry was written or removed
    /// (`EditSession::set_page_tabs`).
    SetPageTabs,
    /// Several pages were rotated in one operation (Pass 3.2).
    RotatePages {
        /// How many pages the one operation turned.
        count: usize,
        /// The turn that was applied, in degrees, signed.
        delta: i32,
    },
    /// A geometric-markup annotation was authored onto a page (Pass 6.1).
    /// One gesture — one annotation — is one undo entry (§11.3, R49): the
    /// created appearance stream, the created annotation dictionary, and
    /// the page's `/Annots` patch all undo together.
    AddAnnotation {
        /// Which markup subtype was added, for an undo-control label.
        kind: AnnotKind,
    },
    /// A file was embedded into the document as an attachment
    /// (ISO 32000-1 §7.11.4, route 2 — the `/EmbeddedFiles` name tree).
    ///
    /// One attachment is one undo entry: the embedded-file stream, the file
    /// specification dictionary, and the catalog's name-tree patch all undo
    /// together, exactly as [`CommandKind::AddAnnotation`]'s three writes do.
    ///
    /// Carries NO payload, deliberately. The attachment's name would make a
    /// better undo label, but [`CommandKind`] is `Copy` and a `String` field
    /// would remove that from every variant in the enum — a real cost paid
    /// across the whole command log to improve one label. If a label ever
    /// needs the name, the right move is an interned id, not `String`.
    AttachFile,
    /// A document-level attachment was removed: the name-tree entry, the file
    /// specification and the embedded stream, as ONE undo entry.
    DetachFile,
    /// A NEW form field was authored onto a page: the merged field/widget
    /// dictionary, its baked `/AP`, the page's `/Annots` patch and the
    /// `/AcroForm` `/Fields` registration, all as ONE undo entry.
    ///
    /// Additive (R46): no existing content stream or object is rewritten.
    /// Carries no payload: `CommandKind` is `Copy`, and a `String` name
    /// would force that off for the sake of an undo LABEL — a bad trade,
    /// since the label can be generic while `Copy` is relied on throughout.
    AddFormField,
    /// A COPIED form field was planted onto a page (`Pass 167.0`) — the field
    /// half, its widgets, the `/Annots` patch, the `/AcroForm` registration
    /// and any `/DR` font the clip carried, all as ONE undo entry.
    ///
    /// Distinct from [`Self::AddFormField`] on purpose, even though both add
    /// a field: an undo control that says *"paste field"* tells the operator
    /// which of their two gestures is about to be reversed, and a paste is
    /// the gesture most likely to be repeated several times before anybody
    /// looks at the undo stack.
    PasteFormField,
    /// A selection was CUT -- copied to the clipboard and removed -- as ONE
    /// undo entry, however many objects and annotations it held
    /// (`Pass 168.0`).
    ///
    /// Distinct from a plain delete so an undo control can say *"undo cut"*.
    /// The distinction is not cosmetic: undoing a cut restores the page and
    /// leaves the clipboard holding what was cut, which is a different
    /// promise from undoing a delete, and an operator who reads "undo delete"
    /// after pressing cut has been told the wrong thing about their
    /// clipboard.
    CutSelection,
    /// A bookmark subtree was PASTED into the outline (`Pass 172.0`) — every
    /// item, its colour and style patches, and its open state, as ONE undo
    /// entry.
    PasteOutlineItem,
    /// A form field, or ONE of its widgets, was deleted (decision 020
    /// §3.6.3): the widget(s) un-listed from their pages' `/Annots`, the
    /// field's `/Kids` or `/AcroForm /Fields` registration patched, any
    /// grouping node the removal emptied pruned, and — when the deleted
    /// widget held the field's value — `/V` and the survivors' `/AS` cleared
    /// to `/Off`, all as ONE undo entry.
    ///
    /// SUBTRACTIVE, and therefore the deliberate counterpart to
    /// [`Self::AddFormField`]'s R46 additivity: this is one of the few
    /// commands that removes objects rather than appending. Everything it
    /// touches goes in one entry for the same reason creation does — a field
    /// registered but not annotated, or annotated but not registered, is a
    /// document no undo can repair.
    ///
    /// Carries no payload, matching `AddFormField`: `CommandKind` is `Copy`.
    DeleteFormField,
    /// A field's partial name `/T` was changed (decision 020's F6).
    ///
    /// Exactly one dictionary is written, however many fields the operator
    /// sees renamed: §12.7.3.2 derives every descendant's fully-qualified
    /// name from this node's, so the subtree follows without being touched.
    /// One undo entry restores the whole apparent rename for the same reason.
    RenameFormField,
    /// One widget annotation's `/Rect` was translated (§12.5.2).
    ///
    /// Exactly one dictionary is written and **no appearance is
    /// regenerated**, because none needs to be: §12.5.5 step b derives its
    /// matrix **A** from the appearance box's corners and the `/Rect`
    /// corners, so translating `/Rect` without changing its extent makes
    /// **A** a pure translation and the existing artwork moves with it,
    /// unscaled. A regeneration here would rewrite a stream to produce
    /// bytes the placement algorithm already produces for free.
    MoveWidget,
    /// A radio button changed group — `EditSession::move_widget_to_field`.
    MoveWidgetToField,
    /// A markup, link, redaction-mark, stamp or note annotation was
    /// TRANSLATED (`Pass 149.0`) — `EditSession::move_annotation`.
    ///
    /// Distinct from [`Self::MoveWidget`] although the `/Rect` arithmetic is
    /// identical, because this one also translates the annotation's
    /// **geometry keys** (`/L`, `/Vertices`, `/InkList`, `/QuadPoints`,
    /// `/CL`). Those hold absolute page coordinates and are what any OTHER
    /// tool regenerates an appearance from — so a move that touched only
    /// `/Rect` would render in the new place and be reconstructed in the old
    /// one. A widget has no such keys, which is why its variant does less and
    /// is correct in doing so.
    ///
    /// One undo entry: the `/Rect` and every geometry key are one object's
    /// worth of state, and restoring half of them would leave the annotation
    /// describing two different positions at once.
    MoveAnnotation,
    /// `EditSession::resize_annotation` scaled an annotation's `/Rect`,
    /// its geometry keys, and — where the options asked and pdfcer could
    /// author the subtype — its `/BS` `/W`, `/RD` and appearance stream.
    ResizeAnnotation,
    /// `EditSession::set_markup_note` or
    /// `EditSession::clear_markup_note` changed an annotation's
    /// `/Contents`, `/T` or `/M`.
    ///
    /// Distinct from [`Self::SetMarkupStyle`] because the two are different
    /// operator acts and bundling them would make one undo entry out of two.
    /// `pdfcer-gui` argued this and declined to have `note` added to
    /// `MarkupStyle`: that type is about how a thing LOOKS and its fields are
    /// `StyleEdit<T>`, while `/Contents` is content.
    ///
    /// Distinct from [`Self::AddAnnotation`] for the reason that variant
    /// already records: undoing an add removes the annotation; undoing a note
    /// change restores the previous words on an annotation that stays.
    SetMarkupNote,
    /// `EditSession::set_annotation_open` wrote `/Open` on an annotation
    /// and/or its `/Popup` companion.
    ///
    /// Its own variant rather than folded into [`Self::SetMarkupNote`]
    /// because the two undo to different things: undoing a note change
    /// restores words, undoing this restores a window state, and a shell
    /// that labels its undo stack would otherwise tell the operator the
    /// wrong one.
    SetAnnotationOpen,
    /// `EditSession::set_annotation_flags` rewrote an annotation's `/F`
    /// display flags (Table 165).
    ///
    /// Its own variant for `SetAnnotationOpen`'s reason: undoing this
    /// restores VISIBILITY, and a shell labelling its undo stack must not
    /// call that "note" or "window state".
    SetAnnotationFlags,
    /// `EditSession::set_3d_poster` replaced a `/3D` annotation's
    /// `/AP /N` poster.
    SetThreeDPoster,
    /// `EditSession::set_3d_views` rewrote a 3D stream's `/VA` and `/DV`
    /// and its annotation's `/3DV`.
    SetThreeDViews,
    /// `EditSession::set_text_annot_style` changed a text-bearing
    /// annotation's icon or colour and re-baked its appearance.
    SetTextAnnotStyle,
    /// `EditSession::set_annot_opacity` set or removed an annotation's
    /// `/CA`.
    SetAnnotOpacity,
    /// `EditSession::set_marker_style` recoloured a caret, attachment,
    /// sound or screen annotation and re-baked its icon.
    SetMarkerStyle,
    /// `EditSession::add_review_state` stamped `/State` + `/StateModel`
    /// onto the state annotation it had just authored.
    AddReviewState,
    /// `EditSession::rotate_annotation` turned an annotation about a point:
    /// its geometry keys, its appearance `/Matrix`, and the `/Rect` that
    /// bounds the result.
    RotateAnnotation,
    /// `EditSession::dimensions_mut().rotate_dimension` turned a ce dimension about a point.
    ///
    /// Distinct from [`Self::MoveDimension`] because a rotation can relax an
    /// axis constraint and a translation never can.
    RotateDimension,
    /// An existing field's **field-scope** properties were changed
    /// (`Pass 134.0`) — `/Ff` flags, `/MaxLen`, `/TU`, `/Opt`.
    ///
    /// ONE undo entry for the whole set, however many properties the
    /// operator touched. That is not a convenience: several of these
    /// properties are gated against each other by the standard (Table 228's
    /// comb precondition, Table 230's `Edit`-needs-`Combo`), so a per-property
    /// undo could step BACKWARDS through a state the file may not be in.
    EditFormField,
    /// One widget annotation's **widget-scope** properties were changed
    /// (`Pass 134.0`) — `/Rect`, `/BS`, `/F`, `/MK` `/CA`.
    ///
    /// Distinct from [`Self::MoveWidget`] because a `/Rect` change here may
    /// alter the EXTENT, which §12.5.5 would scale the existing appearance
    /// to; the appearance is rebuilt in the same command so that undo
    /// restores geometry and artwork together.
    EditWidget,
    /// A text or choice field's value was set and its appearance
    /// regenerated (Pass 7, §12.7.3.3). One fill — the field's `/V` and
    /// every widget's `/AP` — is one undo entry.
    FillTextField,
    /// `EditSession::fill_xfa_field` rewrote one data value in an XFA
    /// form's `datasets` packet.
    FillXfaField,
    /// `EditSession::materialize_xfa` replaced a dynamic XFA form's
    /// placeholder pages with `pages` computed pages.
    MaterializeXfa {
        /// Pages written.
        pages: usize,
    },
    /// `EditSession::reset_form` — §12.7.5.3.
    ResetForm,
    /// `EditSession::remove_metadata` removed metadata items, with the
    /// verbs it ran folded in.
    RemoveMetadata,
    /// `EditSession::alias_ink` renamed a colorant.
    AliasInk,
    /// `EditSession::spot_to_process` converted spot inks to process.
    SpotToProcess,
    /// `EditSession::convert_colours` converted colours to a destination
    /// profile.
    ConvertColours,
    /// `EditSession::convert_to_pdfx` converted the document to a PDF/X
    /// level and wrote its claim, with the verbs it ran folded in.
    ConvertToPdfx,
    /// `EditSession::convert_to_pdfa` converted the document to a PDF/A
    /// level and wrote its claim, with the verbs it ran folded in.
    ConvertToPdfa,
    /// `EditSession::purge_password_values` — §12.7.4.3 Table 228 bit 14.
    PurgePasswordValues,
    /// `EditSession::promote_inline_dr_fonts` moved inline `/AcroForm /DR
    /// /Font` entries into indirect objects.
    PromoteInlineDrFonts,
    /// `EditSession::add_validation_material` wrote certificates, CRLs or
    /// OCSP responses into the catalog's `/DSS` (PAdES B-LT, `Pass 10.18`).
    AddValidationMaterial,
    /// A push button's `/A` action was set, replaced or removed
    /// (`Pass 182.0`). ONE undoable command. See
    /// `EditSession::set_button_action`.
    SetButtonAction {
        /// `true` when the action was REMOVED, leaving the button inert.
        removed: bool,
    },
    /// A field's `/AA` format, validate or calculate script was set or
    /// cleared (`Pass 308.6`). ONE undoable command, `/CO` included. See
    /// `EditSession::set_field_format`.
    SetFieldScript {
        /// Which `/AA` key, as a stable token.
        trigger: &'static str,
        /// `true` when the entry was REMOVED rather than written.
        removed: bool,
    },
    /// A check-box or radio-button field's state was selected (Pass 7,
    /// §12.7.4.2.3): the field's `/V` and the widgets' `/AS` set together,
    /// with no appearance regeneration (state selection, not generation).
    SetButtonState,
    /// A choice (list/combo) field's selection was set (Pass 7.1,
    /// §12.7.4.4): the field's `/V` (a string, or an array under
    /// `MultiSelect`), its `/I` selected-index array, and every widget's
    /// `/AP` regenerated to show the selected display value(s).
    SetChoiceValue,
    /// All widget appearances that needed regeneration were rebuilt and
    /// `/NeedAppearances` cleared (Pass 7.1, R51). One save-side operation,
    /// one undo entry.
    RegenerateAppearances {
        /// How many widget appearances were regenerated.
        count: usize,
    },
    /// Markup annotations with no `/AP` were given one drawn from their own
    /// keys (`EditSession::bake_missing_appearances`). One undo entry.
    BakeAppearances {
        /// How many annotations gained an `/AP`.
        count: usize,
    },
    /// Form fields were flattened — their appearances burned into page
    /// content and the fields removed from `/AcroForm` and `/Annots`
    /// (Pass 7.1, R48). Destructive; one undo entry.
    FlattenFields {
        /// How many fields were flattened.
        count: usize,
    },
    /// Annotations were burned into a page's content and removed
    /// (`EditSession::flatten_annotations`). Destructive; one undo entry.
    FlattenAnnotations {
        /// How many annotations were flattened.
        count: usize,
    },
    /// Transparency was flattened on pages
    /// (`EditSession::flatten_transparency`). One undo entry.
    FlattenTransparency {
        /// How many pages were rewritten.
        pages: usize,
    },
    /// One `/Redact` **mark** was removed from a page before it was ever
    /// applied (Pass 8.1 review surface, R52).
    ///
    /// Deliberately its own kind rather than a generic "delete annotation":
    /// the operator-facing meaning is *"I decided not to redact that after
    /// all"*, and an Undo control that says so is a different sentence from
    /// one that says "delete annotation". It is also the narrowest possible
    /// command — `EditSession::delete_redaction_mark` refuses any
    /// annotation that is not a `/Redact` — so this kind cannot be
    /// repurposed later into a general annotation delete without the
    /// compiler pointing at every reader.
    ///
    /// **Removing a mark removes nothing from the document's content.** The
    /// mark was never applied; the covered content was always still there.
    /// This command is the *reverse of marking*, not a reverse of redacting
    /// (which has none — see `crate::redact::apply_redactions`).
    DeleteRedactionMark,
    /// A general annotation was DELETED (`Pass 38.5`): its `/Annots`
    /// reference, its dictionary, any unshared appearance streams, and its
    /// `/Popup` companion, together as ONE undoable command — plus the
    /// `/IRT` patches on any reply or group subordinate that referenced
    /// it. See `EditSession::delete_annotation`.
    ///
    /// **Distinct from [`Self::DeleteRedactionMark`] and
    /// [`Self::DeleteDimension`] on purpose, and the general verb ROUTES to
    /// those rather than absorbing them.** That earlier kind's own doc
    /// comment made the requirement explicit — it *"cannot be repurposed
    /// later into a general annotation delete without the compiler pointing
    /// at every reader"* — because the operator-facing sentence differs:
    /// *"Undo delete redaction mark"* means "I changed my mind about
    /// redacting", which is not what *"Undo delete annotation"* says. The
    /// routing preserves both sentences instead of flattening them into
    /// one.
    DeleteAnnotation,
    /// One in-place page-text REPLACE edit (Pass 14.3 §0.2): the page's
    /// content stream object (+ any collapsed extra content streams) was
    /// rewritten by the 14.1 advance-preserving surgery, recorded as ONE
    /// undo-able command so the GUI's per-keystroke-accepted edits undo one
    /// at a time exactly like every other mutation. The mutation lands on the
    /// session's in-memory content object (staged bytes + `state` overlay),
    /// NOT as pre-saved bytes — see
    /// `EditSession::edit_text`. The verbatim disclosure/report is returned
    /// by that method, not carried on the command (a front end labels its
    /// Undo control from this kind alone).
    EditText,
    /// One in-place page-text FORMAT edit (size / fill-colour model / font
    /// family; Pass 14.3 §0.2), recorded as ONE undo-able command by the same
    /// session-integrated 14.2 surgery. See `EditSession::format_text`.
    FormatText,
    /// One within-block reflow (Pass 15.1): a recognized paragraph was
    /// re-wrapped to a new width/alignment/leading and its own
    /// content-stream object re-emitted at the new per-line origins/breaks
    /// (justified lines via `TJ` slack), recorded as ONE undo-able command so
    /// the operator's accepted re-wrap undoes atomically exactly like every
    /// other mutation (decision 015 §3.4, R75). Undo restores the
    /// byte-identical pre-reflow stream. The line-count magnitudes label a
    /// front end's Undo control; the verbatim disclosure/report is returned by
    /// `EditSession::reflow_block`, not carried on the command.
    ReflowBlock {
        /// Line count before the re-wrap.
        lines_before: usize,
        /// Line count after the re-wrap.
        lines_after: usize,
    },
    /// One block-text replacement (`EditSession::edit_block_text`): a
    /// block's text objects replaced by the new text, re-wrapped. Undo
    /// restores the byte-identical content stream and font objects.
    EditBlockText {
        /// Line count before the edit.
        lines_before: usize,
        /// Line count after the edit.
        lines_after: usize,
    },
    /// One recognised-block edit
    /// (`EditSession::edit_recognised_block_text`): the changed words of an
    /// OCR layer's paragraph rewritten in place. Undo restores the
    /// byte-identical content stream and font objects.
    EditRecognisedText {
        /// Old words replaced or removed.
        words_changed: usize,
    },
    /// One add-new-text operation (Pass 16.0 / FF-D): a fresh `BT…ET` run was
    /// synthesized at operator coordinates and APPENDED as a new content stream
    /// in the page `/Contents` array (§7.7.3.3), leaving every original content
    /// stream byte-identical, with one new Standard-14 font dict added to the
    /// page `/Resources` `/Font` (no embedding, R79). Recorded as ONE undo-able
    /// command so the operator's placed run undoes atomically exactly like
    /// every other mutation (decision 016 §3.5, R78); undo removes the two
    /// created objects and restores the byte-identical original page dict. It
    /// is page-content surgery, NEVER a FreeText annotation (R78) — see
    /// `EditSession::add_text`. The verbatim disclosure/report (font
    /// provenance, tagged-untagged, inheritance-safe resources) is returned by
    /// that method, not carried on the command.
    AddText,
    /// One Bates numbering run (`EditSession::stamp_bates`): a shared
    /// font and `q` stream plus one label stream per stamped page.
    StampBates,
    /// One Bates removal (`EditSession::remove_bates`): the stamped pages'
    /// `/Contents` and `/Resources` restored without the labels.
    RemoveBates,
    /// One header or footer (`EditSession::stamp_running_text`): a shared
    /// font and `q` stream plus one line stream per stamped page.
    StampRunningText,
    /// One printer's-marks pass (`EditSession::add_printer_marks`): a
    /// shared font and colour space, then per page new boxes and a clip and
    /// marks stream around the untouched content.
    AddPrinterMarks,
    /// One clear of a printed copy's pages
    /// (`EditSession::clear_page_content`): every page's `/Contents`
    /// removed and the rejected annotations unlinked from `/Annots`.
    ClearPageContent,
    /// One plain-text IMPORT: `pages` blank pages were created and the text was
    /// poured into them, all as ONE undo entry
    /// (`EditSession::place_text`).
    ///
    /// The whole point of the variant is the fold. An import is `1 + N`
    /// commands underneath — one [`Self::InsertPages`] and one
    /// [`Self::AddText`] per non-blank page — and a shell that surfaced those
    /// would make `Ctrl+Z` peel an eleven-page import apart one page at a time
    /// while the operator watched. `coalesce_last` relabels the group with
    /// this, so an undo control reads *"undo import text"* and one press
    /// removes the whole thing.
    ///
    /// Carries the page count because that is the one number an undo label
    /// wants (*"undo import of 11 pages"*); everything else the import decided
    /// is in the
    /// `PlaceTextReport` the method
    /// returns, not on the command.
    PlaceText {
        /// How many pages the import created.
        pages: usize,
    },
    /// An invisible OCR text layer (ISO 32000-1 §9.3.6 Table 106 rendering
    /// mode 3) was written onto one **or more** pages by
    /// `EditSession::add_ocr_layer`: a content stream and a Standard-14 font
    /// per page, plus each page's rewritten dictionary.
    ///
    /// **One command for the whole run, however many pages.** Recognising
    /// forty pages and then pressing undo forty times is not a feature, so the
    /// verb accumulates every page's writes and commits once. Undo removes
    /// every created object and restores every page dictionary
    /// byte-identically.
    AddOcrLayer,
    /// One OCR layer pdfcer wrote was taken off its page by
    /// `EditSession::remove_ocr_layer`: the page dictionary rewritten, the
    /// layer's stream and font freed where nothing else references them.
    RemoveOcrLayer,
    /// A shared form XObject was cloned and **this page's** reference(s)
    /// re-pointed at the copy, by `EditSession::unshare_form` — the
    /// "option" half of decision 076's edit-in-place default.
    ///
    /// Two objects change: the new copy, and the page dictionary (whose
    /// `/Resources` and `/XObject` are privatised in the same write if either
    /// was inherited or shared). Undo removes the copy and restores the page
    /// dictionary byte-identically, so the page goes back to sharing.
    UnshareForm,
    /// A dimension was authored onto a page: its annotation
    /// (`pdfcer_dimension::annot_form`) + its baked `/AP`, its group's `/OCG`
    /// (allocated on first use) registered in the catalog `/OCProperties`,
    /// and the authoritative `/PieceInfo` sidecar updated — all ONE undo
    /// entry (decision 011 §2.4, §12.9 / §8.11 / §14.5).
    AddDimension,
    /// A ce dimension was MOVED (Pass 25.5): its stored geometry was
    /// translated and its annotation + baked `/AP` regenerated from it. ONE
    /// undoable command. See `EditSession::dimensions_mut().move_dimension`.
    MoveDimension,
    /// A ce dimension's VERTEX was moved, inserted or removed (`Pass 107.0`),
    /// and its annotation + baked `/AP` were regenerated from the new
    /// geometry. ONE undoable command per edit, so a corner drag is one
    /// Ctrl+Z.
    ///
    /// The **first** ce-dimension command that changes what a ce dimension
    /// MEASURES. [`Self::MoveDimension`] is a rigid motion and
    /// [`Self::PlaceDimension`] writes only fields the value function does not
    /// read; both are value-preserving by construction. This one is not, and
    /// deliberately so — see `EditSession::dimensions_mut().move_dimension_vertex`.
    ///
    /// The edit is carried rather than flattened so an undo stack can say
    /// which of the three it would revert.
    EditDimensionVertex {
        /// Which of the three edits this entry performed.
        ///
        /// The fieldless [`VertexEditKind`] rather than the whole
        /// `VertexEdit`, because [`CommandKind`] is `Eq` and a `VertexEdit`
        /// carries `f64` displacements. That is a constraint rather than a
        /// preference, but the narrower type is the right one anyway: an undo
        /// stack wants to say *which operation would be reverted*, and the
        /// delta is neither displayable nor meaningful without the geometry it
        /// applied to.
        edit: VertexEditKind,
        /// The vertex index the edit named.
        index: usize,
    },
    /// A ce dimension was PLACED (Pass 27.1): its standoff and/or its text
    /// position along the dimension line changed, and its appearance was
    /// regenerated. What it MEASURES is untouched — this writes only fields the
    /// value function does not read. ONE undoable command. See
    /// `EditSession::dimensions_mut().place_dimension`.
    PlaceDimension,
    /// One end's extension-line gap on a linear ce dimension was set or
    /// cleared (`Pass 369.0`) and its appearance regenerated. What it
    /// measures is untouched. See `EditSession::dimensions_mut().set_dimension_extension_gap`.
    SetDimensionExtensionGap {
        /// Which end.
        end: DimensionEnd,
        /// `true` ⇒ the gap was cleared back to the standard's.
        cleared: bool,
    },
    /// A ce dimension's radius-versus-diameter DISPLAY changed (Pass 34.2):
    /// the label now reports `2r` where it reported `r`, or the reverse, and
    /// the baked `/AP` was regenerated to say so. ONE undoable command.
    ///
    /// The fitted circle itself — centre, radius, fit residual — is untouched.
    /// This is a display property layered over immutable measured geometry,
    /// exactly like [`Self::SetGroupScale`]'s number format is, which is why
    /// changing it can never change what the ce dimension measures. See
    /// `EditSession::dimensions_mut().set_dimension_display`.
    SetDimensionDisplay {
        /// The resulting display: `true` ⇒ diameter, `false` ⇒ radius.
        show_diameter: bool,
    },
    /// A radius/diameter ce dimension's circle shown or hidden, and its
    /// `/AP` regenerated. ONE undoable command. See
    /// `EditSession::dimensions_mut().set_circular_circle_shown`.
    SetCircularCircleShown {
        /// The resulting state: `true` ⇒ the circle is drawn.
        shown: bool,
    },
    /// A ce dimension's centre mark set, replaced or cleared, and its `/AP`
    /// (and a standalone mark's `/InkList`) regenerated. ONE undoable
    /// command. See `EditSession::dimensions_mut().set_centre_mark`.
    SetCentreMark {
        /// Whether a mark is present afterwards.
        present: bool,
    },
    /// A ce dimension's point anchored to another ce dimension, or its
    /// anchor cleared, and its `/AP` regenerated. ONE undoable command. See
    /// `EditSession::dimensions_mut().set_dimension_anchor`.
    SetDimensionAnchor {
        /// Whether an anchor is set afterwards.
        attached: bool,
    },
    /// A closed perimeter ce dimension switched between reporting its
    /// perimeter and its enclosed area, and its `/AP`, `/Contents` and
    /// `/Measure` were regenerated. ONE undoable command. See
    /// `EditSession::dimensions_mut().set_dimension_area`.
    SetDimensionArea {
        /// The resulting reading: `true` ⇒ area, `false` ⇒ perimeter.
        area: bool,
    },
    /// A ce dimension GROUP's drafting standard changed (Pass 27.2) and every
    /// wired member was regenerated to it. ONE undoable command. See
    /// `EditSession::dimensions_mut().set_group_standard`.
    SetGroupStandard {
        /// How many members were regenerated.
        members: usize,
    },
    /// A ce dimension GROUP's **style defaults** changed (Pass 69.0) and every
    /// wired member that does not override the changed properties was
    /// regenerated. ONE undoable command. See `EditSession::dimensions_mut().set_group_style`.
    ///
    /// `members` counts what was REGENERATED, which is every wired member —
    /// not every member the change was VISIBLE on. Those differ whenever a
    /// member overrides the property that moved, and the count deliberately
    /// reports the cheaper, honest number: a regeneration that produced
    /// identical bytes still happened. A surface that wants to tell the
    /// operator how many ce dimensions actually MOVED must ask
    /// `crate::dimension::style_provenance` per member, because only that
    /// distinguishes "followed the group" from "overrode it".
    SetGroupStyle {
        /// How many wired members were regenerated.
        members: usize,
    },
    /// ONE ce dimension's **style overrides** changed (Pass 69.0): its own
    /// appearance/format overrides were replaced wholesale and its baked `/AP`
    /// regenerated. ONE undoable command. See
    /// `EditSession::dimensions_mut().set_dimension_style`.
    SetDimensionStyle {
        /// How many properties the ce dimension overrides AFTER the change
        /// (`0` ⇒ it now inherits everything from its group again).
        overrides: usize,
    },
    /// A form-field **widget was rotated** (`Pass 177.0`): its `/MK /R` was
    /// written and, where pdfcer authored the appearance, the `/AP` was redrawn
    /// in the rotated frame. ONE undoable command.
    ///
    /// `/Rect` does not move — a rotated field turns its CONTENT inside the
    /// box the operator placed. See `EditSession::rotate_widget`.
    RotateWidget {
        /// The rotation stored, counterclockwise, reduced into `[0, 360)`.
        degrees: i64,
    },
    /// A form-field widget was **turned to a free angle**: its appearance
    /// streams' `/Matrix` and its `/Rect` were rewritten. ONE undoable
    /// command. See `EditSession::turn_widget`.
    TurnWidget,
    /// ONE ce dimension's **text override** was set, replaced or cleared
    /// (`Pass 175.0`, decision 097) and its baked `/AP` regenerated. ONE
    /// undoable command. See `EditSession::dimensions_mut().set_dimension_label`.
    ///
    /// The measured geometry is untouched in every direction: setting an
    /// override shadows the measurement, clearing one reveals it again with no
    /// re-measurement. That is why `overridden` is the whole payload — there
    /// is no measurement change to report, by construction.
    SetDimensionLabel {
        /// `true` ⇒ the ce dimension now prints an override; `false` ⇒ it now
        /// prints its measurement again.
        overridden: bool,
    },
    /// A ce dimension was DELETED (Pass 25.6): its `/Annots` reference, its
    /// annotation dictionary, its `/AP` stream and its sidecar record were all
    /// removed together. ONE undoable command. See
    /// `EditSession::dimensions_mut().delete_dimension`.
    DeleteDimension,
    /// A dimension group's scale/units/format changed and every wired
    /// member's baked `/AP` label was regenerated (Pass 12.M2, the Pass 7.1
    /// regenerate pattern) — ONE undo entry however many members updated.
    /// A dimension group was renamed. Metadata only — no appearance is
    /// regenerated, because the name is not drawn.
    RenameDimensionGroup,
    /// A dimension group was deleted, carrying `members` reassigned
    /// dimensions with it. ONE undo entry: a half-undone group deletion
    /// would leave dimensions pointing at an id that no longer resolves.
    DeleteDimensionGroup {
        /// How many member dimensions moved to another group.
        members: usize,
    },
    /// A placed ce dimension moved to another group and was RE-MEASURED
    /// against that group's scale and format.
    SetDimensionGroup,
    SetGroupScale {
        /// How many member dimensions had their appearance regenerated.
        members: usize,
    },
    /// A dimension group's optional-content layer visibility was toggled
    /// (Pass 12.M2, §8.11 `/D` config `/OFF`) — ONE undo entry.
    ToggleDimensionLayer {
        /// The resulting default visibility.
        visible: bool,
    },
    /// A layer's properties were edited (`EditSession::set_layer_properties`,
    /// §8.11.2.1 Table 98, §8.11.4.3 Table 101) — ONE undo entry.
    SetLayerProperties {
        /// The optional content group that was edited.
        layer: ObjId,
    },
    /// A layer was created (`EditSession::add_layer`, §8.11.2) — ONE undo
    /// entry.
    AddLayer {
        /// The new optional content group.
        layer: ObjId,
    },
    /// A layer was deleted (`EditSession::delete_layer`, §8.11) — ONE undo
    /// entry covering the configuration, resources and every rewritten
    /// content stream.
    DeleteLayer {
        /// The optional content group that was deleted.
        layer: ObjId,
    },
    /// Layers were merged into another (`EditSession::merge_layers`,
    /// §8.11) — ONE undo entry covering the configuration, the resource
    /// bindings, annotations, XObjects and membership dictionaries.
    MergeLayers {
        /// The optional content group the others were merged into.
        target: ObjId,
    },
    /// Every layer was flattened into the page (`EditSession::flatten_layers`,
    /// §8.11) — ONE undo entry.
    FlattenLayers,
    /// The layer panel's arrangement was edited — a folder added, renamed or
    /// removed, or an entry moved (`EditSession::add_layer_folder` and its
    /// siblings, §8.11.4.3 Table 101 `/Order`) — ONE undo entry.
    EditLayerOrder,
    /// An annotation was put on a layer or taken off one
    /// (`EditSession::set_annotation_layer`, `/OC`, §12.5.2 Table 164) —
    /// ONE undo entry covering it and its `/Popup`.
    SetAnnotationLayer {
        /// The annotation.
        annot: ObjId,
    },
    /// Page objects were put on a layer or taken off every layer
    /// (`EditSession::set_objects_layer`, `/OC` marked content,
    /// §8.11.3.2) — ONE undo entry covering the content stream and the
    /// resource binding.
    SetObjectsLayer {
        /// The page.
        page_index: usize,
    },
    /// One vector object was **moved** (Pass 9c-min, decision 011 §2.5): all
    /// of its path-construction operands were translated by a page-space
    /// `(dx, dy)` through content-stream surgery (the R46/§5.7 named
    /// exception — the mirror of redaction). ONE undoable command; undo
    /// restores the byte-identical pre-move content stream (Pass 3.1 command
    /// log). See `EditSession::move_object`.
    MoveObject,
    /// A clipboard payload was **pasted** onto a page (`Pass 120.0`): its
    /// resources imported at fresh object numbers, its content re-bound to
    /// fresh names and appended as one new content stream. ONE undoable
    /// command however many objects arrived.
    PasteObjects,
    /// A selection of vector objects was **transformed** (`Pass 113.0`):
    /// each object's operator run was wrapped in `q <cm> … Q` so one
    /// page-space matrix scaled, rotated, sheared or moved the whole
    /// selection. ONE undoable command.
    ///
    /// **Deliberately not folded into [`Self::MoveObject`].** That variant is
    /// already overloaded for the single- and multi-object move, and a
    /// transform is a different operation by every measure a reader of the
    /// undo stack cares about: it rewrites no operand, it applies to kinds a
    /// move refuses outright, and its undo label should not say "move" when
    /// the operator rotated something.
    TransformObjects,
    /// One vector object was **deleted** (Pass 9c-min, decision 011 §2.5):
    /// its construction + painting operators were removed from the content
    /// stream (surgery, R46/§5.7). ONE undoable command; undo restores the
    /// byte-identical pre-delete content stream. See
    /// `EditSession::delete_object`.
    DeleteObject,
    /// One or more vector objects were **recoloured** (`Pass 219.0`): each
    /// object's own bytes were wrapped in `q <colour> … Q` so the change is
    /// confined to the objects the operator picked and every other byte on the
    /// page stays verbatim. See `EditSession::set_object_paint`.
    SetObjectPaint,
    /// `EditSession::set_object_stroke_style`.
    SetObjectStrokeStyle,
    /// `EditSession::fix_hairlines`.
    FixHairlines,
    /// `EditSession::set_document_language`.
    SetDocumentLanguage,
    /// `EditSession::set_display_doc_title`.
    SetDisplayDocTitle,
    /// `EditSession::mark_untagged_as_artifacts`.
    MarkUntaggedAsArtifacts,
    /// `EditSession::set_pdfua_tab_order`.
    SetPdfuaTabOrder,
    /// `EditSession::write_pdfua_identification`.
    WritePdfuaIdentification,
    /// `EditSession::fix_pdfua`.
    FixPdfua,
    /// `EditSession::apply_fixup` and `EditSession::apply_profile_fixups`.
    ApplyFixup,
    /// `EditSession::restack_objects`.
    RestackObjects,
    /// `EditSession::group_objects`.
    GroupObjects,
    /// `EditSession::ungroup_form`.
    UngroupForm,
    /// `EditSession::group_annotations`.
    GroupAnnotations,
    /// `EditSession::ungroup_annotations`.
    UngroupAnnotations,
    /// One anchor **node** of a path object was dragged (Pass 9c-min,
    /// decision 011 §2.5): exactly one coordinate pair was rewritten in an
    /// `m`/`l`/`c`/`v`/`y` operand list (surgery, R46/§5.7). ONE undoable
    /// command; undo restores the byte-identical pre-drag content stream.
    /// See `EditSession::move_node`.
    MoveNode,
    /// One Bézier **handle** (control point) of a path object was dragged
    /// (Pass 30.1): one control-point pair was rewritten, or a `v`/`y`
    /// segment re-spelled as the equivalent `c` so a control point it left
    /// implicit could hold its own value (surgery, R46/§5.7). ONE undoable
    /// command; undo restores the byte-identical pre-drag content stream.
    /// Distinct from [`CommandKind::MoveNode`] because it changes a curve's
    /// SHAPE while the on-curve node stays put — a front end labelling its
    /// Undo control from the kind alone must not call it "move point".
    /// See `EditSession::move_handle`.
    MoveHandle,
    /// ONE **subpath** of a path object was deleted (Pass 25.2): its
    /// construction operators were removed from the content stream while the
    /// object's other subpaths kept their exact bytes (surgery, R46/§5.7).
    ///
    /// A distinct kind from [`CommandKind::DeleteObject`] even though the
    /// mechanism is the same splice, because the two are different things to
    /// undo and different things to *read in a history*: "deleted a drawing
    /// view" and "deleted one line of a drawing view" must not look alike to
    /// an operator scanning what they did. See
    /// `EditSession::delete_subpath`.
    DeleteSubpath,
    /// ONE show operator was deleted out of a text object (`Pass 32.0`),
    /// leaving its siblings inside the same `BT`…`ET` byte-verbatim.
    ///
    /// Its own kind rather than a reuse of [`Self::DeleteObject`], because
    /// the operator-facing sentence differs and the difference is the whole
    /// point of the Pass: *"delete this label"* against *"delete all 237
    /// labels"*. An Undo tooltip that said "delete text object" over a
    /// one-label removal would describe the very behaviour this Pass
    /// exists to stop.
    DeleteTextRun,
    /// ONE **subpath** of a path object was moved (Pass 28.0): its
    /// construction operands were translated while the object's other
    /// subpaths kept their exact bytes. See `EditSession::move_subpath`.
    MoveSubpath,
    /// ONE show operator was moved inside a text object (`G017`): its
    /// positioning operator's operands were translated — or a `Td` inserted
    /// where there was none to translate — while every other run inside the
    /// same `BT`…`ET` kept its exact bytes and its exact place.
    ///
    /// Its own kind rather than a reuse of [`Self::MoveObject`], for the
    /// reason [`Self::DeleteTextRun`] is its own kind: *"moved one line of
    /// the title block"* and *"moved the title block"* are different things
    /// to read in a history, and on CAD output the second is what the first
    /// used to do. See `EditSession::move_text_run`.
    MoveTextRun,
    /// One `BT`…`ET` **text object was cut into several**, so each piece can
    /// be moved and styled on its own (`Pass 306.0`).
    ///
    /// Its own kind, for the reason [`Self::DeleteTextRun`] and
    /// [`Self::MoveTextRun`] are theirs: what the operator did is *structural*
    /// and reversible only as a unit. A history reading "moved text" over a
    /// gesture that turned one object into forty would describe neither the
    /// act nor what Undo will take back. See
    /// `EditSession::split_text_object`.
    SplitTextObject,
    /// Several consecutive **text runs were merged into one** show operator
    /// (`G035`). Its own kind because it removes runs: a history reading
    /// "formatted text" would not say that Undo brings them back. See
    /// `EditSession::merge_text_runs`.
    MergeTextRuns,
    /// ONE **anchor** was removed from a path object (Pass 36.1): the segment
    /// operator that produced it was excised (or, for a subpath's first
    /// anchor, its follower was promoted to the new `m`), joining its
    /// neighbours directly.
    ///
    /// A distinct kind from [`CommandKind::DeleteSubpath`] for the same reason
    /// that one is distinct from `DeleteObject`: "removed a point" and
    /// "removed a line" must not read alike in a history. The operator who
    /// pressed Delete meant exactly one of them, and before Pass 36.0 the GUI
    /// gave them the wrong one.
    DeleteNode,
    /// A node was added on a segment without changing the shape
    /// (`EditSession::insert_node`).
    InsertNode,
    /// A node's handles were reset to make it a corner, smooth or symmetric
    /// node (`EditSession::convert_node`).
    ConvertNode,
    /// A segment was turned into a line or a curve
    /// (`EditSession::convert_segment`).
    ConvertSegment,
    /// An open path was continued from one of its ends
    /// (`EditSession::extend_path`).
    ExtendPath,
    /// A closed path was opened at a node (`EditSession::open_subpath`).
    OpenSubpath,
    /// A raster image was placed on a page: the image XObject, its optional
    /// `/SMask`, the `q … cm … Do … Q` overlay stream, and the page's
    /// `/Contents` + `/Resources /XObject` patches — all ONE undo entry.
    ///
    /// One gesture, one entry, for the same reason
    /// [`Self::AddFormField`] is one: a page whose `/Resources` names an
    /// XObject its content never invokes, or whose content invokes a name
    /// its resources do not define, is a document no partial undo can
    /// repair.
    ///
    /// Additive (R46): the page's existing content streams are not
    /// re-serialized. A NEW stream is appended to the `/Contents` array
    /// (§7.8.2) and the originals stay byte-verbatim.
    AddImage,
    /// An SVG drawing was placed in a page's content as a Form XObject
    /// (`EditSession::add_svg`): the form and its resources, a new content
    /// stream appended to `/Contents`, and the page's `/Resources`, as one
    /// entry. Additive like [`Self::AddImage`].
    AddSvg,
    /// An EMF picture was placed in a page's content as a Form XObject
    /// (`EditSession::add_emf`): the form, its images, a new content
    /// stream appended to `/Contents`, and the page's `/Resources`, as one
    /// entry. Additive like [`Self::AddImage`].
    AddEmf,
    /// A page of another document was placed in a page's content as a Form
    /// XObject (`EditSession::place_page_content`): the form and its
    /// imported resources, a new content stream appended to `/Contents`, and
    /// the page's `/Resources`, as one entry. Additive like
    /// [`Self::AddImage`].
    PlacePageContent,
    /// Embedded font programs were REMOVED (`Pass 67.0` phase B): the
    /// `/FontFile*` entry struck from each descriptor, `/CIDSet` and
    /// `/CharSet` struck with it, the §9.6.4 subset tag dropped from
    /// `/BaseFont` and `/FontName` together, and the program streams freed
    /// — all as ONE undo entry. See `EditSession::unembed_fonts`.
    ///
    /// SUBTRACTIVE, and the first destructive operation pdfcer performs on a
    /// font. One entry however many fonts, for the same reason
    /// [`Self::FlattenFields`] is one: "unembed every removable font" is a
    /// single gesture, and a partial undo of it would leave a document the
    /// operator never asked for and could not describe.
    ///
    /// Carries a count so a front end can label its Undo control with the
    /// magnitude. It cannot carry names: `CommandKind` is `Copy`, and a
    /// `Vec<String>` would cost that for a label's sake.
    UnembedFonts {
        /// How many fonts lost their embedded program.
        count: usize,
    },
    /// Font programs were ADDED for fonts the document referenced but did
    /// not carry (`Pass 67.0` phase E): a `/FontFile2` or `/FontFile3`
    /// stream created and named from each `/FontDescriptor`, plus — for a
    /// standard-14 font that §9.6.2.2 let omit them — a synthesised
    /// `/FontDescriptor`, `/Widths`, `/FirstChar`, `/LastChar` and
    /// `/Encoding`, all as ONE undo entry. See
    /// `EditSession::embed_fonts`.
    ///
    /// ADDITIVE, and the constructive mirror of [`Self::UnembedFonts`]. One
    /// entry however many fonts, for the same reason: "embed every font that
    /// can be resolved" is a single gesture, and a partial undo of it would
    /// leave a document the operator never asked for.
    ///
    /// Carries a count for an Undo label's magnitude; it cannot carry names
    /// because `CommandKind` is `Copy`.
    EmbedFonts {
        /// How many fonts gained an embedded program.
        count: usize,
    },
    /// A hand-edited export was compiled back into the session
    /// (`EditSession::import_editable`).
    ImportEditable,
    /// `EditSession::apply_optimize` rewrote streams as an optimize plan
    /// chose (decision 191). One entry for the whole plan.
    Optimize {
        /// How many objects the plan rewrote.
        count: usize,
    },
    /// A comparison's marks were authored on the new document
    /// (`crate::compare::mark_changes`, `crate::compare::mark_regions`).
    /// One entry for every mark and the summary page.
    MarkComparison,
}
