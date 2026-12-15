//! What an operator asks for when authoring a new form field: the request
//! types, the disclosures a creation returns, and the small dictionary
//! builders every creation route shares (ISO 32000-1 §12.7, §12.5.4).

use pdfcer_annot::style::{BorderSpec, BorderStyle, Visibility};
use pdfcer_fonts::textstring::encode_text_string;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree;

use crate::annot_author;
use crate::forms::{self, ButtonKind, FieldType};

/// A choice field's `/Opt` array (§12.7.4.4).
///
/// An element is a bare `(Display)` string when export and display coincide,
/// or `[(export) (display)]` when they differ. Writing the short form where
/// it applies keeps the file the shape a hand-written one would be rather
/// than uniformly verbose.
///
/// # Shared by creation and editing, deliberately
///
/// `add_choice_field` built this inline until `Pass 134.0` added a second
/// caller. Two builders of the same array is exactly the arrangement in which
/// a created field and an edited one come to disagree about the short form —
/// and the disagreement is invisible, because both files open and both
/// drop-downs read correctly. The Acrobat reference names the failure this
/// pair guards: collapsing export into display *"would silently break
/// forms"*, the document still opens and the SUBMITTED DATA is wrong.
pub fn choice_opt_array(options: &[ChoiceOption]) -> Object {
    Object::Array(
        options
            .iter()
            .map(|o| {
                if o.is_plain() {
                    Object::String(encode_text_string(&o.display))
                } else {
                    Object::Array(vec![
                        Object::String(encode_text_string(&o.export)),
                        Object::String(encode_text_string(&o.display)),
                    ])
                }
            })
            .collect(),
    )
}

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

/// What field creation did, and everything about it the operator must be
/// told (decision 020 §3.4.3, §3.5.3; R105).
///
/// # Why creation returns a struct rather than an id
///
/// Three of these are things pdfcer KNOWS and the operator cannot see: that a
/// document is tagged and the new field is not in its tag tree, that a page
/// uses structure tab order and the new field therefore has no tab position
/// at all, and that an accessibility name was declined. None of them is an
/// error — each is a true statement about a document that was created
/// exactly as asked — and none of them is discoverable by looking at the
/// result. That combination is what a disclosure is for.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct FieldAuthorOutcome {
    /// The field's object id — the NEW field on a create, or the EXISTING
    /// field a merge attached a widget to.
    pub field_id: ObjId,
    /// Whether this attached a widget to an existing field (a merge) rather
    /// than creating one. The operator asked for "a field here" either way,
    /// so which happened is worth saying: a merge means the new widget
    /// SHARES a value with the one already on the form.
    pub merged: bool,
    /// Everything about the result the operator cannot see.
    pub disclosures: FieldAuthorDisclosures,
}

/// The disclosures field creation owes (decision 020 §3.4.3 / §3.5.3, R105).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct FieldAuthorDisclosures {
    /// The operator explicitly declined an accessibility name, so this field
    /// has no `/TU` (R105). Recorded so the declination leaves a trace.
    pub tooltip_declined: bool,
    /// The document carries `/StructTreeRoot` (§14.7, Tagged PDF) and the
    /// new field is **not** in the structure tree.
    ///
    /// pdfcer has no structure-tree writer (FF-I), and decision 020 §3.5.3
    /// deliberately ships this disclosure rather than a partial one — a
    /// half-written tag tree is worse than an honestly absent one. This is
    /// already stricter than Acrobat, whose own workflow leaves new fields
    /// untagged and says nothing about it.
    pub tagged_document: bool,
    /// The target page carries `/Tabs /S` (structure tab order, Table 30)
    /// while the new field is untagged.
    ///
    /// # Why this is its own disclosure and not folded into the one above
    ///
    /// §14.7 derives structure tab order from the TAG TREE. An untagged
    /// field on such a page therefore has no tab position **at all** — not
    /// "last", *undefined* — and different viewers will do different things
    /// with it. That is a functional defect in the form, not merely an
    /// accessibility gap, and it needs naming as one.
    ///
    /// Not hypothetical: `/Tabs /S` is Acrobat's own recommended default for
    /// well-tagged forms, so the forms most likely to carry it are exactly
    /// the ones where this bites.
    pub structure_tab_order: bool,
    /// A choice field was created with an EMPTY `/Opt` and therefore cannot
    /// be filled until options are added. Always `false` for other types.
    pub has_no_options: bool,
    /// A radio member MERGED into an existing group carried group-behaviour
    /// flags (`NoToggleToOff` / `RadiosInUnison`) that disagreed with the
    /// group's own, and the group's won.
    ///
    /// # Why disclosed rather than refused, or silently applied
    ///
    /// The flags live on the FIELD (§12.7.4.2.1 Table 226), so the group has
    /// exactly one set of them and the call that created it decided them.
    /// Honouring a later member's flags would silently change how every
    /// EXISTING member behaves — the second member quietly rewriting the
    /// first — which is the sneaky outcome. Refusing outright would make the
    /// obvious script (`--no-toggle-to-off` passed to every call in a loop)
    /// fail on its second iteration for no real reason.
    ///
    /// So the group's flags stand and the divergence is REPORTED, which is
    /// rule 4 applied exactly: pdfcer made a choice the operator did not
    /// specify, so the operator gets told.
    pub group_flags_ignored: bool,
    /// `--defaults-from` named a template of a **different field type**, so
    /// **nothing was copied**.
    ///
    /// Not a partial copy — a total one. Every property the four creation
    /// specs share is a boolean, and every boolean is excluded (see
    /// `EditSession::field_defaults`), so the only copyable properties are
    /// type-specific. A text template therefore contributes nothing at all to
    /// a choice field.
    ///
    /// Disclosed rather than refused: the operator's other flags are still
    /// valid and the field they asked for is still the field they get. But
    /// they asked for defaults and received none, and rule 4 says that gets
    /// said.
    pub defaults_type_mismatch: bool,
    /// The check-box template's widgets define **different on-state names**,
    /// and the first widget's was used.
    ///
    /// A check box's widgets normally share one on-state — that is what makes
    /// the box mean the same thing on every page it appears on — so a
    /// template where they disagree is saying something unusual. pdfcer picks
    /// one, which is a choice the operator did not specify.
    pub defaults_on_state_ambiguous: bool,
    /// A **push button** was created, and it has **no action** — clicking it
    /// does nothing. Always `false` for other types.
    ///
    /// # Why this is disclosed on EVERY push button rather than being a limit
    ///
    /// Every other field type pdfcer authors is complete on creation: a text
    /// field can be typed into, a check box ticked, a choice field selected
    /// from. A push button's entire function is its action, and **creation
    /// attaches none** — so this is the only creation verb whose successful
    /// result is a control that does not work.
    ///
    /// That is not a defect and the button is not malformed; §12.7.4.2.2
    /// makes an action-less push button perfectly valid, and a placeholder to
    /// be wired up later is a legitimate thing to author. But it is the exact
    /// shape rule 4 exists for — pdfcer did something the operator did not ask
    /// for (nothing) and would otherwise discover by clicking.
    ///
    /// The flag is about creation: a created push button is always inert,
    /// even though `EditSession::set_button_action` can give it an action
    /// afterwards.
    pub push_button_inert: bool,
    /// A push button was created with an **empty `/MK` `/CA`** — a blank
    /// plate with no label. Always `false` for other types.
    ///
    /// Allowed rather than refused, for the same reason an empty `/Opt` is
    /// (see [`Self::has_no_options`]): it is a real intermediate state, and
    /// the spec permits it. Disclosed because a blank button and a forgotten
    /// `--caption` are the same bytes, and only the operator knows which one
    /// this was.
    pub push_button_no_caption: bool,
}

/// What applying a [`FieldDefaults`] actually did, for the caller to fold
/// into its disclosures.
///
/// Returned rather than mutated-in-place-and-forgotten: the two facts here
/// are the ones rule 4 obliges the operator to be told, and returning them
/// makes ignoring them a visible act rather than an omission.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DefaultsApplied {
    /// The template was a different type, so nothing transferred.
    pub type_mismatch: bool,
    /// The check-box template's widgets disagreed on the on-state name.
    pub on_state_ambiguous: bool,
}

/// The copyable properties of an existing field, for `--defaults-from`.
///
/// Produced by `EditSession::field_defaults`, which documents what is in
/// here and — more importantly — what is deliberately not.
///
/// Carries the source's type so the applier can tell a real copy from a
/// mismatch: the type is the whole gate, since every copyable property is
/// type-specific.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FieldDefaults {
    /// The template's `/FT`, or `None` for a malformed field.
    pub field_type: Option<FieldType>,
    /// Which button the template is, when it is one — a check box's
    /// on-state must not be handed to a radio member.
    pub button_kind: Option<ButtonKind>,
    /// `/MaxLen`, for a text template.
    pub max_len: Option<i64>,
    /// `/Opt`, for a choice template. The case that makes the flag worth
    /// having: a fifty-entry option list is the thing nobody wants to retype.
    pub options: Vec<forms::ChoiceOption>,
    /// The on-state name, for a check-box template, read from the first
    /// widget.
    pub on_state: Option<Vec<u8>>,
    /// Whether the template's widgets disagreed about that name.
    pub on_state_ambiguous: bool,
    /// `/MK` `/CA`, for a push-button template, read from the first widget.
    ///
    /// A push button's ONLY copyable property. It has no `/V` (§12.7.4.2.2),
    /// no `/MaxLen` and no `/Opt`, and its remaining creation inputs are
    /// booleans — which `EditSession::field_defaults` excludes wholesale.
    /// Without this, `--defaults-from` against a push button would be the
    /// fifth creation verb's version of the radio case: a flag that always
    /// reports "nothing copied".
    ///
    /// Read from the first widget for the same reason [`Self::on_state`] is:
    /// `/MK` is a WIDGET key, so a button shown on three pages has three of
    /// them. Unlike the on state, a disagreement is NOT reported — see
    /// `EditSession::field_defaults` for why the two are treated
    /// differently.
    pub caption: Option<Vec<u8>>,
}

impl FieldAuthorDisclosures {
    /// Whether there is anything at all to tell the operator.
    ///
    /// # Destructured deliberately, so a new field cannot be forgotten
    ///
    /// This was written as a chain of `self.field ||` and **omitted
    /// [`Self::group_flags_ignored`]** — the newest field, added by the radio
    /// slice. A caller gating its whole disclosure block on `any()` (which is
    /// exactly what this predicate exists for) would therefore have shown
    /// NOTHING for a radio member whose only disclosure was that its
    /// group-behaviour flags were overridden. Rule 4 states the obligation as
    /// *pdfcer made a choice the operator did not specify, so the operator gets
    /// told*; a silent `false` here is that obligation failing closed.
    ///
    /// The same omission had already happened once, one field away: the CLI's
    /// `report_field_disclosures` had no arm for `group_flags_ignored` while
    /// the machine-readable line did. Fixing that occurrence did not reach
    /// this one — R162's shape, where the second instance survives the fix for
    /// the first, and the reason this is a destructuring rather than a
    /// corrected `||` chain.
    ///
    /// **Destructuring makes the next omission a compile error.** Adding a
    /// field to the struct without adding it here fails to build, so the
    /// discipline is enforced by the type rather than by remembering.
    #[must_use]
    pub const fn any(self) -> bool {
        let Self {
            tooltip_declined,
            tagged_document,
            structure_tab_order,
            has_no_options,
            group_flags_ignored,
            defaults_type_mismatch,
            defaults_on_state_ambiguous,
            push_button_inert,
            push_button_no_caption,
        } = self;
        tooltip_declined
            || tagged_document
            || structure_tab_order
            || has_no_options
            || group_flags_ignored
            || defaults_type_mismatch
            || defaults_on_state_ambiguous
            || push_button_inert
            || push_button_no_caption
    }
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

/// One entry in a choice field's `/Opt` array: what the form SUBMITS and what
/// the operator SEES.
///
/// §12.7.4.4 lets an `/Opt` element be either a single text string (the two
/// coincide) or a two-element array `[(export) (display)]`. Keeping them as
/// separate fields here — rather than as one string with a convention — is
/// what stops the pair being collapsed by accident. The Acrobat reference
/// names that collapse as something that *"would silently break forms"*: the
/// document still opens, the drop-down still reads correctly, and the
/// submitted data is wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChoiceOption {
    /// The export value — what the form submits for this item.
    pub export: String,
    /// The display string — what the operator sees in the list.
    pub display: String,
}

impl ChoiceOption {
    /// An option whose export value and display string are the same.
    ///
    /// Emitted as a **bare string** rather than a one-element-repeated array,
    /// which is both what §12.7.4.4 intends and what keeps a round-tripped
    /// file byte-comparable with a hand-written one.
    #[must_use]
    pub fn plain(text: impl Into<String>) -> Self {
        let text = text.into();
        Self {
            export: text.clone(),
            display: text,
        }
    }

    /// An option whose submitted value differs from its label.
    #[must_use]
    pub fn new(export: impl Into<String>, display: impl Into<String>) -> Self {
        Self {
            export: export.into(),
            display: display.into(),
        }
    }

    /// Whether this option can be written as a bare string.
    #[doc(hidden)]
    pub fn is_plain(&self) -> bool {
        self.export == self.display
    }
}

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

/// Which font a field's variable text is drawn in (`/DA`, ISO 32000-1
/// §12.7.3.3), for [`FieldAppearance`].
///
/// # Why two variants rather than a font name string
///
/// `/DA` names a font by a **resource key**, and that key has to resolve in
/// the `/AcroForm` `/DR` `/Font` dictionary or the field draws with whatever
/// the reader falls back to — which is not an error anyone sees, just text in
/// the wrong face. A bare `Vec<u8>` API would let a caller write a `/DA` that
/// names nothing, and nothing would say so.
///
/// So the two cases are separated: one pdfcer can GUARANTEE by authoring the
/// resource, and one it can only CHECK.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum FieldFont {
    /// One of the standard 14 (§9.6.2.2). pdfcer **ensures the resource
    /// exists** in `/AcroForm` `/DR` `/Font`, authoring the program-free
    /// dictionary §9.6.2.1 permits if it is not already there, and uses the
    /// conventional short key — `Helv`, `TiRo`, `Cour`, `ZaDb`, `Symb` — that
    /// Acrobat writes and every reader expects.
    ///
    /// This variant cannot fail for want of a resource, which is why it is
    /// the one a shell should offer by default.
    Standard(pdfcer_fonts::fontdata::Std14),
    /// A resource key **already present** in `/AcroForm` `/DR` `/Font` — an
    /// embedded face the document's own author put there.
    ///
    /// ⚠️ **Refused by name if it is not there**
    /// (`EditError::FieldFontNotInResources`). pdfcer will not author a
    /// `/DA` naming a font that does not resolve: the field would render in a
    /// substituted face, look plausible, and be wrong in a way the operator
    /// has no way to see.
    Resource(Vec<u8>),
}

/// How a field's **variable text** is drawn — the `/DA` string (ISO 32000-1
/// §12.7.3.3, Table 224/228).
///
/// # `size` of `0.0` means AUTO, and that is the standard's own convention
///
/// §12.7.3.3: a size of zero tells the reader to choose one that fits the
/// box. pdfcer honours it the same way its filler already does, so a field
/// set to `0.0` re-fits as its value changes rather than clipping. Acrobat
/// spells this "Auto" and it is the default for a new text field.
///
/// # Colour is the TEXT colour, not the box
///
/// `/DA`'s colour operator sets the **non-stroking** colour used for the
/// value's glyphs. The box's own fill and border are `/MK` `/BG` and `/BC`
/// (`WidgetEdit::background`, `WidgetEdit::border_color`) — a different
/// dictionary, set by a different verb, and conflating them is the single
/// most likely way to produce a field that looks nothing like intended.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct FieldAppearance {
    /// The face.
    pub font: FieldFont,
    /// Points; `0.0` is Table 224's **auto-size**.
    pub size: f64,
    /// The colour of the drawn text.
    pub color: pdfcer_fonts::vartext::TextColor,
}

impl FieldAppearance {
    /// A `/DA` in one of the standard 14, at `size` points (`0.0` = auto),
    /// in `color`.
    #[must_use]
    pub fn standard(
        font: pdfcer_fonts::fontdata::Std14,
        size: f64,
        color: pdfcer_fonts::vartext::TextColor,
    ) -> Self {
        Self {
            font: FieldFont::Standard(font),
            size,
            color,
        }
    }

    /// A `/DA` naming a font resource **already in** `/AcroForm` `/DR`
    /// `/Font`, at `size` points (`0.0` = auto), in `color`.
    ///
    /// ⚠️ Refused with `EditError::FieldFontNotInResources` if the key is
    /// not there — see [`FieldFont::Resource`].
    ///
    /// # Why this constructor exists at all
    ///
    /// [`FieldAppearance`] is `#[non_exhaustive]`, so a caller **outside this
    /// crate cannot build one with a struct literal** — and this variant had
    /// no other route. An in-crate test would never have noticed: it can use
    /// the literal freely. The out-of-crate integration test could not
    /// compile, which is the only place that constraint is felt.
    #[must_use]
    pub fn resource(
        name: impl Into<Vec<u8>>,
        size: f64,
        color: pdfcer_fonts::vartext::TextColor,
    ) -> Self {
        Self {
            font: FieldFont::Resource(name.into()),
            size,
            color,
        }
    }
}

impl FieldFont {
    /// The `/DR /Font` key this face is drawn under and the standard face
    /// whose metrics lay it out; a `Resource` pdfcer cannot measure borrows
    /// Helvetica's metrics under the caller's name.
    #[must_use]
    pub fn staged_key(&self) -> (Vec<u8>, pdfcer_fonts::fontdata::Std14) {
        match self {
            Self::Standard(f) => (super::button_look::std14_resource_key(*f).to_vec(), *f),
            Self::Resource(name) => (name.clone(), pdfcer_fonts::fontdata::Std14::Helvetica),
        }
    }
}

/// The order `EditSession::add_choice_field` and `EditSession::edit_field`
/// put an `/Opt` list into when asked to sort it (`Pass 308.8`, request
/// `G026`).
///
/// # Exported because a shell had copied it
///
/// The comparator was a private `sort_by` inside `add_choice_field`, and
/// `edit_field`'s `sort_claim_unmet` gate tested the result with
/// `<[String]>::is_sorted`. Those agree — both are byte-lexicographic over the
/// decoded display string — **because they happen to be the same comparator,
/// not because anything held them together.** `pdfcer-gui` needed to sort a
/// list before sending it and had no choice but to copy the line.
///
/// ⇒ *Two independent implementations of one ordering will agree until one of
/// them is improved.* Make the placement sort case-insensitive, or
/// locale-aware, or fall back to `export` when `display` is empty, and the two
/// inside the engine move together while every copy outside it does not — at
/// which point a shell sorts a list, sends it, and is immediately told the
/// file claims something untrue about a list pdfcer itself would have sorted
/// the same way. No test on either side could catch that, because each side
/// stays internally consistent.
///
/// So the ordering is one exported function. A caller that sorts with this
/// cannot disagree with the gate that checks it.
///
/// # What the order IS, and why it is not more clever
///
/// Byte-lexicographic over the **display** string — `String`'s own `Ord`,
/// which is what `is_sorted` has always tested. Not case-insensitive, not
/// locale-aware: §12.7.4.4 says a reader *"shall display the options in the
/// order in which they occur in the Opt array"* and says nothing about how a
/// writer chooses that order, so any cleverness here would be pdfcer inventing
/// a collation and then having to keep it stable forever. If that changes it
/// changes **here**, once, and every caller moves with it.
#[must_use]
pub fn choice_option_order(a: &ChoiceOption, b: &ChoiceOption) -> std::cmp::Ordering {
    a.display.cmp(&b.display)
}

/// The first export value repeated in an `/Opt` list, or `None` when every
/// option exports something different (`Pass 308.9`, request `G027`).
///
/// # Exported for the reason the ordering was, one request later
///
/// `Pass 308.8` made [`choice_option_order`] public so a shell could not hold
/// a second opinion about it. The duplicate rule is the same shape and did not
/// move with it: the refusal shipped on both writing verbs
/// (`Pass 308.7`) and stayed private, so the shell that wanted to ASK before
/// sending still had to spell the rule itself — a `BTreeSet` over `export`,
/// independently written, agreeing by construction and not by contract.
///
/// # Why a shell asks at all, rather than letting the refusal do the work
///
/// Because an `EditError` reaching a generic funnel renders as a generic
/// sentence, and `pdfcer-gui` put the cost of that plainly:
///
/// > *A refusal that names nothing is, to the person holding the mouse,
/// > barely distinguishable from nothing happening.*
///
/// An operator looking at a thirty-row drop-down needs to know **which** export
/// repeated. So the predicate returns the offending value rather than a
/// `bool`: a caller can name it in its own words before committing, and
/// `EditSession::edit_field` refuses with the same fact if the caller does
/// not bother.
///
/// ⇒ *Exporting the PREDICATE closes this; exporting a prettier error would
/// not.* A predicate cannot go stale in a translation, and it is the same
/// rule rather than a second description of it.
///
/// # What counts as duplicate
///
/// Byte equality on `export`, and only on `export` — two options may share a
/// display string, which is why the sort is stable. The export is what a fill
/// resolves against and what the form submits; two options exporting the same
/// value make the second permanently unselectable, because the fill verb
/// resolves to the first match.
#[must_use]
pub fn duplicate_choice_export(options: &[ChoiceOption]) -> Option<&str> {
    let mut seen = std::collections::BTreeSet::new();
    options
        .iter()
        .find(|opt| !seen.insert(opt.export.as_str()))
        .map(|opt| opt.export.as_str())
}

/// Sort an `/Opt` list into [`choice_option_order`].
///
/// The convenience half of the export: a shell wanting to show the sorted
/// order before committing calls this rather than reimplementing the
/// comparator. Stable, so options sharing a display string keep the order the
/// caller gave them.
pub fn sort_choice_options(options: &mut [ChoiceOption]) {
    options.sort_by(choice_option_order);
}
