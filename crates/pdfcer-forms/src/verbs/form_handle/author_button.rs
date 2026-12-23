//! Adding radio buttons and push buttons on [`FormsMut`].

use super::prelude::*;
use super::{FormsHost, FormsMut};

impl<H: FormsHost> FormsMut<'_, H> {
    /// Add one member to a **radio group** (§12.7.4.2.1), creating the group
    /// if this is its first member.
    ///
    /// # The group is the merge primitive, not a radio feature
    ///
    /// This function contains no code that knows what a radio group is beyond
    /// setting `/Ff` bit 16 and drawing a round widget. Grouping comes
    /// entirely from F1's [`resolve_field_path`](pdfcer_forms::forms_author::resolve_field_path): a second call
    /// with the same `name` resolves to
    /// [`FieldPath::Terminal`](pdfcer_forms::forms_author::FieldPath::Terminal) and merges,
    /// promoting the field from Shape A to Shape B exactly as a repeated
    /// check box does. Decision 020 requires this specifically — a
    /// radio-specific grouping path would be a second mechanism for what
    /// §12.7.3.2 already says a shared name means.
    ///
    /// Mutual exclusion likewise needs nothing here:
    /// [`Self::set_button_state`] already sets each widget's `/AS` to the
    /// requested state if that widget offers it and `/Off` otherwise, which
    /// **is** radio behaviour. Authoring a real group is enough to make the
    /// existing, unmodified fill path behave correctly.
    ///
    /// # What this refuses, and why each refusal exists
    ///
    /// - **A different field type under the name** — F1's collision rule,
    ///   and buttons compare KIND, so a check box cannot join a radio group
    ///   (they disagree about whether widgets toggle independently).
    /// - **A duplicate export value** without `RadiosInUnison`
    ///   (`EditError::RadioExportValueTaken`) — members are identified by
    ///   that string alone.
    /// - **A group whose states are positional `/Opt`**
    ///   (`EditError::RadioGroupUsesPositionalOpt`) — decision 020 §8.3.
    ///   Unreachable on pdfcer-authored groups, which are always named.
    ///
    /// # Errors
    ///
    /// The three above, plus everything
    /// `EditSession::field_authoring_preflight` raises: an empty name, an
    /// undecided `/TU` (R105), a degenerate `/Rect`, a hybrid-XFA document,
    /// and the encryption, **strict** certification and `/Size` guards.
    /// `Off` as an export value is refused through
    /// `EditError::CheckBoxOnStateInvalid` — the same reserved-name rule,
    /// shared rather than duplicated. A `selected` member joining an existing
    /// group also returns whatever [`Self::set_button_state`] refuses (e.g.
    /// `EditError::FieldNotFillable` on a read-only group).
    ///
    /// Atomic: `Err` means the session is unchanged, and `Ok` is one undo
    /// entry even when joining a group also re-points its selection.
    pub fn add_radio_button(
        &mut self,
        spec: &NewRadioButton,
    ) -> Result<FieldAuthorOutcome, H::Error> {
        Ok(crate::verbs::author_button::add_radio_button(
            self.session,
            spec,
        )?)
    }

    /// Create a **push button** on a page (§12.7.4.2.2), returning the new
    /// field's object id.
    ///
    /// Completes the `/FT /Btn` family: check box, radio button and now push
    /// button are the three kinds §12.7.4.2.1 distinguishes by `/Ff` bits
    /// 16 and 17, and this is the last of them pdfcer could not author.
    ///
    /// # What makes this structurally unlike the other two buttons
    ///
    /// [`NewPushButton`] documents the value-less-ness at length; the parts
    /// that show up as CODE here are:
    ///
    /// - **No `/V`, no `/DV`, no `/AS` is written** — not "written as `Off`",
    ///   absent. §12.7.4.2.2: a push button *"shall not use the `V` and `DV`
    ///   entries"*.
    /// - **`/AP` `/N` is a reference to a stream**, not a sub-dictionary of
    ///   state names. One appearance, because there are no states.
    /// - **The merge branch strips nothing.** A check-box merge removes `/V`
    ///   and `/AS` from the incoming widget because the value belongs to the
    ///   field; there is no value here, so a second widget carries only its
    ///   own look — its own `/Rect`, its own `/MK`, its own `/AP` — and that
    ///   is the whole of it.
    ///
    /// # A merged widget gets its OWN caption, and that is deliberate
    ///
    /// `/MK` is a widget key (Table 189), so a second `add_push_button` with
    /// the same name gives the second view its own `/CA` rather than sharing
    /// the first's. That is the honest reading of where the key lives, and it
    /// is also useful: one field, one action, two plates that can read
    /// *Submit* in the header and *Send* in the footer.
    ///
    /// It is worth stating because it differs from the on-state case, where a
    /// merged check box deliberately does NOT get its own state name — there,
    /// the widgets are views of one exported value and must agree; here they
    /// are views of one action and need not.
    ///
    /// # Errors
    ///
    /// A [`VarTextError`](crate::vartext::VarTextError) from the caption
    /// generator, plus every refusal from
    /// `EditSession::field_authoring_preflight` — an empty name, an undecided
    /// `/TU` (R105), a degenerate `/Rect`, a hybrid-XFA document, a name held
    /// by a different field type or by a grouping node, and the encryption,
    /// strict-certification and `/Size` guards.
    ///
    /// There is deliberately **no refusal specific to this type**. The one
    /// nonsensical state — a `Required` push button — is unrepresentable
    /// rather than rejected; see [`NewPushButton`].
    pub fn add_push_button(
        &mut self,
        spec: &NewPushButton,
    ) -> Result<FieldAuthorOutcome, H::Error> {
        Ok(crate::verbs::author_button::add_push_button(
            self.session,
            spec,
        )?)
    }
}
