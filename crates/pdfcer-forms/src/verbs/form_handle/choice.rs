//! Choice fields: adding one and setting its value, on [`FormsMut`].

use super::prelude::*;
use super::{FormsHost, FormsMut};

impl<H: FormsHost> FormsMut<'_, H> {
    /// Create a **list box or combo box** on a page (§12.7.4.4), returning
    /// the new field's object id.
    ///
    /// The field is created with its options and **no selection** — see
    /// [`NewChoiceField`] for why that is deliberate rather than a default
    /// that happened to be convenient. Filling it is
    /// [`EditSession::set_choice_value`]'s job.
    ///
    /// Unlike a check box, a choice field's appearance IS generated, through
    /// the same §12.7.3.3 variable-text path a text field uses (R92: one
    /// regenerator, never two) — so an empty appearance is generated here for
    /// the same reason slice 1 generates one for an empty text field.
    ///
    /// # The border asymmetry with check boxes, named rather than hidden
    ///
    /// A check box created by [`Self::add_check_box`] shows a visible box in
    /// pdfcer's own renderer; a choice field created here does NOT, and
    /// neither does a text field from slice 1. Verified by rendering, not
    /// assumed.
    ///
    /// The cause is not inconsistency about what a field should look like —
    /// it is WHERE the border lives. A check box's border is vector artwork
    /// inside its `/AP` stream, because its appearance is hand-drawn anyway.
    /// A choice or text field's border is `/MK` `/BC`, which R43 makes the
    /// canonical named-not-painted case: pdfcer declines to synthesise a
    /// dynamic appearance from `/MK` at display time, so the border is in the
    /// FILE for viewers that honour it and invisible here.
    ///
    /// Closing the gap would mean putting a border into the SHARED
    /// variable-text appearance — which fill also uses, so every refilled
    /// field in every document would gain a border it never had — or writing
    /// a second generator, which R92 forbids. Neither is a slice-2 trade, and
    /// this note exists so the difference is a known limit rather than a
    /// surprise.
    ///
    /// # An empty option list is ALLOWED, and disclosed
    ///
    /// A choice field with no options saves, and the returned
    /// [`FieldAuthorDisclosures::has_no_options`] says so, because a zero-option
    /// field **cannot be filled** — [`Self::set_choice_value`] refuses any
    /// value not in `/Opt`, and pdfcer has no verb that adds options later.
    ///
    /// Allowed rather than refused because the option list is a thing the
    /// operator populates, and a form under construction legitimately passes
    /// through the empty state; the spec permits it and Acrobat does not
    /// block it. Disclosing rather than staying silent because "this field
    /// exists and nothing can fill it" is exactly the sort of thing an
    /// operator must not discover later (R4).
    ///
    /// # Errors
    ///
    /// `EditError::ChoiceEditRequiresCombo` for `editable` without `combo`,
    /// `EditError::ChoiceOptionDuplicate` for a repeated export value,
    /// a [`VarTextError`](crate::vartext::VarTextError) from the appearance
    /// generator, plus every refusal from
    /// `EditSession::field_authoring_preflight`.
    pub fn add_choice_field(
        &mut self,
        spec: &NewChoiceField,
    ) -> Result<FieldAuthorOutcome, H::Error> {
        Ok(crate::verbs::author_choice::add_choice_field(
            self.session,
            spec,
        )?)
    }

    /// Set a **choice** field's selection(s) and regenerate its appearance
    /// (Pass 7.1, §12.7.4.4).
    ///
    /// Each string in `selections` is matched against the field's `/Opt`
    /// options by **export value first, then display value**; the matched
    /// **export** value is stored in `/V` (§12.7.4.4: `/V` holds the export
    /// value), and the matched **display** value drives the regenerated
    /// appearance (that is what the user sees). An editable combo box
    /// (`Combo` + `Edit`, §12.7.4.1 bits 18/19) additionally accepts a
    /// **free-text** value not present in `/Opt`.
    ///
    /// `/V` is a single string for one selection and — only when the field is
    /// `MultiSelect` (bit 22) — an **array** for several. The `/I`
    /// selected-index array (§12.7.4.4) is rewritten to the matched option
    /// indices (a free-text combo value contributes no index), or removed
    /// when nothing matched an option. Every same-FQN representation is
    /// updated together.
    ///
    /// # Errors
    ///
    /// - `EditError::FieldNotFound` / `EditError::FieldNotFillable` — no
    ///   such choice field, or it is read-only.
    /// - `EditError::ChoiceRequiresMultiSelect` — several values on a
    ///   single-select field.
    /// - `EditError::ChoiceValueNotInOptions` — an unknown value on a
    ///   non-editable choice.
    /// - The shared fill guards and `EditError::VariableText`.
    pub fn set_choice_value(
        &mut self,
        fqn: &str,
        selections: &[&str],
    ) -> Result<FillOutcome<H::Xfa>, H::Error> {
        Ok(crate::verbs::set_choice_value(
            self.session,
            fqn,
            selections,
        )?)
    }
}
