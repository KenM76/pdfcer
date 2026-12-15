//! The push-button creation request.

use pdfcer_annot::style::{BorderSpec, BorderStyle, Visibility};
use pdfcer_model::page_tree;

use crate::annot_author;
use crate::forms::{self, FieldType};

use super::author_spec::*;

/// A **push button** to be created by `EditSession::add_push_button`
/// (§12.7.4.2.2).
///
/// # The type that is defined by what it does NOT have
///
/// Every other field type is characterised by its value: a text field's `/V`
/// is a string, a check box's is a name, a choice field's is a string or an
/// array. §12.7.4.2.2 says a push button *"retains no permanent value"* and
/// therefore *"shall not use the `V` and `DV` entries"* — so a push button is
/// the one `/FT /Btn` kind with no value at all, ever, in any state.
///
/// Three consequences follow, and each one is a place where copying the check
/// box's code would produce something that parses and misbehaves:
///
/// 1. **No `/V`, no `/DV`, no `/AS`.** `/AS` selects an appearance state
///    (§12.5.5); with no value there is no state to select.
/// 2. **`/AP` `/N` is a plain stream**, not the state-keyed sub-dictionary
///    §12.7.4.2.3 gives check boxes and radios. See
///    [`annot_author::build_push_button_appearance`].
/// 3. **Nothing can fill it.** `EditSession::set_button_state` already
///    refuses a [`ButtonKind::Push`] field, and that refusal predates this
///    type — it is not something creation had to add.
///
/// # There is no `required` flag here, and its absence is the design
///
/// `/Ff` bit 2 (`Required`, Table 221) means *the field shall have a value
/// when the form is submitted*. A push button never has a value under any
/// circumstances, so a required push button states a condition that cannot be
/// satisfied by any operator action — a form that can never be submitted, for
/// a reason no viewer will explain.
///
/// Decision 027's rule is *refuse what has no good reading, disclose what has
/// one*. This has no good reading, so it is refused — but refused **by
/// construction** rather than by an error variant, because a state that
/// cannot be built needs no runtime check and produces no error message
/// anyone has to read. [`Self::read_only`] is kept, because on a button it
/// DOES have a reading: bit 1 makes the control inert, which is a real thing
/// to want for a button whose action is not yet bound.
///
/// # The caption is `/MK` `/CA`, and it is not the field's name
///
/// `/T` identifies the field to scripts, `/TU` is what a screen reader
/// announces, and `/CA` is what is printed on the plate. They are three
/// different strings for three different audiences, and defaulting any of
/// them from another would be the sneaky kind of convenience: a button named
/// `btnSubmit1` should not read `btnSubmit1` to the person clicking it.
///
/// An **empty caption is allowed and disclosed** — a blank plate is a
/// legitimate thing to author (an icon button whose artwork comes later), but
/// it is also exactly what a forgotten `--caption` looks like, so it is
/// reported rather than assumed deliberate.
///
/// # No action is authored, ever (decision 009 posture A, decision 020 §F3)
///
/// A push button's entire purpose is to trigger an action — submit, reset,
/// JavaScript, navigate — and pdfcer writes **none** of them. Actions are
/// recognised and round-tripped, never executed and, at creation, never
/// authored. So what this creates is a real, valid, inert button: correct in
/// every viewer, and doing nothing when clicked.
///
/// That is disclosed on every single creation
/// ([`FieldAuthorDisclosures::push_button_inert`]) rather than documented
/// once here, because "the button I just made does nothing" is not a fact an
/// operator should have to find in a doc comment.
///
/// [`ButtonKind::Push`]: forms::ButtonKind::Push
#[derive(Debug, Clone, PartialEq)]
pub struct NewPushButton {
    /// 0-based page index the widget is placed on.
    pub page_index: usize,
    /// The field's partial name `/T` (§12.7.3.2).
    pub name: String,
    /// The widget's `/Rect` in default user space.
    pub rect: page_tree::Rect,
    /// `/MK` `/CA` — the text printed on the button.
    ///
    /// Empty is allowed and disclosed; see the type's documentation.
    pub caption: String,
    /// `/TU`, the alternate (accessibility / UI) name — as an explicit
    /// DECISION, not an option (R105). See [`TooltipChoice`].
    ///
    /// Load-bearing here in a way it is not for other types: a push button's
    /// `/T` is typically a script identifier and its `/CA` is typically a
    /// verb, so a screen-reader user with neither has nothing at all.
    pub tooltip: TooltipChoice,
    /// `/Ff` bit 1 — the button is inert and cannot be activated.
    pub read_only: bool,
    /// `/BS` â€” the widget's border style and width (Â§12.5.4 Table 166).
    ///
    /// A widget property, not a field one, so every field type carries it â€”
    /// see `EditSession::widget_base_dict`'s note on why these live in the
    /// shared base rather than on the text field alone.
    pub border: BorderSpec,
    /// `/F` â€” where the widget is visible (Â§12.5.3 Table 165).
    pub visibility: Visibility,
    /// `/MK` `/BG` and `/BC` — the colours the widget is BOTH described and
    /// PAINTED in. Defaults to [`push_button_creation_chrome`].
    ///
    /// Set with [`NewPushButton::with_background`] and [`NewPushButton::with_border_color`].
    pub chrome: annot_author::WidgetChrome,
}

impl NewPushButton {
    /// Copy this type's shareable properties out of a template field.
    ///
    /// The caption only — it is the sole non-boolean property a push button
    /// has (see [`FieldDefaults::caption`]). Only fills a gap: an explicit
    /// `--caption` wins, and a template of any other type contributes
    /// nothing and says so.
    pub fn apply_defaults(&mut self, defaults: &FieldDefaults) -> DefaultsApplied {
        if defaults.field_type != Some(FieldType::Button)
            || defaults.button_kind != Some(forms::ButtonKind::Push)
        {
            return DefaultsApplied {
                type_mismatch: true,
                on_state_ambiguous: false,
            };
        }
        // An explicitly-supplied caption wins; so does an explicitly-supplied
        // EMPTY one, which is why this checks the caller's string rather than
        // testing the template's for content.
        if !self.caption.is_empty() {
            return DefaultsApplied::default();
        }
        // A caption that is not UTF-8 is NOT copied, and the mismatch is
        // reported. The same rule `/Opt` follows: a lossily-converted string
        // that lands on a control is a wrong label presented as a right one.
        match defaults
            .caption
            .as_deref()
            .and_then(|c| std::str::from_utf8(c).ok())
        {
            Some(caption) => {
                self.caption = caption.to_owned();
                DefaultsApplied::default()
            }
            // A push-button template with no caption at all reaches here too,
            // and reporting `type_mismatch` for it is honest under that
            // field's own documentation: the flag means "you asked for
            // defaults and got none", which is exactly what happened.
            None => DefaultsApplied {
                type_mismatch: true,
                on_state_ambiguous: false,
            },
        }
    }

    /// A push button at `rect` on `page_index`, captioned `caption`.
    #[must_use]
    pub fn new(
        page_index: usize,
        name: impl Into<String>,
        rect: page_tree::Rect,
        caption: impl Into<String>,
    ) -> Self {
        Self {
            page_index,
            name: name.into(),
            rect,
            caption: caption.into(),
            tooltip: TooltipChoice::Undecided,
            read_only: false,
            // Table 166 / Table 165 defaults, so a field created without
            // an opinion is byte-identical to one created before these
            // properties existed.
            border: BorderSpec::default(),
            visibility: Visibility::default(),
            chrome: push_button_creation_chrome(),
        }
    }

    /// Set `/MK` `/BG`, the plate grey behind the caption (§12.5.6.19 Table 189).
    ///
    /// [`forms::MkColor::None`] is Table 189's empty array — *"no colour"* —
    /// and is not the same as the key being absent.
    #[must_use]
    pub const fn with_background(mut self, background: forms::MkColor) -> Self {
        self.chrome.background = Some(background);
        self
    }

    /// Set `/MK` `/BC`, the button's keyline.
    ///
    /// Not `/BS` ([`Self::with_border`]), which is the frame's STYLE and
    /// WIDTH. Different dictionaries; a widget may carry either without the
    /// other.
    #[must_use]
    pub const fn with_border_color(mut self, border_color: forms::MkColor) -> Self {
        self.chrome.border_color = Some(border_color);
        self
    }

    /// Set `/TU`, the accessibility name.
    #[must_use]
    pub fn with_tooltip(mut self, tooltip: impl Into<String>) -> Self {
        self.tooltip = TooltipChoice::Text(tooltip.into());
        self
    }

    /// Explicitly DECLINE an accessibility name (R105).
    #[must_use]
    pub fn declining_tooltip(mut self) -> Self {
        self.tooltip = TooltipChoice::Declined;
        self
    }

    /// Set `/Ff` bit 1 — the button is inert and cannot be activated.
    ///
    /// Takes one boolean where the other four types take two, because
    /// `Required` is not offered on this type at all; see the type's
    /// documentation for why that is a design decision rather than an
    /// omission.
    #[must_use]
    pub const fn with_flags(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// The resolved `/Ff` (§12.7.3.1 Table 221, §12.7.4.2 Table 226).
    ///
    /// `Pushbutton` (bit 17) is always set — it is what makes a `/Btn` field
    /// a push button rather than a check box, and it is not optional the way
    /// `Radio` is on a radio member.
    #[doc(hidden)]
    pub fn field_flags(&self) -> i64 {
        let mut ff = i64::from(forms::FieldFlags::PUSHBUTTON);
        if self.read_only {
            ff |= i64::from(forms::FieldFlags::READ_ONLY);
        }
        ff
    }
    /// Set the border style and width (Â§12.5.4 Table 166).
    #[must_use]
    pub const fn with_border(mut self, style: BorderStyle, width: f64) -> Self {
        self.border = BorderSpec { style, width };
        self
    }

    /// Set where the widget is visible (Â§12.5.3 Table 165).
    #[must_use]
    pub const fn with_visibility(mut self, visibility: Visibility) -> Self {
        self.visibility = visibility;
        self
    }
}
