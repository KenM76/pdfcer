//! Whole-annotation properties applied at author time, shared by every
//! annotation-authoring verb (ISO 32000-1 §12.5.2 Table 164).

use crate::hand_sig::HandSignatureError;
use pdfcer_annot::markup_note::{MarkupDateError, MarkupNote};
use pdfcer_fonts::textstring::encode_text_string;
use pdfcer_forms::annot_author;
use pdfcer_forms::verbs::markup_author::MarkupAuthorOptions;
use pdfcer_model::object::{Dict, Name, ObjId, Object};

/// Why [`MarkupOptions`] were refused; each variant has an `EditError` twin
/// of the same meaning.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum MarkupOptionsError {
    /// `opacity` is outside `0.0..=1.0`, `NaN` or infinite.
    #[error("markup opacity {value} is outside 0.0..=1.0")]
    OpacityOutOfRange {
        /// The refused value.
        value: f64,
    },
    /// `hand_signature` was set on an annotation route.
    #[error(transparent)]
    HandSignature(#[from] HandSignatureError),
    /// The note's timestamp is not a PDF date.
    #[error(transparent)]
    Note(#[from] MarkupDateError),
}

/// Whole-annotation properties applied **at author time** by
/// `EditSession::add_markup_with` (`Pass 81.1`).
///
/// Every field is `None` by default and
/// `EditSession::add_markup` is exactly `add_markup_with(…,
/// &MarkupOptions::default())`, so nothing that existed before this type
/// changes behaviour.
///
/// # What belongs here, and what belongs on `MarkupSpec`
///
/// `MarkupSpec` describes what the appearance **draws** — the geometry,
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
/// `EditSession::set_markup_style`, which by definition acts on an
/// annotation that already exists. Authoring a translucent highlight was
/// therefore *author opaque, then restyle* — **two undo entries**, so one
/// Ctrl+Z left an **opaque highlight** on the page: a state the operator
/// never asked for and could not have created any other way. See
/// `EditSession::add_markup_with`.
///
/// # Deliberately not `#[non_exhaustive]`
///
/// Same reasoning as `MarkupStyle`, and the same cost: this is an INPUT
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
    /// drawn content on `EditSession::add_markup_as_content`. Refused with
    /// `EditError::LayerNotFound` unless registered in `/OCProperties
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
    /// (`EditError::MarkupOpacityOutOfRange`), not clamped — unlike
    /// `MarkupStyle::opacity`, which clamps. The asymmetry is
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
    /// `MarkupStyleSupport::takes_border` rather than matching on the
    /// spec's variants, and see `EditError::StylePropertyNotApplicable`
    /// for what a *restyle* does with the same mistake.
    pub dash: Option<annot_author::BorderDash>,
    /// The signature field the drawn content is the hand signature for
    /// (`Pass 435.0`, `crate::hand_sig`). Honoured by
    /// `EditSession::add_markup_as_content` only: a hand signature is page
    /// content, so the annotation routes refuse it with
    /// [`HandSignatureError::NotPageContent`].
    pub hand_signature: Option<String>,
    /// Paint a shape as a highlighter (`Pass 695.0`): see
    /// [`pdfcer_forms::annot_author::AppearanceOptions::highlighter`]. Ignored by
    /// subtypes [`pdfcer_forms::annot_author::takes_highlighter`] rejects.
    pub highlighter: bool,
}

impl MarkupOptions {
    /// The borrowed view the authoring verbs take.
    #[must_use]
    pub fn as_author_options(&self) -> MarkupAuthorOptions<'_> {
        MarkupAuthorOptions {
            opacity: self.opacity,
            note: self.note.as_ref(),
            dash: self.dash.as_ref(),
            highlighter: self.highlighter,
        }
    }

    /// Check every option, before any guard that costs work and before any
    /// object is allocated — so a rejected value leaves the session
    /// byte-identical rather than partway through a command.
    ///
    /// # A function rather than two copies, deliberately
    ///
    /// `EditSession::add_markup_with` and
    /// `EditSession::add_text_annotation_with` both call it. Written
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
    /// [`MarkupOptionsError::OpacityOutOfRange`] when [`Self::opacity`] is
    /// outside `0.0..=1.0`, `NaN`, or infinite;
    /// [`MarkupOptionsError::HandSignature`] when [`Self::hand_signature`]
    /// is set, since these are the annotation routes' options;
    /// [`MarkupOptionsError::Note`] when the note's timestamp is malformed.
    pub fn validate(&self) -> Result<(), MarkupOptionsError> {
        if self.hand_signature.is_some() {
            return Err(HandSignatureError::NotPageContent.into());
        }
        self.validate_values()
    }

    /// [`Self::validate`] less the hand-signature refusal, for
    /// `EditSession::add_markup_as_content`, whose marking step checks the
    /// field name.
    pub fn validate_values(&self) -> Result<(), MarkupOptionsError> {
        if let Some(alpha) = self.opacity
            && (!alpha.is_finite() || !(0.0..=1.0).contains(&alpha))
        {
            return Err(MarkupOptionsError::OpacityOutOfRange { value: alpha });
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

/// Write `options`' `/CA` and its note's `/Contents`, `/T` and `/M`
/// (ISO 32000-1 Tables 164 and 170) into the annotation dictionary `annot`.
pub fn insert_markup_entries(annot: &mut Dict, options: &MarkupOptions) {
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
