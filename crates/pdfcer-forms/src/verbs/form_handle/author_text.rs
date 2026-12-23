//! Adding text fields and check boxes on [`FormsMut`].

use super::prelude::*;
use super::{FormsHost, FormsMut};

impl<H: FormsHost> FormsMut<'_, H> {
    /// **Author a new text form field** onto a page — the field dictionary,
    /// its widget annotation, its baked `/AP`, the page's `/Annots` entry and
    /// the `/AcroForm` `/Fields` registration, as ONE undoable command.
    ///
    /// Returns the created field/widget object id.
    ///
    /// # A field is three things, and all three must land together
    ///
    /// §12.7.2 requires the field in `/AcroForm` `/Fields`; §12.5.6.19
    /// requires a widget annotation in the page's `/Annots` for it to appear
    /// on a page at all. A field registered but not annotated is invisible; a
    /// widget annotated but not registered is not a form field. Both halves
    /// plus the appearance go in one `Command`, so an undo cannot leave the
    /// document in either broken state.
    ///
    /// # MERGED field+widget (§12.5.6.19), not two objects
    ///
    /// *"when a field has only a single associated widget annotation, the
    /// contents of the field dictionary and the annotation dictionary may be
    /// merged into a single dictionary."* A field created here has exactly
    /// one widget, so the merged form is the correct and simpler shape — and
    /// it is the shape `forms.rs` already calls Shape A and reports as
    /// `Widget::merged`.
    ///
    /// # It authors an `/AP`, and does NOT set `/NeedAppearances`
    ///
    /// This is forced by pdfcer's own standing rules rather than chosen.
    /// **R43**: a widget with `/MK` but no `/AP` is the canonical
    /// named-not-painted case, and pdfcer does not build the dynamic
    /// appearance at display time. **R51**: `/NeedAppearances` is *reported,
    /// not auto-generated*. So a field created without an `/AP` would be
    /// invisible in pdfcer's own renderer — and setting `/NeedAppearances`
    /// would be asking every other viewer to do work pdfcer has told itself
    /// not to do.
    ///
    /// The appearance is built by [`crate::vartext::build_variable_text`] —
    /// the SAME path a fill uses (R92's one-regenerator discipline), so a
    /// created field and a filled one cannot disagree about how a value is
    /// drawn.
    ///
    /// # Errors
    ///
    /// `EditError::FieldNameEmpty` for a nameless field;
    /// `EditError::FieldRectDegenerate` for a zero-area rectangle;
    /// `EditError::FieldAuthoringRefusedXfa` on a hybrid XFA document
    /// (decision 020 — see that variant for why a one-sided add is worse
    /// than none); [`crate::forms_author::FormAuthorError::FieldTypeCollision`] when the name is
    /// already used by a field of a different type; plus the encryption,
    /// **strict** certification and `/Size`-suppression guards.
    ///
    /// # Why the STRICT certification gate, not the fill gate
    ///
    /// [`EditSession::fill_refusal`] uses the `/P`-aware gate, which permits filling
    /// a certified document at `/P >= 2` — because filling is what such a
    /// document is often certified TO allow. Creating a field is a
    /// **structural** change to the form itself, which is precisely what a
    /// certification signature exists to freeze. So this takes
    /// `check_certification`, the same gate `add_markup` and `flatten_fields`
    /// take.
    pub fn add_text_field(&mut self, spec: &NewTextField) -> Result<FieldAuthorOutcome, H::Error> {
        Ok(crate::verbs::author_text::add_text_field(
            self.session,
            spec,
        )?)
    }

    /// Create a **check box** on a page (§12.7.4.2), returning the new
    /// field's object id.
    ///
    /// The box is a merged field+widget dictionary (§12.5.6.19) with
    /// `/FT /Btn` and neither `Radio` nor `Pushbutton` set — which is what
    /// makes a `/Btn` field a check box (§12.7.4.2.1). Both appearance
    /// states are written at creation, so the box is immediately usable by
    /// [`EditSession::set_button_state`] and immediately correct in a viewer;
    /// there is no `/NeedAppearances` fallback involved (R51).
    ///
    /// # Everything here is one undoable command
    ///
    /// The two appearance streams, the field dictionary, the page's
    /// `/Annots`, and the `/AcroForm` `/Fields` registration all go into a
    /// single [`Command`]. A half-created field — registered in the form but
    /// absent from the page, or on the page and unregistered — is a document
    /// that no undo can repair, so the operation is atomic by construction.
    ///
    /// # Errors
    ///
    /// `EditError::CheckBoxOnStateInvalid` when the on state is empty or
    /// `Off`, plus every refusal from
    /// `EditSession::field_authoring_preflight`.
    pub fn add_check_box(&mut self, spec: &NewCheckBox) -> Result<FieldAuthorOutcome, H::Error> {
        Ok(crate::verbs::author_text::add_check_box(
            self.session,
            spec,
        )?)
    }
}
