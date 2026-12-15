//! The choice-field creation request.

use pdfcer_annot::style::{BorderSpec, BorderStyle, Visibility};
use pdfcer_model::page_tree;

use crate::annot_author;
use crate::forms::{self, FieldType};

use super::author_spec::*;

/// A list box or combo box to be created by
/// `EditSession::add_choice_field`.
///
/// # Created UNSELECTED, and that is a decision rather than an omission
///
/// No `/V` is written. §12.7.4.4 gives `/V` a default of `null` (nothing
/// selected), so this is a well-formed field — but the reason is more
/// specific than "the default was convenient".
///
/// pdfcer's spec reference and pdfcer's own code **disagree about what `/V`
/// holds for a choice field**. The §12.7.4.4 summary says `/V` is the
/// *display* name of the selected item; `EditSession::set_choice_value`
/// writes the *export* value and paints the display string into the
/// appearance. Real-world files and Acrobat's own documentation side with
/// the code — an export value that never got exported would not be an
/// export value — but the discrepancy is real and is not this slice's to
/// settle.
///
/// Creating the field unselected means this constructor **takes no position
/// on it**. Whatever convention `set_choice_value` uses is the one the field
/// ends up with, because that verb is what puts the first value in. If the
/// convention is later found to be wrong it is wrong in exactly one place,
/// and fixing it there fixes fields created here too.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct NewChoiceField {
    /// 0-based page index the widget is placed on.
    pub page_index: usize,
    /// The field's partial name `/T` (§12.7.3.2).
    pub name: String,
    /// The widget's `/Rect` in default user space.
    pub rect: page_tree::Rect,
    /// The `/Opt` entries, in the order they will be displayed.
    ///
    /// **Order is presentation order.** §12.7.4.4 is explicit that a
    /// conforming reader *"shall display the options in the order in which
    /// they occur in the `Opt` array"* — the `Sort` flag is a note to
    /// authoring tools, not an instruction to viewers, so pdfcer sorts the
    /// array itself if asked rather than setting a flag and hoping.
    pub options: Vec<ChoiceOption>,
    /// `/Ff` bit 18 — a drop-down (combo) rather than a scrolling list box.
    pub combo: bool,
    /// `/Ff` bit 19 — the operator may type a value not in the list.
    /// Valid only with `combo` (§12.7.4.4 Table 230).
    pub editable: bool,
    /// `/Ff` bit 22 — more than one item may be selected at a time.
    pub multi_select: bool,
    /// Sort the options alphabetically by display string before writing.
    ///
    /// This SORTS THE ARRAY, and also sets `/Ff` bit 20 to record that the
    /// list is meant to stay sorted. Setting the flag alone would do nothing
    /// visible, because readers display `/Opt` order regardless.
    pub sort: bool,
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
    /// `/MK` `/BG` and `/BC` — the colours the widget is BOTH described and
    /// PAINTED in. Defaults to [`creation_chrome`].
    ///
    /// Set with [`NewChoiceField::with_background`] and [`NewChoiceField::with_border_color`].
    pub chrome: annot_author::WidgetChrome,
    /// `/DA`, the font, size and colour the value is drawn in. `None` is the
    /// creation default: Helvetica, auto size, black. Set with
    /// `with_appearance`; a [`FieldFont::Resource`] not in `/DR /Font` is
    /// refused, as `FieldEdit::with_appearance` refuses it.
    pub appearance: Option<FieldAppearance>,
}

impl NewChoiceField {
    /// Copy this type's shareable properties out of a template field.
    ///
    /// `/Opt` only — the flagship case for `--defaults-from`, because a
    /// fifty-entry option list is the thing nobody wants to retype. See
    /// `EditSession::field_defaults` for the exclusions.
    ///
    /// The `Sort`, `Combo`, `Edit` and `MultiSelect` flags do NOT come with
    /// it: they are booleans, and a presence flag cannot express "off".
    pub fn apply_defaults(&mut self, defaults: &FieldDefaults) -> DefaultsApplied {
        if defaults.field_type != Some(FieldType::Choice) {
            return DefaultsApplied {
                type_mismatch: true,
                on_state_ambiguous: false,
            };
        }
        // Only fills a gap — explicit `--option` arguments win. Note this
        // means an operator who wants a template's list MINUS one entry has
        // to supply the whole list; copying is all-or-nothing by design,
        // since a partial merge would have no rule for ordering and §12.7.4.4
        // says readers never re-sort `/Opt`.
        if !self.options.is_empty() {
            return DefaultsApplied::default();
        }
        // `/Opt` entries are §7.9.2 text strings on the model side and
        // `String`s on the spec side. A list containing a name that is not
        // UTF-8 is NOT copied and is reported: a lossily-converted export
        // value is a value the form would submit and no consumer expects,
        // which is worse than copying nothing. All-or-nothing, so the list
        // that lands is either the template's or the operator's.
        let converted: Option<Vec<ChoiceOption>> = defaults
            .options
            .iter()
            .map(|o| {
                Some(ChoiceOption {
                    export: std::str::from_utf8(&o.export).ok()?.to_owned(),
                    display: std::str::from_utf8(&o.display).ok()?.to_owned(),
                })
            })
            .collect();
        match converted {
            Some(options) => {
                self.options = options;
                DefaultsApplied::default()
            }
            None => DefaultsApplied {
                type_mismatch: true,
                on_state_ambiguous: false,
            },
        }
    }
    /// A list box at `rect` on `page_index` offering `options`.
    #[must_use]
    pub fn new(
        page_index: usize,
        name: impl Into<String>,
        rect: page_tree::Rect,
        options: Vec<ChoiceOption>,
    ) -> Self {
        Self {
            page_index,
            name: name.into(),
            rect,
            options,
            combo: false,
            editable: false,
            multi_select: false,
            sort: false,
            tooltip: TooltipChoice::Undecided,
            read_only: false,
            required: false,
            // Table 166 / Table 165 defaults, so a field created without
            // an opinion is byte-identical to one created before these
            // properties existed.
            border: BorderSpec::default(),
            visibility: Visibility::default(),
            chrome: creation_chrome(),
            appearance: None,
        }
    }

    /// Set `/MK` `/BG`, the fill behind the value (§12.5.6.19 Table 189).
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

    /// Make this a drop-down (combo box), optionally free-text editable.
    #[must_use]
    pub const fn as_combo(mut self, editable: bool) -> Self {
        self.combo = true;
        self.editable = editable;
        self
    }

    /// Allow more than one selection at a time.
    #[must_use]
    pub const fn multi_select(mut self, multi: bool) -> Self {
        self.multi_select = multi;
        self
    }

    /// Sort the options alphabetically by display string.
    #[must_use]
    pub const fn sorted(mut self, sort: bool) -> Self {
        self.sort = sort;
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

    /// Set the two general `/Ff` bits this type offers at creation.
    #[must_use]
    pub const fn with_flags(mut self, read_only: bool, required: bool) -> Self {
        self.read_only = read_only;
        self.required = required;
        self
    }

    /// The resolved `/Ff` (§12.7.3.1 Table 221, §12.7.4.4 Table 230).
    #[doc(hidden)]
    pub fn field_flags(&self) -> i64 {
        let mut ff = 0i64;
        if self.read_only {
            ff |= i64::from(forms::FieldFlags::READ_ONLY);
        }
        if self.required {
            ff |= i64::from(forms::FieldFlags::REQUIRED);
        }
        if self.combo {
            ff |= i64::from(forms::FieldFlags::COMBO);
        }
        if self.editable {
            ff |= i64::from(forms::FieldFlags::EDIT);
        }
        if self.sort {
            ff |= i64::from(forms::FieldFlags::SORT);
        }
        if self.multi_select {
            ff |= i64::from(forms::FieldFlags::MULTI_SELECT);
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

    /// Set `/DA`: the font, size (`0.0` is auto) and colour of the value.
    ///
    /// Refused at creation with [`EditError::FieldAppearanceOnMerge`] when
    /// the name is an existing field's, whose `/DA` its widgets share.
    #[must_use]
    pub fn with_appearance(mut self, appearance: FieldAppearance) -> Self {
        self.appearance = Some(appearance);
        self
    }
}
