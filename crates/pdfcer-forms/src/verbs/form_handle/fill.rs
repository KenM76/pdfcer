//! Filling field values and importing form data on [`FormsMut`].

use super::prelude::*;
use super::{FormsHost, FormsMut};
use crate::verbs::appearance::rich_notes;

impl<H: FormsHost> FormsMut<'_, H> {
    /// Set a **text** or **choice** field's value and regenerate its
    /// appearance (Pass 7, §12.7.3.3).
    ///
    /// Sets the field's `/V` to `text` (a §7.9.2 text string) and rebuilds
    /// the `/AP` `/N` of **every** widget of the field via the shared
    /// variable-text generator (R49 — the same §12.7.3.3 pipeline Pass 6.2's
    /// FreeText uses, reused for widgets). The whole fill — the field `/V`
    /// and every widget appearance — is **one** undoable command (§11.3).
    /// It never touches a page content stream (R47) and never rewrites the
    /// `/AcroForm` dictionary, so `/CO`/`/AA`/JavaScript carriers re-emit
    /// verbatim (decision 009 byte-preservation).
    ///
    /// Every field sharing `fqn` is updated together (§12.7.3.2 same-FQN
    /// representations share `/V`).
    ///
    /// # Errors
    ///
    /// - `EditError::FieldNotFound` — no such fillable field.
    /// - `EditError::FieldNotFillable` — the field is read-only, a button,
    ///   or a signature field.
    /// - `EditError::VariableText` — the appearance could not be generated
    ///   (a malformed/unresolvable `/DA`, or a symbolic font).
    /// - `EditError::DocumentEncrypted`, the fill certification gate, the
    ///   `/Size`-suppression guard, `EditError::ObjectNumbersExhausted`.
    ///
    /// A `Password` field (Table 228, bit 14) is drawn masked, one `*` per
    /// character, and its value is **not** stored in `/V` (see
    /// [`FillOutcome::password_value_withheld`]).
    pub fn fill_text_field(
        &mut self,
        fqn: &str,
        text: &str,
    ) -> Result<FillOutcome<H::Xfa>, H::Error> {
        Ok(crate::verbs::fill_text_field_inner(
            self.session,
            fqn,
            text,
            crate::verbs::RichFill::Refuse,
            false,
        )?)
    }

    /// [`Self::fill_text_field`], except a `Password` field's value **is**
    /// stored in `/V`, in plain text, against §12.7.4.3's recommendation.
    ///
    /// For a form whose saved file must carry the password to a later
    /// submitter. Anyone who opens the file can read it. The appearance is
    /// still masked. On any other field this is identical to
    /// [`Self::fill_text_field`].
    ///
    /// # Errors
    ///
    /// As [`Self::fill_text_field`].
    pub fn fill_text_field_storing_password(
        &mut self,
        fqn: &str,
        text: &str,
    ) -> Result<FillOutcome<H::Xfa>, H::Error> {
        Ok(crate::verbs::fill_text_field_inner(
            self.session,
            fqn,
            text,
            crate::verbs::RichFill::Refuse,
            true,
        )?)
    }

    /// **Fill a rich-text field with plain text, converting it to a plain
    /// field** — an explicit, conformant downgrade.
    ///
    /// # Why this exists as a SEPARATE, differently-named entry point
    ///
    /// [`Self::fill_text_field`] refuses a rich-text field, because writing
    /// `/V` while leaving `/RV` in place makes conforming readers regenerate
    /// the appearance from the OLD text (see
    /// `EditError::FieldIsRichText` for the two `shall`s that make that
    /// true). The refusal is right, but it leaves the field unfillable, and
    /// "unfillable forever" is not an acceptable answer to an operator who
    /// simply wants to type in a box.
    ///
    /// This is the way through, and it needs **no XHTML engine at all**:
    ///
    /// 1. clear `/Ff` bit 26 (`RichText`) — the field stops being one,
    /// 2. **delete `/RV`**, so no stale rich value can drive the appearance,
    /// 3. write `/V` and regenerate a plain appearance the ordinary way.
    ///
    /// The result is a perfectly ordinary text field holding exactly what was
    /// typed. Nothing is left inconsistent, and no reader has to guess.
    ///
    /// # It is LOSSY, and that is the caller's decision to disclose
    ///
    /// The stored formatting is discarded, not preserved-and-hidden. That is
    /// exactly why this is a separate method with an unmissable name rather
    /// than a flag on the ordinary fill: a caller cannot reach it by accident,
    /// and a UI that offers it is obliged to say what it costs (rule 4 —
    /// pdfcer may not quietly convert an operator's document).
    ///
    /// Preserving the formatting instead means authoring `/RV` and generating
    /// its appearance — and ISO 32000-1 §12.7.3.3 explicitly switches off its
    /// own appearance conventions for these fields **without replacing them**,
    /// so that path is unspecified by the standard and is a much larger piece
    /// of work. Deferred deliberately; this is the honest, shippable half.
    ///
    /// # Errors
    ///
    /// As [`Self::fill_text_field`], except that
    /// `EditError::FieldIsRichText` is precisely the case this accepts.
    pub fn fill_text_field_downgrading_rich_text(
        &mut self,
        fqn: &str,
        text: &str,
    ) -> Result<FillOutcome<H::Xfa>, H::Error> {
        Ok(crate::verbs::fill_text_field_inner(
            self.session,
            fqn,
            text,
            crate::verbs::RichFill::Downgrade,
            false,
        )?)
    }

    /// **Fill a rich-text field with formatted text** (§12.7.3.4): write
    /// `rv` as `/RV`, its plain text as `/V` (joined as `flat` says), and
    /// regenerate the appearance from the rich text. `/DS` and `/Ff` are
    /// left as they are.
    ///
    /// `rv` is an XHTML rich text string (Table 223), e.g.
    /// `<body><p>plain <b>bold</b></p></body>`. Markup outside Tables
    /// 223/225 is kept in `/RV` and not drawn; fonts drawn with another font
    /// are substituted. Both are listed in [`RichFillOutcome::notes`].
    ///
    /// # Errors
    ///
    /// - `EditError::InvalidRichText` — `rv` is not readable rich text.
    /// - `EditError::FieldNotRichText` — the field lacks `/Ff` bit 26.
    /// - Otherwise as [`Self::fill_text_field`].
    pub fn fill_rich_text_field(
        &mut self,
        fqn: &str,
        rv: &str,
        flat: crate::richtext::FlatText,
    ) -> Result<RichFillOutcome<H::Xfa>, H::Error> {
        let runs =
            crate::richtext::parse(rv, None).map_err(|source| FormEditError::InvalidRichText {
                name: fqn.to_owned(),
                source,
            })?;
        let text = crate::richtext::flat_text(&runs, flat);
        let fill = crate::verbs::fill_text_field_inner(
            self.session,
            fqn,
            &text,
            crate::verbs::RichFill::Set(rv),
            false,
        )?;
        let notes = rich_notes(
            self.session.core(),
            self.session.rich_style_precedence(),
            fill.field_id,
        );
        Ok(RichFillOutcome::new(fill, notes))
    }

    /// Select a **check-box** or **radio-button** field's state (Pass 7,
    /// §12.7.4.2.3).
    ///
    /// Sets the field's `/V` to the state name and each widget's `/AS` to the
    /// matching state — a widget offering `on_state` shows it, every other
    /// widget shows `Off`. This is **state selection, not generation**: the
    /// per-state appearances are pre-authored, so **no appearance is
    /// regenerated** (the fundamental Btn/Tx split). `RadiosInUnison` falls
    /// out for free — every kid whose on-state name equals `on_state` turns
    /// on together. Pass `Off` (or an empty string) to clear the field.
    ///
    /// The whole selection is **one** undoable command (§11.3). On a
    /// static-XFA hybrid the bound XFA value is written in the same command
    /// ([`ButtonOutcome::xfa`]).
    ///
    /// # Errors
    ///
    /// - `EditError::FieldNotFound` — no such button field.
    /// - `EditError::FieldNotFillable` — the field is read-only or not a
    ///   check-box/radio.
    /// - `EditError::FieldStateUnknown` — no widget defines `on_state`.
    /// - The fill certification/encryption guards.
    pub fn set_button_state(
        &mut self,
        fqn: &str,
        on_state: &str,
    ) -> Result<ButtonOutcome<H::Xfa>, H::Error> {
        Ok(crate::verbs::set_button_state(self.session, fqn, on_state)?)
    }

    /// Import form-field data (Pass 7.1): set each named field's value and
    /// regenerate its appearance.
    ///
    /// Each [`FieldData`](crate::fdf::FieldData) is dispatched by the
    /// **target** field's modelled type — text via [`fill_text_field`], a
    /// checkbox/radio via [`set_button_state`], a choice via
    /// [`set_choice_value`] — so the same data file applies correctly
    /// whatever the document's field types are. A named field the document
    /// does not have is **counted and skipped**, never an error (a data file
    /// may name a superset), the fuzzy-never-sneaky posture. Each field is
    /// its own undoable command.
    ///
    /// [`fill_text_field`]: EditSession::fill_text_field
    /// [`set_button_state`]: EditSession::set_button_state
    /// [`set_choice_value`]: EditSession::set_choice_value
    ///
    /// # Errors
    ///
    /// `EditError::NoInteractiveForm` when the document has no `/AcroForm`;
    /// any fill error raised while applying a matched field (the guards,
    /// `EditError::VariableText`, …).
    pub fn import_form_data(
        &mut self,
        data: &crate::fdf::FormData,
    ) -> Result<ImportOutcome, H::Error> {
        Ok(crate::verbs::import_form_data(self.session, data)?)
    }
}

/// What `EditSession::fill_rich_text_field` did and owes the operator.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct RichFillOutcome<X> {
    /// The fill's outcome, as for a plain fill.
    pub fill: FillOutcome<X>,
    /// What drawing the rich text reported: markup not drawn
    /// ([`DisplayNotes::rich_ignored`](crate::field_display::DisplayNotes::rich_ignored))
    /// and fonts substituted
    /// ([`DisplayNotes::rich_fonts`](crate::field_display::DisplayNotes::rich_fonts)).
    pub notes: crate::field_display::DisplayNotes,
}

impl<X> RichFillOutcome<X> {
    /// A rich fill that wrote `fill` and drew with `notes`.
    #[must_use]
    pub const fn new(fill: FillOutcome<X>, notes: crate::field_display::DisplayNotes) -> Self {
        Self { fill, notes }
    }
}
