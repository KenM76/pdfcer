//! Editing a field's properties on [`FormsMut`].

use super::prelude::*;
use super::{FormsHost, FormsMut};

impl<H: FormsHost> FormsMut<'_, H> {
    /// Change an existing field's **field-scope** properties (`Pass 134.0`).
    ///
    /// Every property here lives on the field dictionary and is therefore
    /// shared by every widget the field owns; the widget half is
    /// [`Self::edit_widget`]. See [`FieldEdit`] for why the two are separate
    /// and for what is deliberately absent (there is no type change, no
    /// rename and no value).
    ///
    /// # THE GATES ARE CHECKED AGAINST THE RESULT, NOT AGAINST THE REQUEST
    ///
    /// This is the one thing an edit verb must do that a creation verb does
    /// not, and getting it wrong is silent. At creation the whole field is in
    /// front of you, so `comb && max_len.is_none()` is a complete test. On an
    /// edit, **the request and the file each hold half of the answer**:
    ///
    /// - setting `comb` on a field that already has `/MaxLen` is legal;
    /// - setting `comb` on a field that does not is not;
    /// - and **clearing `/MaxLen` on a field that is already comb** breaks
    ///   the same gate without the request mentioning comb at all.
    ///
    /// So the flags and `/MaxLen` are resolved to their post-edit values
    /// first, and Table 228's precondition (and Table 230's
    /// `Edit`-requires-`Combo`) are checked against *that*. A verb that
    /// validated the delta would accept the third case and write a file with
    /// no defined rendering — the ambiguity register records comb-without-
    /// `/MaxLen` as one of four producer gates with **no reader recovery rule
    /// at all**, so every viewer is free to do something different with it.
    ///
    /// # Type mismatch is refused by name
    ///
    /// `multiline` on a check box is not a no-op and not a silent success —
    /// it is `EditError::FieldPropertyTypeMismatch`, naming the property
    /// and both types. The `/Ff` word is shared across field types and its
    /// bits mean **different things** in each (bit 26 is `RadiosInUnison` on
    /// `/Btn` and `RichText` on `/Tx`), so a mis-typed edit does not do
    /// nothing — it does something else.
    ///
    /// # What it discloses
    ///
    /// [`FieldEditOutcome`] carries the flag word before and after, how many
    /// widgets a field-scope change reached, and — the rule-4 half — whether
    /// the stored value no longer fits the field the edit just made. pdfcer
    /// does not repair that value and does not refuse the edit; see
    /// [`FieldEditOutcome::value_no_longer_fits`].
    ///
    /// # Errors
    ///
    /// `EditError::FieldNotFound` when nothing bears the name;
    /// `EditError::FieldPropertyTypeMismatch` for a property that does not
    /// belong to this field's type; `EditError::CombPreconditionUnmet` when
    /// the RESULTING field would break Table 228's comb gate;
    /// `EditError::TooltipDecisionRequired` for
    /// [`TooltipChoice::Undecided`]; plus the encryption and **strict**
    /// certification guards, for the same reason a rename takes them —
    /// changing a field's flags changes the form's structure, which is what a
    /// certification signature exists to freeze.
    pub fn edit_field(
        &mut self,
        fqn: &str,
        edit: &FieldEdit,
    ) -> Result<FieldEditOutcome, H::Error> {
        Ok(crate::verbs::field_edit::edit_field(
            self.session,
            fqn,
            edit,
        )?)
    }
}
