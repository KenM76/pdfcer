//! The radio-button creation request and the group state it reads.

use pdfcer_annot::style::{BorderSpec, BorderStyle, Visibility};
use pdfcer_model::page_tree;

use crate::annot_author;
use crate::forms::{self};

use super::author_spec::*;

/// The facts about an existing radio group that a joining member is checked
/// against — see `EditSession::radio_group_state`.
pub struct RadioGroupState {
    /// `/Ff` bit 26, read through the type-gated predicate.
    pub in_unison: bool,
    /// `/Ff` bit 15.
    pub no_toggle_to_off: bool,
    /// The group carries `/Opt` (Table 227), so its `/AP /N` keys are array
    /// indices rather than export values.
    pub positional_opt: bool,
    /// Every on-state name any member widget currently offers.
    pub on_states: Vec<Vec<u8>>,
}

/// One member of a **radio group** (§12.7.4.2.1) to be authored.
///
/// # A group is built by repeating this, not by declaring it
///
/// There is deliberately no `NewRadioGroup` taking a list of members. Decision
/// 020 builds radio grouping **through the F1 merge primitive**, not a
/// radio-specific path: the first `EditSession::add_radio_button` with a
/// given `name` creates the field, and each later one with the SAME name
/// merges another widget into it. That is the identical mechanism a check box
/// repeated across pages uses, and it is why a radio group needs no code that
/// knows what a radio group is.
///
/// The consequence worth stating: a one-member "group" is a legitimate
/// intermediate state, not an error. A group under construction has to pass
/// through it, and there is no point at which pdfcer could know the operator
/// was finished.
///
/// # `export_value` is the member's identity
///
/// It is simultaneously the `/AP /N` key, the `/AS` value when this member is
/// chosen, and the field's `/V` — one string doing all three jobs
/// (§12.7.4.2.1). Members are told apart by it and by nothing else, which is
/// why two members may not share one unless [`radios_in_unison`] says so.
///
/// pdfcer always writes these as NAMES. It never authors the positional `/Opt`
/// form (Table 227) — see `EditError::RadioGroupUsesPositionalOpt`.
///
/// [`radios_in_unison`]: NewRadioButton::radios_in_unison
#[derive(Debug, Clone, PartialEq)]
pub struct NewRadioButton {
    /// 0-based page index the widget is placed on.
    pub page_index: usize,
    /// The GROUP's partial name `/T` (§12.7.3.2) — shared by every member.
    pub name: String,
    /// This member's widget `/Rect` in default user space.
    pub rect: page_tree::Rect,
    /// This member's export value: its `/AP /N` key, its `/AS` when chosen,
    /// and the `/V` the group takes. `Off` is reserved (§12.7.4.2.3).
    pub export_value: String,
    /// Whether this member is the group's initial selection.
    pub selected: bool,
    /// `/TU`, the alternate (accessibility / UI) name — an explicit DECISION,
    /// not an option (R105). See [`TooltipChoice`].
    pub tooltip: TooltipChoice,
    /// `/Ff` bit 15 `NoToggleToOff` — once a member is chosen, clicking it
    /// again does not clear the group (§12.7.4.2.1 Table 226).
    ///
    /// Only meaningful on the call that CREATES the group; a merge cannot
    /// change a flag that already exists. See
    /// [`FieldAuthorDisclosures::group_flags_ignored`].
    pub no_toggle_to_off: bool,
    /// `/Ff` bit 26 `RadiosInUnison` — members sharing an export value turn
    /// on together (Table 226).
    ///
    /// **Bit 26 is overloaded**: on a text field the same bit means
    /// `RichText`. It is only ever read back through
    /// [`forms::Field::radios_in_unison`], which gates on the field type, so
    /// the two can never be confused.
    ///
    /// Only meaningful on the call that creates the group.
    pub radios_in_unison: bool,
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
    /// The mark drawn inside the ring when this member is ON
    /// ([`crate::annot_author::CheckStyle`]).
    ///
    /// Defaults to `CheckStyle::Circle`, the centre dot, which writes no
    /// `/MK /CA`. Any other style is drawn and recorded in `/MK /CA`, so a
    /// later redraw (resize, caption edit) keeps it.
    pub style: crate::annot_author::CheckStyle,
    /// `/MK` `/BG` and `/BC` — the colours the widget is BOTH described and
    /// PAINTED in. Defaults to [`creation_chrome`].
    ///
    /// Set with [`NewRadioButton::with_background`] and [`NewRadioButton::with_border_color`].
    pub chrome: annot_author::WidgetChrome,
}

impl NewRadioButton {
    /// A radio template contributes **nothing**, and this says so rather
    /// than leaving the absence to be inferred.
    ///
    /// Its only non-boolean property is the export value, and there is no
    /// field-level one to copy: on-states live per widget
    /// ([`forms::Widget::on_states`]), so a radio *field* has one export
    /// value per member while `--defaults-from <field>` names a field. A
    /// copy would either collide with
    /// `FormAuthorError::RadioExportValueTaken` inside the same group or
    /// be arbitrary across groups.
    ///
    /// So this always reports `type_mismatch` — including for a radio
    /// template, where the types DO match but the copyable set is empty.
    /// "You asked for defaults and got none" is the fact the operator needs,
    /// and it is true either way.
    pub fn apply_defaults(&mut self, _defaults: &FieldDefaults) -> DefaultsApplied {
        DefaultsApplied {
            type_mismatch: true,
            on_state_ambiguous: false,
        }
    }
    /// A member at `rect` on `page_index`, in group `name`, exporting
    /// `export_value`, not selected.
    #[must_use]
    pub fn new(
        page_index: usize,
        name: impl Into<String>,
        rect: page_tree::Rect,
        export_value: impl Into<String>,
    ) -> Self {
        Self {
            page_index,
            name: name.into(),
            rect,
            export_value: export_value.into(),
            selected: false,
            tooltip: TooltipChoice::Undecided,
            no_toggle_to_off: false,
            radios_in_unison: false,
            style: crate::annot_author::CheckStyle::Circle,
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

    /// Set `/MK` `/BG`, the disc behind the dot (§12.5.6.19 Table 189).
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

    /// Make this member the group's initial selection.
    #[must_use]
    pub const fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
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

    /// Set the two group-behaviour flags. Only honoured on the call that
    /// creates the group.
    #[must_use]
    pub const fn with_group_flags(mut self, no_toggle_to_off: bool, in_unison: bool) -> Self {
        self.no_toggle_to_off = no_toggle_to_off;
        self.radios_in_unison = in_unison;
        self
    }

    /// Set the two general `/Ff` bits this type offers at creation.
    #[must_use]
    pub const fn with_flags(mut self, read_only: bool, required: bool) -> Self {
        self.read_only = read_only;
        self.required = required;
        self
    }

    /// The resolved `/Ff` (§12.7.3.1 Table 221 + §12.7.4.2.1 Table 226).
    ///
    /// Bit 16 `Radio` is what makes this a radio group rather than a check
    /// box — with both `Radio` and `Pushbutton` clear a `/Btn` IS a check box
    /// (§12.7.4.2.1), so the bit is the entire type declaration.
    #[doc(hidden)]
    pub fn field_flags(&self) -> i64 {
        let mut ff = i64::from(forms::FieldFlags::RADIO);
        if self.read_only {
            ff |= i64::from(forms::FieldFlags::READ_ONLY);
        }
        if self.required {
            ff |= i64::from(forms::FieldFlags::REQUIRED);
        }
        if self.no_toggle_to_off {
            ff |= i64::from(forms::FieldFlags::NO_TOGGLE_TO_OFF);
        }
        if self.radios_in_unison {
            ff |= i64::from(forms::FieldFlags::RADIOS_IN_UNISON);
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
