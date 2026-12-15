//! What the annotation resize, review-state and text-annotation style verbs
//! take and report. Re-exported by `pdfcer_core::edit`.

use pdfcer_forms::annot_author::StampLabelFit;
use pdfcer_model::page_tree;

use crate::annot_outcome::AppearanceWrite;
use pdfcer_model::object::ObjId;

pub use pdfcer_forms::verbs::resize_options::ResizeOptions;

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

/// What a `resize_annotation` call did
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
    /// use pdfcer_vector::annot_review::ReviewState;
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

/// What `EditSession::add_review_state` authored.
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

/// What `EditSession::add_replace_text` authored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReplaceTextAdded {
    /// The `/Caret` — the group's primary, carrying the replacement text.
    pub caret_id: ObjId,
    /// The `/StrikeOut` over the replaced text, grouped under the caret.
    pub strike_out_id: ObjId,
}

/// What `EditSession::add_reply` authored.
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

/// What `EditSession::set_text_annot_style` did.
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
    /// `EditError::FreeTextAppearanceForeign` unless the caller set
    /// `TextAnnotStyle::redraw_as_plain`, and then this is `true`.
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
    /// under `TextAnnotStyle::redraw_as_plain`; empty otherwise.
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

/// What `EditSession::place_page_artwork` placed, and what it decided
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
