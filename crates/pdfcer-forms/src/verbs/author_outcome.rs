//! What a field creation reports back: the outcome and the disclosures (fuzzy-never-sneaky).

use pdfcer_model::object::ObjId;

use crate::forms::{self, ButtonKind, FieldType};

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

/// What `EditSession::adopt_widget` did — returned rather than inferred,
/// because two of these facts are invisible from the widget afterwards.
///
/// `renamed` and `acroform_created` cannot be recovered by re-reading the
/// document: a widget whose `/T` was changed looks exactly like one that
/// always had that name, and an `/AcroForm` pdfcer just created looks exactly
/// like one that was always there. A shell that wants to tell the operator
/// *"this control was renamed to avoid a clash"* has only this struct to
/// learn it from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdoptOutcome {
    /// The adopted field's object id.
    ///
    /// The **same id as the widget**, and that is not an oversight: a merged
    /// field-widget (§12.7.3.1) is one dictionary serving as both, so there
    /// is no separate field object to return. A shell holding a widget id
    /// and a field id for this control is holding the same number twice.
    pub field_id: ObjId,
    /// The field's fully qualified name after adoption.
    pub name: String,
    /// `/FT` as a bare name — `"Tx"`, `"Btn"`, `"Ch"`, `"Sig"`.
    ///
    /// `None` means the widget carries no `/FT`. Legal (§12.7.3.1 makes the
    /// key inheritable) but consequential once adopted at the top level,
    /// where there is no ancestor left to inherit from: the field has no
    /// type at all, and a viewer cannot decide how to render or fill it.
    /// Worth surfacing.
    pub field_type: Option<String>,
    /// Whether `/T` was changed — i.e. the caller supplied a `name` that
    /// differed from the widget's own.
    pub renamed: bool,
    /// Whether the document had no `/AcroForm` and pdfcer created one.
    ///
    /// A document that gains its first form field also gains `/DR` and
    /// `/DA`, and becomes a form document in a way a shell may want to
    /// mention — it changes what other tools will offer to do with the file.
    pub acroform_created: bool,
}
