//! Button actions and field format, validation and calculation scripts on [`FormsMut`].

use super::FormsMut;
use crate::edit::*;

impl FormsMut<'_> {
    /// Set or clear a field's **format** script — `/AA` `/F`, plus the paired
    /// `AF*_Keystroke` filter in `/AA` `/K` (`Pass 308.6`, request `G024`).
    ///
    /// `None` clears both. The helper is one of
    /// [`FormatHelper`](crate::form_script::FormatHelper)'s six variants —
    /// **there is no `&str`-taking route into `/AA`**, and that is the
    /// property rather than a limitation: an operator cannot ask pdfcer for a
    /// script pdfcer cannot also read back and describe.
    ///
    /// # The pair is written here, not left to the caller
    ///
    /// Acrobat's Format tab emits two scripts — the display formatter into
    /// `/F` and an input filter of the same family into `/K`, carrying the
    /// same arguments. A file with one and not the other is not one Acrobat
    /// authored, and the next person to open its Format dialog sees a format
    /// with no input filter. That is a property of what a conforming producer
    /// owes, not a choice a shell should have to know about, so it lives here.
    /// [`FieldScriptChange::keystroke_paired`] says it happened.
    ///
    /// # A format NEVER touches `/V`
    ///
    /// `AFNumber_Format` makes `1234.56` read as `$1,234.56`; the stored value
    /// is still `1234.56`. [`form_script::format`](crate::form_script::format)
    /// is display-only by design and this verb is a new chance to break that,
    /// so it writes `/AA` and nothing else. A shell showing a formatted value
    /// owes the operator the stored one beside it whenever they differ — the
    /// *"inference the operator cannot see"* half of rule 4.
    ///
    /// # Errors
    ///
    /// [`EditError::FieldScriptWrongFieldType`] for any kind but a text field
    /// or a **combo** choice field; plus the encryption and certification
    /// guards.
    pub fn set_field_format(
        &mut self,
        fqn: &str,
        helper: Option<crate::form_script::FormatHelper>,
    ) -> Result<FieldScriptChange, EditError> {
        Ok(pdfcer_forms::verbs::set_field_format(
            self.session,
            fqn,
            helper,
        )?)
    }

    /// Set or clear a field's **validate** script — `/AA` `/V` (`Pass 308.6`).
    ///
    /// The only authorable validation is
    /// [`AdvisoryHelper::RangeValidate`](crate::form_script::AdvisoryHelper::RangeValidate).
    ///
    /// # pdfcer writes a constraint it will not ENFORCE, deliberately
    ///
    /// Decision 009 §6 classifies validation as advisory: pdfcer's fills are
    /// operator-reviewed, so a range is **disclosed**, never used to reject
    /// input. Writing one is therefore authoring a constraint for *other*
    /// readers — which is exactly what an operator building a form for
    /// distribution is asking for, and is not a promise pdfcer itself starts
    /// keeping.
    ///
    /// # Errors
    ///
    /// [`EditError::FieldScriptNotEmittable`] for
    /// [`AdvisoryHelper::Keystroke`](crate::form_script::AdvisoryHelper::Keystroke):
    /// the classifier keeps such a helper's name and discards its arguments,
    /// so re-emitting it would drop the filter while reporting success. Set the
    /// format instead, which writes the matching filter as a pair. Plus
    /// [`EditError::FieldScriptWrongFieldType`] and the usual guards.
    pub fn set_field_validation(
        &mut self,
        fqn: &str,
        helper: Option<crate::form_script::AdvisoryHelper>,
    ) -> Result<FieldScriptChange, EditError> {
        Ok(pdfcer_forms::verbs::set_field_validation(
            self.session,
            fqn,
            helper,
        )?)
    }

    /// Set or clear a field's **calculate** script — `/AA` `/C`, **and its
    /// entry in the AcroForm `/CO` calculation order** (`Pass 308.6`).
    ///
    /// # `/CO` is part of this verb, not a later one
    ///
    /// A calculate action absent from `/CO` is a calculation Acrobat will not
    /// run, or will run in the wrong order. Writing `/AA` `/C` alone would
    /// produce a field that looks calculated in every inspector and computes
    /// nothing — the same shape of defect `Pass 308.4` and `Pass 308.5` closed
    /// on `/Q` and `/MK` `/R`, and not one to ship a third time on purpose.
    /// Set appends and clear prunes; [`CalcOrderChange`] reports both, plus
    /// whether the array was created or removed.
    ///
    /// # Errors
    ///
    /// [`EditError::FieldScriptOperandUnusable`] when an operand names no
    /// field, or names a grouping node — refused at author time because a
    /// calculation that names something else contributes zero, and a total
    /// missing an operand is wrong rather than approximate. Plus
    /// [`EditError::FieldScriptWrongFieldType`] and the usual guards.
    pub fn set_field_calculation(
        &mut self,
        fqn: &str,
        helper: Option<crate::form_script::CalcHelper>,
    ) -> Result<FieldScriptChange, EditError> {
        Ok(pdfcer_forms::verbs::set_field_calculation(
            self.session,
            fqn,
            helper,
        )?)
    }

    /// **Give a push button an action, or take one away** — as one undoable
    /// command (`Pass 182.0`; the non-JavaScript action set, `Pass 183.0`).
    ///
    /// # This moves a deliberate boundary, on two operator rulings
    ///
    /// `add_push_button` has always authored a button that does nothing, and
    /// `push_button_inert` says so on every creation. That was decision 009
    /// posture A: `/A` reaches launch actions, network submits, embedded-file
    /// opens and JavaScript, and pdfcer authored **none** of them.
    ///
    /// - 2026-08-30: *"a reset button should actually reset."* →
    ///   [`ButtonAction::ResetForm`].
    /// - 2026-08-30, later the same day: *"make the submit and other options
    ///   that don't need javascript available for buttons with the safeguards
    ///   like we had planned."* → [`ButtonAction::SubmitForm`],
    ///   [`ButtonAction::GoToPage`], [`ButtonAction::Named`],
    ///   [`ButtonAction::Uri`].
    ///
    /// **"The safeguards like we had planned"** is a reference to a written
    /// plan, not a general instruction, and it resolves to specific things:
    /// the destination is disclosed in full, the payload is disclosed at all
    /// (which Acrobat never does), and every non-conforming or undecidable
    /// input is **refused by name** rather than written. All three are below.
    ///
    /// # Nothing here goes anywhere
    ///
    /// This writes a declaration into a file. `pdfcer-core` has no network
    /// code, cannot acquire any, and fires no trigger — authoring a submit and
    /// honouring one are different features, in different crates, under
    /// different rules. The whole safeguard available at *authoring* time is
    /// telling the truth about what was written, which is
    /// [`ButtonActionChange::submit`].
    ///
    /// # On an EXISTING button, deliberately
    ///
    /// `crate::annot_author::NewPushButton` is untouched: creation still
    /// authors an inert button. Giving a button behaviour is a separate,
    /// named, undoable act a shell has to go out of its way to call. A button
    /// that gained an action as a side effect of being drawn is precisely what
    /// posture A protects against, and this is not that.
    ///
    /// # `None` removes an action, including one pdfcer would not write
    ///
    /// The half a form editor needs when it opens somebody else's document
    /// and wants the button inert. [`ButtonActionChange::replaced`] names what
    /// was there — including a script — because a shell overwriting another
    /// tool's form should know it destroyed one, even though pdfcer will not
    /// write one back.
    ///
    /// # Errors
    ///
    /// Every check runs **before anything is written**, the same discipline
    /// [`Self::reset_form`] uses, so a refusal never leaves a half-authored
    /// button behind.
    ///
    /// - [`EditError::FieldNotFound`] — no such field, or a named reset or
    ///   submit target that does not exist. A button pointing at a missing
    ///   field does less than it says, and the operator finds out by clicking
    ///   it somewhere else.
    /// - [`EditError::ButtonActionWrongFieldType`] — the field is not a push
    ///   button.
    /// - [`EditError::ButtonActionDestination`] — a submit or URI destination
    ///   pdfcer cannot state unambiguously (relative, non-ASCII, empty).
    /// - [`EditError::ButtonActionSubmitFlags`] — a Table 237 gate the type
    ///   system could not close.
    /// - [`EditError::ButtonActionHideNoTargets`] /
    ///   [`EditError::ButtonActionHideTargetNotTerminal`] — a hide action with
    ///   no target, or one naming a grouping node whose meaning Table 210
    ///   leaves undefined.
    /// - [`EditError::PageOutOfRange`] — a `GoToPage` index past the end.
    /// - The encryption and certification guards.
    pub fn set_button_action(
        &mut self,
        fqn: &str,
        action: Option<ButtonAction>,
    ) -> Result<ButtonActionChange, EditError> {
        Ok(pdfcer_forms::verbs::set_button_action(
            self.session,
            fqn,
            action,
        )?)
    }
}
