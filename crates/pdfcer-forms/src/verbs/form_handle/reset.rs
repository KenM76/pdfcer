//! Resetting form fields on [`FormsMut`].

use super::prelude::*;
use super::{FormsHost, FormsMut};

impl<H: FormsHost> FormsMut<'_, H> {
    /// **Reset form fields to their default values** (§12.7.5.3).
    ///
    /// The editor-side equivalent of a reset-form action, as one undoable
    /// command however many fields it touches.
    ///
    /// # What the standard requires, in both branches
    ///
    /// §12.7.5.3, verbatim: *"Upon invocation of a reset-form action, a
    /// conforming processor **shall reset** selected interactive form fields
    /// to their default values; that is, it **shall set the value of the `V`
    /// entry** in the field dictionary **to that of the `DV` entry** (see
    /// Table 220). **If no default value is defined for a field, its `V`
    /// entry shall be removed.** For fields that can have no value (such as
    /// pushbuttons), the action has no effect."*
    ///
    /// Both branches are `shall`, and the second is the one worth reading
    /// twice: **`/V` is REMOVED, not blanked.** An absent key and a key
    /// holding an empty string are different bytes, a different incremental
    /// delta, and — for a choice field — a different meaning, since §12.7.4.4
    /// gives an absent `/V` the documented "nothing selected" reading that
    /// `()` does not carry.
    ///
    /// # `/DV` is inherited, and the branch is chosen AFTER resolving it
    ///
    /// `/DV` is inheritable (Table 220), so "no default value is defined"
    /// means none anywhere up the `/Parent` chain — not merely none on this
    /// dictionary. [`crate::forms::Field::default_value`] is already the resolved value, so
    /// this reads it rather than the raw key. Testing the field's own dict
    /// instead would send every child with an inherited default down the
    /// removal branch and silently discard it.
    ///
    /// # What is skipped, and why each is skipped rather than refused
    ///
    /// - **Pushbuttons** — the standard says the action has no effect on
    ///   them, and §12.7.4.2.2 goes further: a pushbutton *"shall not use the
    ///   `V` and `DV` entries"*. Writing one would create an entry the
    ///   standard forbids.
    /// - **Signature fields** — a signature's `/V` is the signature
    ///   (§12.7.4.5). Removing it destroys the signature, which is a
    ///   categorically different act from clearing a typed answer and is not
    ///   what an operator pressing "reset" is asking for. Skipped and
    ///   counted, never silently cleared.
    /// - **Read-only fields** — they are not the operator's to clear, and
    ///   clearing them here would let reset do what fill is refused.
    ///
    /// Every skip is counted in [`ResetOutcome`] rather than swallowed, so a
    /// shell can say "reset 9 fields, left 1 signature alone" instead of
    /// letting the operator infer it from the page.
    ///
    /// # Scope
    ///
    /// `only` names the fields to reset by fully-qualified name; `None`
    /// resets every eligible field. The reset-form ACTION also has an
    /// exclude mode (Table 239's `/Flags` bit 1), and that is deliberately
    /// **not** offered here: Table 239's descendant-expansion parenthetical
    /// appears only in its *"if clear"* sentence, so what exclude mode does
    /// to a non-terminal field's descendants is unspecified, and an editor
    /// verb that guessed would be guessing on the destructive side.
    ///
    /// # `/DV` is never written
    ///
    /// A reset reads `/DV` and writes `/V`. Writing `/DV` would redefine what
    /// a *later* reset restores — a change nobody asked for, invisible until
    /// the second reset produces a different result from the first.
    ///
    /// # Calculated fields are NOT recomputed
    ///
    /// A field whose value comes from a recognised calculation
    /// ([`crate::form_script`]) is reset like any other, and pdfcer does not
    /// then re-run the calculation. ISO says nothing about whether a reset
    /// re-runs the `/CO` pass, and fusing the two would hide one operation
    /// inside another: an operator who wants both can reset and then
    /// recompute, and can see each result before the next.
    ///
    /// # Errors
    ///
    /// - `EditError::FieldNotFound` — the document has no form, or a name
    ///   in `only` matches nothing. A named field that does not exist is a
    ///   mistake worth surfacing, not a silent no-op.
    /// - The fill certification/encryption guards.
    pub fn reset_form(&mut self, only: Option<&[String]>) -> Result<ResetOutcome, H::Error> {
        Ok(crate::verbs::reset_form(self.session, only)?)
    }
}
