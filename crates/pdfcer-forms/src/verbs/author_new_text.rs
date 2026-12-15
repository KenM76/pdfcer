//! The text-field creation request.

use pdfcer_annot::style::{BorderSpec, BorderStyle, Visibility};
use pdfcer_model::page_tree;

use crate::annot_author;
use crate::forms::{self, FieldType};

use super::author_spec::*;

/// What to author when creating a new **text** form field (§12.7.4.3).
///
/// Construct with [`NewTextField::new`] and refine with the `with_*`
/// builders. `#[non_exhaustive]` so a struct literal is not usable
/// out-of-crate and later fields never break callers — the same shape
/// `crate::text_edit::AddTextRequest` uses.
///
/// # The defaults are Acrobat's, deliberately
///
/// `Acrobat_Features/forms__field_creation_minimums.md` records that Acrobat
/// *"never leaves a newly-created field in a bare/incomplete state"* — it
/// writes a complete `/DA` and `/MK` at placement time. Its text-field floor
/// is **Helvetica, size 0 (auto), black, thin solid border, no fill**, and
/// these defaults match it.
///
/// Size **0** is not a placeholder: §12.7.3.3 makes it the auto-size trigger,
/// and `crate::vartext::build_variable_text` already implements that path
/// (it is what a fill uses), so a field created here auto-sizes its text the
/// same way a filled one does.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct NewTextField {
    /// 0-based page index the widget is placed on.
    pub page_index: usize,
    /// The field's partial name `/T`, which is also its fully-qualified name
    /// for a top-level field (§12.7.3.2).
    pub name: String,
    /// The widget's `/Rect` in default user space.
    pub rect: page_tree::Rect,
    /// Initial value `/V`. Empty means the field is created unfilled.
    pub value: String,
    /// `/MaxLen` — the maximum character count (§12.7.4.3 Table 229).
    pub max_len: Option<i64>,
    /// `/TU`, the alternate (accessibility / UI) name — as an explicit
    /// DECISION, not an option (R105). Screen readers announce this in
    /// preference to `/T`, and for form fields they read it INSTEAD of the
    /// tag tree, which is why leaving it undecided is refused rather than
    /// defaulted. See [`TooltipChoice`].
    pub tooltip: TooltipChoice,
    /// `/Ff` bit 13 — the field accepts multiple lines.
    pub multiline: bool,
    /// `/Ff` bit 1 — the value may not be changed by the operator.
    pub read_only: bool,
    /// `/Ff` bit 2 — the field must have a value when the form is submitted.
    pub required: bool,
    /// `/Ff` bit 14 — the value is echoed as bullets and **not stored**.
    ///
    /// pdfcer authors the flag; it does not implement the obscuring, because
    /// the obscuring is a viewer behaviour and pdfcer has no text entry to
    /// obscure. What the flag changes for pdfcer is that a password field's
    /// value must not be written to disk by a fill, which is the caller's
    /// obligation to honour and this type's obligation to make visible.
    pub password: bool,
    /// `/Ff` bit 25 — the value is laid out in equally-spaced cells.
    ///
    /// **Constrained by the spec, and the constraint is enforced.** Table 228
    /// bit 25: comb *"may be set only if"* `/MaxLen` is present **and**
    /// `Multiline`, `Password` and `FileSelect` are all clear. pdfcer refuses
    /// the combination rather than emitting it, because the ambiguity
    /// register records this as one of four producer gates with **no reader
    /// recovery rule at all** — a file that breaks it has no defined
    /// rendering, so every reader is free to do something different.
    pub comb: bool,
    /// `/BS` — the widget's border style and width (§12.5.4 Table 166).
    pub border: BorderSpec,
    /// `/F` — where the widget is visible (§12.5.3 Table 165).
    pub visibility: Visibility,
    /// `/MK` `/BG` and `/BC` — the colours the widget is BOTH described and
    /// PAINTED in. Defaults to [`creation_chrome`], which states neither, so
    /// a text field created with no opinion still draws no box.
    ///
    /// Set with [`NewTextField::with_background`] and
    /// [`NewTextField::with_border_color`]. See [`creation_chrome`] for why
    /// one value feeds the dictionary and the artwork.
    pub chrome: annot_author::WidgetChrome,
    /// `/DA`, the font, size and colour the value is drawn in. `None` is the
    /// creation default: Helvetica, auto size, black. Set with
    /// `with_appearance`; a [`FieldFont::Resource`] not in `/DR /Font` is
    /// refused, as `FieldEdit::with_appearance` refuses it.
    pub appearance: Option<FieldAppearance>,
}

impl NewTextField {
    /// Copy this type's shareable properties out of a template field.
    ///
    /// `/MaxLen` only — see `EditSession::field_defaults` for why the list
    /// is this short and what is deliberately excluded. Returns what it did
    /// so the caller can disclose it.
    ///
    /// A template of any other type sets `type_mismatch` and changes
    /// nothing: there is no property a text field shares with a check box
    /// that is not a boolean, and booleans do not copy.
    pub fn apply_defaults(&mut self, defaults: &FieldDefaults) -> DefaultsApplied {
        if defaults.field_type != Some(FieldType::Text) {
            return DefaultsApplied {
                type_mismatch: true,
                on_state_ambiguous: false,
            };
        }
        // Only fills a gap. An explicit `--max-len` on the command line is
        // the operator speaking about THIS field, and a template must not
        // overrule it.
        if self.max_len.is_none() {
            self.max_len = defaults.max_len;
        }
        DefaultsApplied::default()
    }
    /// A field at `rect` on `page_index`, named `name`, with Acrobat's
    /// creation-floor defaults and no value.
    #[must_use]
    pub fn new(page_index: usize, name: impl Into<String>, rect: page_tree::Rect) -> Self {
        Self {
            page_index,
            name: name.into(),
            rect,
            value: String::new(),
            max_len: None,
            tooltip: TooltipChoice::Undecided,
            multiline: false,
            read_only: false,
            required: false,
            password: false,
            comb: false,
            // Table 166's own defaults, so a field authored with no border
            // opinion is byte-identical to one authored before this existed.
            border: BorderSpec::default(),
            visibility: Visibility::default(),
            chrome: creation_chrome(),
            appearance: None,
        }
    }

    /// Set the border style and width (§12.5.4 Table 166).
    #[must_use]
    pub const fn with_border(mut self, style: BorderStyle, width: f64) -> Self {
        self.border = BorderSpec { style, width };
        self
    }

    /// Set `/MK` `/BG`, the fill behind the value (§12.5.6.19 Table 189).
    ///
    /// [`forms::MkColor::None`] is the empty array — *"no colour"* — and is
    /// the default here; a text field has never drawn a fill.
    #[must_use]
    pub const fn with_background(mut self, background: forms::MkColor) -> Self {
        self.chrome.background = Some(background);
        self
    }

    /// Set `/MK` `/BC`, the colour of the frame around the box.
    ///
    /// Not `/BS` ([`Self::with_border`]), which is the frame's STYLE and
    /// WIDTH — different dictionaries, and a widget may carry either without
    /// the other. [`forms::MkColor::None`] suppresses the frame.
    #[must_use]
    pub const fn with_border_color(mut self, border_color: forms::MkColor) -> Self {
        self.chrome.border_color = Some(border_color);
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

    /// Set the password flag (`/Ff` bit 14).
    ///
    /// A password field's initial value is drawn as one `*` per character
    /// and is **not** written to `/V` (§12.7.4.3), as with
    /// `EditSession::fill_text_field`.
    #[must_use]
    pub const fn with_password(mut self, password: bool) -> Self {
        self.password = password;
        self
    }

    /// Set the comb flag (`/Ff` bit 25).
    ///
    /// Refused at authoring time unless `/MaxLen` is present and multiline,
    /// password and file-select are clear — see [`NewTextField::comb`].
    #[must_use]
    pub const fn with_comb(mut self, comb: bool) -> Self {
        self.comb = comb;
        self
    }

    /// Set the initial value.
    #[must_use]
    pub fn with_value(mut self, value: impl Into<String>) -> Self {
        self.value = value.into();
        self
    }

    /// Set `/MaxLen`.
    #[must_use]
    pub const fn with_max_len(mut self, max_len: i64) -> Self {
        self.max_len = Some(max_len);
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

    /// Set the three `/Ff` bits this type offers at creation.
    #[must_use]
    pub const fn with_flags(mut self, multiline: bool, read_only: bool, required: bool) -> Self {
        self.multiline = multiline;
        self.read_only = read_only;
        self.required = required;
        self
    }

    /// The resolved `/Ff` value (§12.7.3.1 Table 221, §12.7.4.3 Table 228).
    #[doc(hidden)]
    pub fn field_flags(&self) -> i64 {
        let mut ff = 0i64;
        if self.read_only {
            ff |= i64::from(forms::FieldFlags::READ_ONLY);
        }
        if self.required {
            ff |= i64::from(forms::FieldFlags::REQUIRED);
        }
        if self.multiline {
            ff |= i64::from(forms::FieldFlags::MULTILINE);
        }
        if self.password {
            ff |= i64::from(forms::FieldFlags::PASSWORD);
        }
        if self.comb {
            ff |= i64::from(forms::FieldFlags::COMB);
        }
        ff
    }

    /// Whether this spec would emit a `Comb` flag the standard forbids.
    ///
    /// Table 228 bit 25: comb *"may be set only if"* `/MaxLen` is present
    /// **and** `Multiline`, `Password` and `FileSelect` are all clear.
    /// (`FileSelect` cannot be set through this type at all, so it cannot
    /// conflict.) Returns the first unmet condition, for a refusal that names
    /// what is wrong rather than merely that something is.
    #[doc(hidden)]
    pub fn comb_conflict(&self) -> Option<&'static str> {
        if !self.comb {
            return None;
        }
        if self.max_len.is_none() {
            return Some("comb needs /MaxLen, which says how many cells to draw");
        }
        if self.multiline {
            return Some("comb and multiline cannot both be set");
        }
        if self.password {
            return Some("comb and password cannot both be set");
        }
        None
    }
}
