//! The field-scope edit request and its outcome (`FieldEdit`, `FieldEditOutcome`).

use super::author_appearance::FieldAppearance;
use super::author_choice_opts::ChoiceOption;
use super::author_spec::TooltipChoice;
use super::outcome::LayoutDisclosure;

/// A **partial update to an existing field's field-scope properties**
/// (`Pass 134.0`).
///
/// # Why a partial-update struct and not a verb per property
///
/// Fourteen setters would be fourteen undo entries for one operator gesture,
/// fourteen appearance regenerations where one is needed, and fourteen
/// chances to leave the field in a state the standard forbids **between**
/// two of them. A properties pane naturally edits one control at a time and
/// commits a set; this is that set. Every field is `Option`, and `None`
/// means *leave it exactly as it is* — which is not the same as "set it to
/// the default", and is the distinction that makes an edit composable with
/// what is already in the file.
///
/// # FIELD-SCOPE ONLY, and the split is not pdfcer's invention
///
/// Everything here lives on the **field** dictionary and is therefore shared
/// by every widget the field owns. Acrobat's own scripting model states it:
/// some properties *"apply to all widgets that are children of that field"*,
/// while others *"are specific to individual widgets"*. Position, border,
/// visibility and caption are the second kind and live on
/// `WidgetEdit`.
///
/// Getting that split wrong is invisible on the ordinary one-widget field
/// and wrong on every radio group — where changing "the border" can only
/// sensibly mean one button, and changing "required" can only sensibly mean
/// the group.
///
/// # What is deliberately ABSENT
///
/// **There is no `field_type`.** Acrobat has offered no field-type
/// conversion since Acrobat 6 — the only route is delete-and-recreate — and
/// pdfcer models the same limit by making the request *unrepresentable*
/// rather than by accepting it and returning an error. An API that cannot
/// express a bad request needs no refusal for it.
///
/// **There is no `name`.** Renaming is `EditSession::rename_field`, which
/// exists, has a collision rule, and re-derives every descendant's
/// fully-qualified name. Duplicating it here would give two answers to one
/// question.
///
/// **There is no `value`.** Filling is `EditSession::fill_text_field`,
/// `EditSession::set_choice_value` and `EditSession::set_button_state` —
/// three verbs because the three field families store a value differently,
/// and each regenerates the appearance its own way (R49).
#[derive(Debug, Clone, Default, PartialEq)]
#[non_exhaustive]
pub struct FieldEdit {
    /// `/TU`, the accessibility name (R105). `Some(TooltipChoice::Declined)`
    /// REMOVES an existing `/TU`; `None` leaves whatever is there.
    ///
    /// Note that the three-state choice means something slightly different
    /// on an edit than on a creation: at creation `Undecided` is refused
    /// because nobody has thought about it, and here it is refused for the
    /// same reason — an edit that touches the tooltip must say what it wants
    /// it to be.
    pub tooltip: Option<TooltipChoice>,
    /// `/Ff` bit 2 — the field must have a value when the form is submitted.
    pub required: Option<bool>,
    /// `/Ff` bit 1 — the value may not be changed by the operator.
    pub read_only: Option<bool>,
    /// `/Ff` bit 13 (`/Tx` only) — the field accepts multiple lines.
    pub multiline: Option<bool>,
    /// `/Ff` bit 14 (`/Tx` only) — the value is echoed as bullets.
    pub password: Option<bool>,
    /// `/Ff` bit 25 (`/Tx` only) — the value is laid out in equal cells.
    ///
    /// Gated by Table 228: comb *"may be set only if"* `/MaxLen` is present
    /// and `Multiline`, `Password` and `FileSelect` are all clear. The gate
    /// is checked against the **resulting** field, not against this struct —
    /// see `EditSession::edit_field`.
    pub comb: Option<bool>,
    /// `/MaxLen` (`/Tx` only). The outer `Option` is *touched or not*; the
    /// inner is *present or absent*, so `Some(None)` REMOVES `/MaxLen`.
    ///
    /// The double option is ugly and is the honest shape: `/MaxLen` is
    /// genuinely optional in the file, so an edit has three things to say
    /// about it and not two.
    pub max_len: Option<Option<i64>>,
    /// `/Ff` bit 15 (`/Btn` radio only) — clicking the selected button does
    /// not turn it off.
    pub no_toggle_to_off: Option<bool>,
    /// `/Ff` bit 26 (`/Btn` radio only) — radios with the same on-state turn
    /// on and off together.
    pub radios_in_unison: Option<bool>,
    /// `/Ff` bit 18 (`/Ch` only) — a drop-down rather than a list box.
    pub combo: Option<bool>,
    /// `/Ff` bit 19 (`/Ch` only) — the operator may type a value not in the
    /// list. Table 230 makes this *"shall be used only if"* `Combo` is set.
    pub editable: Option<bool>,
    /// `/Ff` bit 22 (`/Ch` only) — more than one option may be selected.
    pub multi_select: Option<bool>,
    /// `/Ff` bit 20 (`/Ch` only) — records that the WRITER sorted `/Opt`.
    ///
    /// **Unlike `NewChoiceField::sorted`, which SORTS THE ARRAY.** Same
    /// word, two builders, and until `Pass 308.8` two different meanings —
    /// which cost a consuming shell an hour and produced request `G026`. They
    /// agree now in the case that matters: setting this **together with
    /// [`Self::options`]** sorts the supplied list, exactly as placement does,
    /// and reports it in [`FieldEditOutcome::options_sorted`].
    ///
    /// Setting it ALONE still reorders nothing, and the paragraph below is why
    /// — that was always the case it was written about.
    ///
    /// Table 230 is explicit that this is *"intended for use by writers, not
    /// by readers"* and that conforming readers *"shall display the options
    /// in the order in which they occur in the `Opt` array"*. So setting it
    /// does not reorder anything and pdfcer does not reorder anything: it is
    /// a statement about provenance. Setting it while leaving `/Opt`
    /// unsorted makes the file say something untrue, which is why
    /// `EditSession::edit_field` discloses that combination rather than
    /// silently sorting on the operator's behalf.
    pub sort: Option<bool>,
    /// `/Opt` (`/Ch` only) — the complete option list, REPLACING the
    /// existing one.
    ///
    /// Replace rather than merge, because a merge has no defined meaning
    /// for a list whose order is significant (Table 230's display rule
    /// above). A caller that wants to add one option sends the whole list
    /// with one more in it, which is also exactly what a properties pane
    /// holds.
    pub options: Option<Vec<ChoiceOption>>,
    /// `/Q` — the **quadding**, i.e. how the field's text is justified
    /// within its box (ISO 32000-1 §12.7.3.3 Table 222; PDF 2.0 Table 228):
    /// `0` left, `1` centred, `2` right.
    ///
    /// `Some(None)` REMOVES the key — distinct from writing `Some(Some(0))`,
    /// which states left explicitly. The same three-state shape
    /// [`Self::max_len`] uses, and for the same reason: absent and
    /// explicitly-default are different facts about a file and a round trip
    /// must preserve which one it met.
    ///
    /// ⚠ **Removing it does not mean LEFT, it means INHERIT.** `/Q` is
    /// inheritable (§12.7.3.2), resolved own → ancestors → `/AcroForm` → `0`,
    /// so a field under a parent carrying `/Q 1` goes back to **centred**.
    /// Table 222's default of left applies only when nothing above it states
    /// one. `EditSession::inherited_quadding` is what the redraw resolves it
    /// through.
    ///
    /// # Read-without-write until 2026-09-08
    ///
    /// `forms::Field::quadding` has been readable since the forms layer
    /// shipped and **nothing could write it** — a shell could show that a
    /// field was centred and offer no way to left-align it. Acrobat exposes
    /// this on every text and choice field.
    ///
    /// Values outside `0..=2` are **refused by name**
    /// (`EditError::QuaddingInvalid`) rather than clamped: Table 222
    /// defines exactly three, a fourth is not a justification pdfcer can
    /// name, and clamping 7 to 2 would silently right-align a field the
    /// caller meant to do something else with.
    pub quadding: Option<Option<i64>>,
    /// `/DV` — the field's **default value**, the one
    /// `EditSession::reset_form` restores.
    ///
    /// `Some(None)` removes it, which makes a reset CLEAR the field
    /// (`reset_form` already reads `/DV` and removes `/V` where there is
    /// none). `Some(Some(text))` sets it.
    /// When an ancestor sets `/DV` (§12.7.3.1), removal would inherit it, so
    /// `Some(None)` writes the empty value instead (`/Off` for a button, an
    /// empty string otherwise) and `default_value` reads back as that.
    ///
    /// # Why this matters more than it looks
    ///
    /// `/DV` was readable and unwritable, so **`reset_form` could only ever
    /// restore defaults some other application had authored**. A form pdfcer
    /// built from scratch reset every field to empty regardless of what the
    /// author intended, and there was no way to say otherwise.
    ///
    /// Written as a text string for `/Tx` and `/Ch`, and as a **name** for a
    /// `/Btn` — Table 228's `/DV` takes the same type as `/V`, which is a
    /// name for a button (its on-state or `/Off`) and a string elsewhere.
    /// Writing a string onto a check box would produce a default no reader
    /// could match against an appearance state.
    pub default_value: Option<Option<String>>,
    /// `/DV` as a **selection** on a choice field: each item matched against
    /// `/Opt` (the edit's own list when it supplies one) by export then
    /// display value, and written as the export value, as
    /// `EditSession::set_choice_value` writes `/V`. A MultiSelect field
    /// gets an array (Table 231); any other a single string.
    ///
    /// Takes precedence over [`Self::default_value`] when both are set; the
    /// builders clear one when setting the other. An empty list removes the
    /// default as [`Self::clearing_default_value`] does. Refused, before
    /// anything is written, on a non-choice field
    /// (`EditError::FieldPropertyTypeMismatch`), with several items on a
    /// single-select field (`EditError::ChoiceRequiresMultiSelect`), and
    /// with an item no option matches unless the field is an editable combo
    /// box (`EditError::ChoiceValueNotInOptions`).
    pub default_selections: Option<Vec<String>>,
    /// `Ff` bit 3 — **NoExport**: the field's value is not submitted by a
    /// `SubmitForm` action (§12.7.4.1 Table 226).
    pub no_export: Option<bool>,
    /// `Ff` bit 21 — **FileSelect**: the text field's value is a **file
    /// path** to be submitted, not literal text (§12.7.4.3 Table 228).
    ///
    /// Read-without-write until now: `FieldFlags::FILE_SELECT` was consulted
    /// only to REFUSE a comb and to disclose a submit hazard, and nothing
    /// could set it.
    ///
    /// ⚠️ A file-select field is a **submit hazard** — activating a form that
    /// contains one can send a local file. pdfcer discloses that where it
    /// already did; setting the flag does not change what a submit does, it
    /// changes what the field IS.
    pub file_select: Option<bool>,
    /// `Ff` bit 23 — **DoNotSpellCheck** (Table 228 for `/Tx`, Table 230 for
    /// an editable `/Ch`).
    ///
    /// Its own read-model doc said *"nothing in pdfcer consumes this flag
    /// yet"*. Nothing wrote it either. Advisory to the reader; pdfcer neither
    /// spell-checks nor renders differently for it.
    pub no_spell_check: Option<bool>,
    /// `Ff` bit 24 — **DoNotScroll**: text that overflows the box is
    /// **clipped rather than scrolled** (Table 228).
    ///
    /// Had **zero references** outside the read model. Advisory to the
    /// reader, and worth setting on a field whose box was sized deliberately.
    pub no_scroll: Option<bool>,
    /// `Ff` bit 27 — **CommitOnSelChange**: a choice field commits its value
    /// the moment the selection changes, rather than on losing focus
    /// (Table 230).
    ///
    /// Also had zero references outside the read model. Meaningful only on a
    /// `/Ch`; harmless elsewhere, and pdfcer does not gate it by type because
    /// Table 230 does not make it invalid to carry — the same posture the
    /// other advisory flags take.
    pub commit_on_sel_change: Option<bool>,
    /// `/TM` — the field's **mapping name**: the name used when exporting
    /// form data, in place of the fully-qualified field name (§12.7.4.1
    /// Table 226).
    ///
    /// `Some(None)` removes it, so the export reverts to the field's own
    /// name. Read-without-write until now.
    ///
    /// It is what an export actually keys on, so a form whose field names
    /// are structural (`section2.row[3].qty`) can present stable, meaningful
    /// keys to whatever consumes the data — and changing it changes the
    /// exported payload without changing anything visible on the page.
    pub mapping_name: Option<Option<String>>,
    /// `/DA` — the font, size and colour the field's **variable text** is
    /// drawn in (§12.7.3.3).
    ///
    /// # The last of the four, and the one that needed `/DR`
    ///
    /// `Field::default_appearance` has been readable since the forms layer
    /// shipped and **nothing could write it**; worse, the value pdfcer wrote
    /// at creation was **hard-coded** `/Helv 0 Tf 0 g`, so every field pdfcer
    /// authored was black Helvetica auto-sized and there was no way to say
    /// otherwise. Acrobat exposes all three on a field's Appearance tab.
    ///
    /// This one lagged the other three because it is the only one that needs
    /// a **resource** to exist: `/DA` names a font by a key that must resolve
    /// in `/AcroForm` `/DR` `/Font`. `FieldFont::Standard` makes pdfcer
    /// author it; `FieldFont::Resource` makes pdfcer check it and refuse.
    ///
    /// Setting this **regenerates the appearance**, because the baked stream
    /// carries the old face at the old size — writing `/DA` alone would leave
    /// the field claiming one thing and drawing another.
    pub appearance: Option<FieldAppearance>,
}

impl FieldEdit {
    /// An edit that changes nothing. Chain `with_*` calls onto it.
    ///
    /// # Why a builder and not a struct literal
    ///
    /// [`FieldEdit`] is `#[non_exhaustive]`, so a caller outside this crate
    /// cannot write `FieldEdit { .. }` at all. That is deliberate — this
    /// struct will gain properties, and a struct literal in a consuming crate
    /// would fail to compile every time it does. The cost is that
    /// construction has to go through something, and these are that
    /// something. Same arrangement as `RenderOptions` and the five `New*`
    /// field specs.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Set `/TU`, the accessibility name (R105).
    /// [`TooltipChoice::Declined`] REMOVES an existing one.
    #[must_use]
    pub fn with_tooltip(mut self, tooltip: TooltipChoice) -> Self {
        self.tooltip = Some(tooltip);
        self
    }

    /// Set `/Ff` bit 2 — the field must have a value at submit.
    #[must_use]
    pub const fn with_required(mut self, required: bool) -> Self {
        self.required = Some(required);
        self
    }

    /// Set `/Ff` bit 1 — the value may not be changed by the operator.
    #[must_use]
    pub const fn with_read_only(mut self, read_only: bool) -> Self {
        self.read_only = Some(read_only);
        self
    }

    /// Set `/Ff` bit 13 (`/Tx` only) — accept multiple lines.
    #[must_use]
    pub const fn with_multiline(mut self, multiline: bool) -> Self {
        self.multiline = Some(multiline);
        self
    }

    /// Set `/Ff` bit 14 (`/Tx` only) — echo the value as bullets.
    #[must_use]
    pub const fn with_password(mut self, password: bool) -> Self {
        self.password = Some(password);
        self
    }

    /// Set `/Ff` bit 25 (`/Tx` only) — lay the value out in equal cells.
    /// Gated by Table 228 against the RESULTING field, not this call.
    #[must_use]
    pub const fn with_comb(mut self, comb: bool) -> Self {
        self.comb = Some(comb);
        self
    }

    /// Set `/MaxLen` (`/Tx` only). `None` REMOVES it.
    #[must_use]
    pub const fn with_max_len(mut self, max_len: Option<i64>) -> Self {
        self.max_len = Some(max_len);
        self
    }

    /// Set `/Ff` bit 15 (radio only) — the selected button cannot be
    /// clicked off.
    #[must_use]
    pub const fn with_no_toggle_to_off(mut self, value: bool) -> Self {
        self.no_toggle_to_off = Some(value);
        self
    }

    /// Set `/Ff` bit 26 (radio only) — same-named radios move together.
    #[must_use]
    pub const fn with_radios_in_unison(mut self, value: bool) -> Self {
        self.radios_in_unison = Some(value);
        self
    }

    /// Set `/Ff` bit 18 (`/Ch` only) — a drop-down rather than a list box.
    #[must_use]
    pub const fn with_combo(mut self, combo: bool) -> Self {
        self.combo = Some(combo);
        self
    }

    /// Set `/Ff` bit 19 (`/Ch` only) — the operator may type a value not in
    /// the list. Table 230 permits this only alongside `Combo`.
    #[must_use]
    pub const fn with_editable(mut self, editable: bool) -> Self {
        self.editable = Some(editable);
        self
    }

    /// Set `/Ff` bit 22 (`/Ch` only) — more than one option may be selected.
    #[must_use]
    pub const fn with_multi_select(mut self, value: bool) -> Self {
        self.multi_select = Some(value);
        self
    }

    /// Set `/Ff` bit 20 (`/Ch` only) — record that the WRITER sorted `/Opt`.
    /// Sorts nothing; see the field's documentation.
    #[must_use]
    pub const fn with_sort(mut self, sort: bool) -> Self {
        self.sort = Some(sort);
        self
    }

    /// Replace `/Opt` (`/Ch` only) with this complete option list.
    #[must_use]
    pub fn with_options(mut self, options: Vec<ChoiceOption>) -> Self {
        self.options = Some(options);
        self
    }

    /// Set `/Q` — 0 left, 1 centred, 2 right (§12.7.3.3 Table 222).
    ///
    /// Validated at APPLY time, not here, so the refusal carries the field
    /// name and arrives through the same `Result` as every other refusal.
    #[must_use]
    pub fn with_quadding(mut self, q: i64) -> Self {
        self.quadding = Some(Some(q));
        self
    }

    /// REMOVE `/Q`, so the field INHERITS one again (§12.7.3.2) — its
    /// nearest ancestor's, else the `/AcroForm`'s, else Table 222's default of
    /// left. Not the same as setting `0`.
    ///
    /// Distinct from `with_quadding(0)`: that states left explicitly, this
    /// says the file is silent. A round trip must preserve which it met.
    #[must_use]
    pub fn clearing_quadding(mut self) -> Self {
        self.quadding = Some(None);
        self
    }

    /// Set `/DV`, the value `EditSession::reset_form` restores.
    #[must_use]
    pub fn with_default_value(mut self, v: impl Into<String>) -> Self {
        self.default_value = Some(Some(v.into()));
        self.default_selections = None;
        self
    }

    /// Set a choice field's `/DV` to a selection — several items on a
    /// MultiSelect list box. See [`Self::default_selections`].
    ///
    /// ```
    /// use pdfcer_forms::verbs::field_edit_types::FieldEdit;
    /// let edit = FieldEdit::new().with_default_selections(["a", "c"]);
    /// assert_eq!(edit.default_selections, Some(vec!["a".to_owned(), "c".to_owned()]));
    /// ```
    #[must_use]
    pub fn with_default_selections<I, S>(mut self, items: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.default_selections = Some(items.into_iter().map(Into::into).collect());
        self.default_value = None;
        self
    }

    /// REMOVE `/DV`, so a reset CLEARS the field rather than restoring a
    /// value.
    #[must_use]
    pub fn clearing_default_value(mut self) -> Self {
        self.default_value = Some(None);
        self.default_selections = None;
        self
    }

    /// Set or clear `Ff` bit 3 — NoExport (§12.7.4.1 Table 226).
    #[must_use]
    pub fn with_no_export(mut self, on: bool) -> Self {
        self.no_export = Some(on);
        self
    }

    /// Set `/DA` — the font, size and colour of the field's variable text.
    #[must_use]
    pub fn with_appearance(mut self, appearance: FieldAppearance) -> Self {
        self.appearance = Some(appearance);
        self
    }

    /// Set or clear `Ff` bit 21 — FileSelect.
    #[must_use]
    pub fn with_file_select(mut self, on: bool) -> Self {
        self.file_select = Some(on);
        self
    }

    /// Set or clear `Ff` bit 23 — DoNotSpellCheck.
    #[must_use]
    pub fn with_no_spell_check(mut self, on: bool) -> Self {
        self.no_spell_check = Some(on);
        self
    }

    /// Set or clear `Ff` bit 24 — DoNotScroll.
    #[must_use]
    pub fn with_no_scroll(mut self, on: bool) -> Self {
        self.no_scroll = Some(on);
        self
    }

    /// Set or clear `Ff` bit 27 — CommitOnSelChange.
    #[must_use]
    pub fn with_commit_on_sel_change(mut self, on: bool) -> Self {
        self.commit_on_sel_change = Some(on);
        self
    }

    /// Set `/TM`, the mapping name used when exporting form data.
    #[must_use]
    pub fn with_mapping_name(mut self, name: impl Into<String>) -> Self {
        self.mapping_name = Some(Some(name.into()));
        self
    }

    /// REMOVE `/TM`, so an export reverts to the field's own name.
    #[must_use]
    pub fn clearing_mapping_name(mut self) -> Self {
        self.mapping_name = Some(None);
        self
    }
}

/// What `EditSession::edit_field` changed, and everything about it the
/// operator must be told (rule 4).
#[derive(Debug, Clone, PartialEq, Default)]
#[non_exhaustive]
pub struct FieldEditOutcome {
    /// The field's fully-qualified name, echoed.
    pub name: String,
    /// `/Ff` before the edit.
    pub flags_before: u32,
    /// `/Ff` after it. Equal to `flags_before` when the edit touched no flag.
    pub flags_after: u32,
    /// How many widgets share this field — the blast radius of a field-scope
    /// change, and the number that makes "I changed one field" mean "three
    /// things on screen look different".
    pub widgets_affected: usize,
    /// Whether the appearance streams were rebuilt.
    pub appearance_regenerated: bool,
    /// The disclosure owed when a property was written and the pixels did
    /// not change: a `/DA` edit on a check box or radio button, whose
    /// artwork pdfcer draws as shapes rather than from `/DA`. `None` when the
    /// edit was drawn, or needed no redraw.
    pub appearance_stale: Option<String>,
    /// **The stored value no longer fits the field**, and pdfcer did not
    /// change it.
    ///
    /// # Why this is disclosed rather than repaired, and rather than refused
    ///
    /// Acrobat performs three edits of this shape SILENTLY, leaving the file
    /// inconsistent with no warning: shortening `/MaxLen` below the current
    /// value, removing a choice option that is currently selected, and
    /// changing a check box's export value while it is checked (the box then
    /// renders unchecked, because a viewer compares `/V` against the on-state
    /// name and finds no match).
    ///
    /// pdfcer neither copies that silence nor refuses the edit. Refusing would
    /// make a legitimate operation impossible — shortening a limit *is* a
    /// thing an author does, and the old value is the author's problem to
    /// resolve, not pdfcer's to decide. Repairing would be pdfcer inventing
    /// document state: truncating someone's data, or re-pointing a selection
    /// at an option they did not choose. So the edit happens, the value is
    /// left alone, and the operator is told exactly what no longer fits.
    pub value_no_longer_fits: Option<String>,
    /// The tooltip was declined, so any existing `/TU` was removed (R105).
    pub tooltip_removed: bool,
    /// `Sort` was set on a field whose `/Opt` is not in sorted order.
    ///
    /// Table 230 makes `Sort` a claim about what the WRITER did, and readers
    /// *"shall display the options in the order in which they occur"*. So a
    /// set `Sort` over an unsorted `/Opt` is a file that says something
    /// untrue. pdfcer does not sort on the operator's behalf — that would
    /// silently reorder a list whose order the standard makes significant —
    /// so it says so instead.
    pub sort_claim_unmet: bool,
    /// Whether pdfcer REORDERED the `/Opt` list this edit supplied, because
    /// the edit set [`FieldEdit::sort`] in the same command (`Pass 308.8`).
    ///
    /// A reorder is the one thing this verb does that the caller cannot see by
    /// looking at what it sent, so it is stated rather than left to be
    /// discovered — the same reason [`Self::sort_claim_unmet`] exists for the
    /// combination that is NOT sorted.
    ///
    /// `false` when the list was already in order, when no list was supplied,
    /// or when the edit did not set the flag: in all three cases nothing moved.
    pub options_sorted: bool,
    /// The edit set `Password` (§12.7.4.3 Table 228, bit 14) on a field
    /// whose own `/V` held a value, and that value was **removed**: a
    /// password field keeps no stored value, as with
    /// `EditSession::fill_text_field`. The appearance keeps one `*` per
    /// character.
    pub password_value_removed: bool,
    /// What the redrawn appearance decided (rule 4).
    pub layout: LayoutDisclosure,
}
