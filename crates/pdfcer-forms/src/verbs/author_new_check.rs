//! The check-box creation request.

use pdfcer_annot::style::{BorderSpec, BorderStyle, Visibility};
use pdfcer_model::page_tree;

use crate::annot_author;
use crate::forms::{self, ButtonKind, FieldType};

use super::author_spec::*;

/// A check box to be created by `EditSession::add_check_box`.
///
/// # What makes a check box structurally unlike slice 1's text field
///
/// Three things, all of them consequences of §12.7.4.2.3, and each one a
/// place where copying the text-field code would produce a field that parses
/// and does not work:
///
/// 1. **`/V` is a NAME, not a string.** A text field's value is
///    `/V (Ken Mantle)`; a check box's is `/V /Yes`. Writing a string here
///    produces a field whose value no conforming reader recognises as "on".
/// 2. **`/AP` `/N` is a sub-dictionary keyed by state**, not a stream:
///    `<< /N << /Yes 12 0 R /Off 13 0 R >> >>`. Both states exist in the
///    file at once and `/AS` selects between them.
/// 3. **The appearance is CHOSEN, never generated.** A text or choice field
///    regenerates its `/AP` from `/DA` + `/V` on every change (§12.7.3.3);
///    a button just repoints `/AS`. Nothing here goes near the variable-text
///    generator.
///
/// # The on-state name is exposed, and deliberately so
///
/// §12.7.4.2.3 says the off state *shall* be `Off` and the on state
/// *should* be `Yes` — a **should**, not a **shall**, and Acrobat treats the
/// on-state export value as independently overridable per field. It is
/// offered here because that name is the field's exported data: a form that
/// submits `Colour=Red` needs the on state named `Red`, and a creator that
/// hard-coded `Yes` could not author one. `Yes` is the default, so the
/// common case does not have to know any of this.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct NewCheckBox {
    /// 0-based page index the widget is placed on.
    pub page_index: usize,
    /// The field's partial name `/T` (§12.7.3.2).
    pub name: String,
    /// The widget's `/Rect` in default user space.
    pub rect: page_tree::Rect,
    /// The name of the ON state — `/V` and `/AS` when checked, and the
    /// value the form exports. `Off` is reserved (§12.7.4.2.3).
    pub on_state: String,
    /// Whether the box is created already ticked.
    pub checked: bool,
    /// `/TU`, the alternate (accessibility / UI) name — as an explicit
    /// DECISION, not an option (R105). Screen readers announce this in
    /// preference to `/T`, and for form fields they read it INSTEAD of the
    /// tag tree, which is why leaving it undecided is refused rather than
    /// defaulted. See [`TooltipChoice`].
    pub tooltip: TooltipChoice,
    /// `/Ff` bit 1 — the value may not be changed by the operator.
    pub read_only: bool,
    /// `/Ff` bit 2 — the field must have a value when the form is submitted.
    pub required: bool,
    /// `/BS` — the widget's border style and width (§12.5.4 Table 166).
    ///
    /// A widget property, not a field one, so every field type carries it —
    /// see `EditSession::widget_base_dict`'s note on why these live in the
    /// shared base rather than on the text field alone.
    pub border: BorderSpec,
    /// `/F` — where the widget is visible (§12.5.3 Table 165).
    pub visibility: Visibility,
    /// Which glyph the box draws when it is ON
    /// ([`crate::annot_author::CheckStyle`], `Pass 261.0`).
    ///
    /// Defaults to `CheckStyle::Check`, which is what every earlier pdfcer
    /// version drew, so an existing caller's output is unchanged.
    ///
    /// pdfcer draws the shape as vector artwork **and** records the choice in
    /// `/MK` `/CA` — see the type for why both, and why not a ZapfDingbats
    /// `Tf`.
    pub style: crate::annot_author::CheckStyle,
    /// `/MK` `/BG` and `/BC` — the colours the widget is BOTH described and
    /// PAINTED in. Defaults to [`creation_chrome`].
    ///
    /// Set with [`NewCheckBox::with_background`] and [`NewCheckBox::with_border_color`].
    pub chrome: annot_author::WidgetChrome,
}

impl NewCheckBox {
    /// Copy this type's shareable properties out of a template field.
    ///
    /// The on-state name only, read from the template's first widget. See
    /// `EditSession::field_defaults` for the exclusions — in particular
    /// `checked`, which is a *value* and does not copy.
    ///
    /// Propagates the template's widget disagreement so the caller discloses
    /// it: pdfcer picked one of several names, which is a choice the operator
    /// did not make.
    pub fn apply_defaults(&mut self, defaults: &FieldDefaults) -> DefaultsApplied {
        if defaults.field_type != Some(FieldType::Button)
            || defaults.button_kind != Some(ButtonKind::Check)
        {
            return DefaultsApplied {
                type_mismatch: true,
                on_state_ambiguous: false,
            };
        }
        let mut applied = DefaultsApplied {
            type_mismatch: false,
            on_state_ambiguous: defaults.on_state_ambiguous,
        };
        // The spec's on_state is a String and the model's is raw bytes: a
        // name that is not UTF-8 is left behind rather than lossily
        // converted, because a mangled on-state names a state the `/AP /N`
        // subdictionary does not have, and the box would never tick.
        match defaults.on_state.as_deref().map(std::str::from_utf8) {
            Some(Ok(name)) if self.on_state.is_empty() => name.clone_into(&mut self.on_state),
            Some(Err(_)) => applied.type_mismatch = true,
            _ => {}
        }
        applied
    }
    /// An unchecked box at `rect` on `page_index`, on-state `Yes`.
    #[must_use]
    pub fn new(page_index: usize, name: impl Into<String>, rect: page_tree::Rect) -> Self {
        Self {
            page_index,
            name: name.into(),
            rect,
            on_state: "Yes".to_owned(),
            style: crate::annot_author::CheckStyle::default(),
            checked: false,
            tooltip: TooltipChoice::Undecided,
            read_only: false,
            required: false,
            // Table 166 / Table 165 defaults, so a field created without
            // an opinion is byte-identical to one created before these
            // properties existed.
            border: BorderSpec::default(),
            visibility: Visibility::default(),
            chrome: creation_chrome(),
        }
    }

    /// Set `/MK` `/BG`, the fill behind the tick (§12.5.6.19 Table 189).
    ///
    /// [`forms::MkColor::None`] is Table 189's empty array — *"no colour"* —
    /// and is not the same as the key being absent.
    #[must_use]
    pub const fn with_background(mut self, background: forms::MkColor) -> Self {
        self.chrome.background = Some(background);
        self
    }

    /// Set `/MK` `/BC`, the colour of the frame pdfcer draws around the
    /// control — and, for the mark inside it, the ink that mark is drawn in.
    ///
    /// Not `/BS` ([`Self::with_border`]), which is the frame's STYLE and
    /// WIDTH. Different dictionaries; a widget may carry either without the
    /// other.
    #[must_use]
    pub const fn with_border_color(mut self, border_color: forms::MkColor) -> Self {
        self.chrome.border_color = Some(border_color);
        self
    }

    /// Override the on-state name (the exported value).
    #[must_use]
    pub fn with_on_state(mut self, on_state: impl Into<String>) -> Self {
        self.on_state = on_state.into();
        self
    }

    /// Create the box already ticked.
    #[must_use]
    pub const fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    /// Set `/TU`, the accessibility name.
    #[must_use]
    pub fn with_tooltip(mut self, tooltip: impl Into<String>) -> Self {
        self.tooltip = TooltipChoice::Text(tooltip.into());
        self
    }

    /// Explicitly DECLINE an accessibility name (R105).
    ///
    /// A legitimate answer, and the only alternative to supplying one —
    /// leaving the decision unmade is refused. The declination is reported
    /// in [`FieldAuthorDisclosures::tooltip_declined`], so "I decided not
    /// to" leaves a trace and "I never considered it" cannot happen quietly.
    #[must_use]
    pub fn declining_tooltip(mut self) -> Self {
        self.tooltip = TooltipChoice::Declined;
        self
    }

    /// Set the two `/Ff` bits this type offers at creation.
    #[must_use]
    pub const fn with_flags(mut self, read_only: bool, required: bool) -> Self {
        self.read_only = read_only;
        self.required = required;
        self
    }

    /// The resolved `/Ff` (§12.7.3.1 Table 221).
    ///
    /// Neither `Radio` (bit 16) nor `Pushbutton` (bit 17) is set: with both
    /// clear, a `/Btn` field **is** a check box (§12.7.4.2.1). That is the
    /// whole of the type declaration — there is no positive "I am a check
    /// box" flag to set.
    #[doc(hidden)]
    pub fn field_flags(&self) -> i64 {
        let mut ff = 0i64;
        if self.read_only {
            ff |= i64::from(forms::FieldFlags::READ_ONLY);
        }
        if self.required {
            ff |= i64::from(forms::FieldFlags::REQUIRED);
        }
        ff
    }
    /// Set the border style and width (§12.5.4 Table 166).
    #[must_use]
    pub const fn with_border(mut self, style: BorderStyle, width: f64) -> Self {
        self.border = BorderSpec { style, width };
        self
    }

    /// Set where the widget is visible (§12.5.3 Table 165).
    #[must_use]
    pub const fn with_visibility(mut self, visibility: Visibility) -> Self {
        self.visibility = visibility;
        self
    }
}
