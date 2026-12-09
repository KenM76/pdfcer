//! What the `/AA` script and button-action verbs did.

use super::{ButtonAction, HideDisclosure, SubmitDisclosure};

/// What one `/AA` script verb did, and everything about it the operator must
/// be told (`Pass 308.6`, request `G024`).
///
/// # Why this returns a struct rather than `()`
///
/// Three of these are facts pdfcer knows and the operator cannot see: that a
/// script was **displaced**, that a keystroke filter was written **beside**
/// the format they asked for, and that the document's calculation ORDER
/// changed. None is an error; none is discoverable from the result of a
/// successful call. That combination is what a disclosure is for (rule 4).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct FieldScriptChange {
    /// The fully-qualified field name, echoed.
    pub name: String,
    /// Which `/AA` key was written, as
    /// [`Trigger::token`](crate::form_script::Trigger::token).
    pub trigger: &'static str,
    /// What was there before, classified — `None` when the entry was absent.
    ///
    /// **The disclosure that matters most.** A field whose `/F` is
    /// [`ScriptClass::Custom`](crate::form_script::ScriptClass::Custom) is
    /// carrying a script pdfcer cannot describe, and an operator who opened a
    /// dialog to change the decimal places has not asked to delete somebody
    /// else's code. pdfcer does not refuse — the operator may genuinely mean
    /// it — but it says what it displaced, so a shell can ask first.
    pub replaced: Option<crate::form_script::ScriptClass>,
    /// What is there now. `None` when the entry was cleared.
    pub applied: Option<crate::form_script::ScriptClass>,
    /// Whether the paired `AF*_Keystroke` filter in `/AA` `/K` was written or
    /// removed alongside a format.
    ///
    /// Acrobat's Format tab emits **two** scripts; a file with one and not the
    /// other is not one Acrobat authored. See
    /// [`emit::keystroke_twin`](crate::form_script::emit::keystroke_twin).
    pub keystroke_paired: bool,
    /// What happened to the AcroForm `/CO` calculation-order array, when the
    /// verb touched it.
    pub calculation_order: Option<CalcOrderChange>,
}

/// What a calculation edit did to the document's `/CO` array (§12.7.3).
///
/// # Why `/CO` is part of this verb and not a separate one
///
/// A calculate action that is not in `/CO` is a calculation Acrobat will not
/// run, or will run in the wrong order. Writing `/AA` `/C` and stopping would
/// produce a field that looks calculated in every inspector and computes
/// nothing — the exact shape of defect `Pass 308.4` and `Pass 308.5` closed on
/// other keys, which is why it is not being left for a later request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct CalcOrderChange {
    /// The field's 0-based position in `/CO` after the edit, when it is in it.
    pub position: Option<usize>,
    /// How many entries `/CO` holds afterwards.
    pub entries: usize,
    /// Whether the document had no `/CO` before and now has one.
    ///
    /// Worth disclosing because it changes a document-wide property: a form
    /// with no calculation order acquires one, and every later calculation is
    /// ordered relative to this field.
    pub array_created: bool,
    /// Whether `/CO` was removed entirely, because clearing this calculation
    /// emptied it.
    ///
    /// pdfcer does not leave an empty `/CO` behind — the delete path has never
    /// *created* one (its prune is an `and_then` over the original), and a
    /// document that never had the array should not keep an empty one it
    /// gained and lost.
    pub array_removed: bool,
    /// **The order is APPEND, and Acrobat's own is not reproducible.**
    ///
    /// `Acrobat_Features/forms__calculation_validation_javascript.md` records
    /// that Acrobat silently reorders `/CO` on edit and advises re-checking
    /// before distributing — there is no documented rule to match. So pdfcer
    /// appends deterministically and says so, which is a divergence upward
    /// rather than a parity gap. If this field must compute before another,
    /// reorder deliberately.
    pub appended_at_end: bool,
}

/// What `EditSession::set_button_action` did (`Pass 182.0`).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ButtonActionChange {
    /// The field whose widget was changed.
    pub name: String,
    /// The action the widget carried BEFORE, described in one word
    /// (`"ResetForm"`, `"JavaScript"`, …), or `None` if it had none.
    ///
    /// # Why a description rather than a [`ButtonAction`](crate::field_action::ButtonAction)
    ///
    /// The button may have carried an action pdfcer cannot author and would
    /// not choose to — a submit, a launch, a script. Returning
    /// `Option<ButtonAction>` would make that inexpressible and force a
    /// replaced JavaScript action to be reported as `None`, i.e. as *"there
    /// was nothing there"*. A shell overwriting somebody else's form needs to
    /// know it destroyed a script, even though pdfcer will not write one back.
    pub replaced: Option<String>,
    /// The action in force afterwards, or `None` if it was removed.
    pub applied: Option<ButtonAction>,
    /// **What the button would send, if the action is a submit** — computed
    /// against the document as it stands at the moment of authoring
    /// (`Pass 183.0`).
    ///
    /// `Some` exactly when [`Self::applied`] is a
    /// [`ButtonAction::SubmitForm`](crate::field_action::ButtonAction::SubmitForm). See [`SubmitDisclosure`](crate::field_action::SubmitDisclosure) for why this is
    /// the safeguard rather than an extra.
    ///
    /// # It is a snapshot, and saying so is part of the disclosure
    ///
    /// The include set is computed from the fields that exist *now*. Adding a
    /// field later widens what a `SubmitScope::All` button sends, without
    /// touching the button. That is the standard's design, not pdfcer's, and a
    /// shell that caches this string across edits will show a stale one.
    pub submit: Option<SubmitDisclosure>,
    /// **What the button would hide or show**, if the action is a `/Hide`
    /// (`Pass 183.1`).
    ///
    /// `Some` exactly when [`Self::applied`] is a
    /// [`ButtonAction::SetHidden`](crate::field_action::ButtonAction::SetHidden). See [`HideDisclosure`](crate::field_action::HideDisclosure).
    pub hide: Option<HideDisclosure>,
}
