//! What an operator asks for when authoring a new form field. The request types live
//! in the `author_new_*` modules, the report in `author_outcome`; this module holds the
//! small dictionary builders every creation route shares (ISO 32000-1 §12.7, §12.5.4)
//! and re-exports the whole surface under its original paths.

use pdfcer_annot::style::{BorderSpec, BorderStyle};
use pdfcer_model::object::{Dict, Name, Object};

use crate::annot_author;
use crate::forms::{self};

pub use super::author_appearance::*;
pub use super::author_choice_opts::*;
pub use super::author_new_check::*;
pub use super::author_new_choice::*;
pub use super::author_new_push::*;
pub use super::author_new_radio::*;
pub use super::author_new_text::*;
pub use super::author_outcome::*;

/// Build a `/BS` border-style dictionary (§12.5.4 Table 166), for every
/// widget-creation route (R171: one rule, one place).
///
/// `/D` is written only for a `Dashed` border carrying a dash; an absent `/D`
/// is Table 166's `[3]`, which is what the appearance draws in that case.
pub fn border_dict(border: BorderSpec, dash: Option<&annot_author::BorderDash>) -> Dict {
    let mut bs = Dict::new();
    bs.insert(
        Name::from(b"S"),
        Object::Name(Name(border.style.name().to_vec())),
    );
    bs.insert(Name::from(b"W"), Object::Real(border.width));
    if let (BorderStyle::Dashed, Some(dash)) = (border.style, dash) {
        bs.insert(Name::from(b"D"), dash_array(dash));
    }
    bs
}

/// A dash as the `/BS` `/D` array (§8.4.3.6 format, phase omitted).
pub fn dash_array(dash: &annot_author::BorderDash) -> Object {
    Object::Array(dash.pattern().iter().map(|v| Object::Real(*v)).collect())
}

/// The `/MK` colours a newly authored widget is both DESCRIBED and PAINTED
/// in. For every field type but the push button that is **nothing**, and
/// saying nothing is the point.
///
/// # One value, two consumers, and that is the whole point
///
/// `/MK` states a widget's colours and the `/AP` stream paints them, and
/// pdfcer writes both at creation. Handing the same `WidgetChrome` to the
/// dictionary and to the appearance builder is what keeps them from
/// disagreeing — the failure `Pass 308.0` found in the push button, where the
/// dictionary said DeviceRGB and the artwork drew DeviceGray for months at no
/// cost, and the cost arrived in full the moment the builder started reading
/// the dictionary.
///
/// # What `None` buys, and the phantom border it retires
///
/// A `None` component writes NO key and leaves the builder's own default
/// standing: no fill anywhere, and a black stroke for the controls that have
/// always had one (check box, radio button). Every appearance pdfcer has
/// authored is byte-identical.
///
/// It also removes a key that was a **lie**. `add_text_field` and
/// `add_choice_field` wrote `/MK` `/BC [0 0 0]` while passing the builder
/// nothing, so the dictionary claimed a black frame the `/AP` did not draw.
/// Harmless while nothing read it — and `Pass 308.0` made something read it:
/// `edit_widget` regenerates from `/MK`, so the first RESIZE of a created
/// text field would have made a frame appear out of nowhere. The honest fix
/// is to stop claiming it, not to start drawing it; *"a text field draws no box by
/// default"* is a stated invariant of [`annot_author::build_field_text_appearance`],
/// and an operator who wants a frame now has [`NewTextField::with_border_color`].
///
/// Note the shape, because `Pass 308.0` met the other half of it: **two
/// representations of one fact can disagree indefinitely at no cost, and the
/// cost arrives in full the moment a third thing derives one from the other.**
pub const fn creation_chrome() -> annot_author::WidgetChrome {
    annot_author::WidgetChrome::new(None, None)
}

/// The default chrome a newly created push button gets.
pub const fn push_button_creation_chrome() -> annot_author::WidgetChrome {
    annot_author::WidgetChrome::new(
        #[allow(clippy::cast_possible_truncation)]
        Some(forms::MkColor::Gray(
            annot_author::PUSH_BUTTON_PLATE_GRAY as f32,
        )),
        Some(forms::MkColor::Gray(0.0)),
    )
}

/// Write a widget's chrome into its `/MK` dictionary (Table 189).
///
/// Preserve-and-patch: only the two keys pdfcer models are touched, so a
/// `/CA` written beside them survives. A `None` component writes no key at
/// all — the widget states nothing, which is not the same as
/// [`forms::MkColor::None`]'s empty array.
pub fn insert_mk_chrome(mk: &mut Dict, chrome: &annot_author::WidgetChrome) {
    if let Some(bg) = chrome.background {
        mk.insert(Name::from(b"BG"), bg.to_array());
    }
    if let Some(bc) = chrome.border_color {
        mk.insert(Name::from(b"BC"), bc.to_array());
    }
}

/// Whether the operator has decided about `/TU`, the accessibility name
/// (**R105**, decision 020 §3.5.3).
///
/// # Why this is a three-state decision and not an `Option<String>`
///
/// `Option<String>` cannot distinguish *"the operator chose not to have
/// one"* from *"nobody thought about it"*, and for `/TU` those are not the
/// same situation. For form fields specifically, `/TU` — **not** the
/// structure tree — is what assistive technology actually reads: screen
/// readers announce fields through the interactive-field layer and bypass
/// the tag tree entirely. So a missing `/TU` is invisible to the sighted
/// person who created the field and load-bearing for the person who cannot
/// see the form.
///
/// That asymmetry is the whole argument for making it mandatory-or-declined
/// rather than warning about it. A warning is read by the person for whom
/// nothing is wrong.
///
/// Declining is a legitimate answer and is recorded in the operation's
/// disclosure, so *"I decided not to"* leaves a trace and *"I never
/// considered it"* cannot happen silently.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum TooltipChoice {
    /// Nobody has decided. Field creation REFUSES this
    /// (`EditError::TooltipDecisionRequired`) — it is never a silent
    /// default, which is the entire point of R105.
    #[default]
    Undecided,
    /// The operator supplied an accessibility name; it is written as `/TU`.
    Text(String),
    /// The operator explicitly declined one. No `/TU` is written, and the
    /// declination is reported in [`FieldAuthorDisclosures`].
    Declined,
}

impl TooltipChoice {
    /// The text to write as `/TU`, or `None` when declined.
    #[must_use]
    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Text(t) => Some(t),
            Self::Undecided | Self::Declined => None,
        }
    }
}
