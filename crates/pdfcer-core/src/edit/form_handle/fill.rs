//! Filling field values and importing form data on [`FormsMut`].

use super::FormsMut;
use crate::edit::*;

impl FormsMut<'_> {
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
    /// - [`EditError::FieldNotFound`] — no such fillable field.
    /// - [`EditError::FieldNotFillable`] — the field is read-only, a button,
    ///   or a signature field.
    /// - [`EditError::VariableText`] — the appearance could not be generated
    ///   (a malformed/unresolvable `/DA`, or a symbolic font).
    /// - [`EditError::DocumentEncrypted`], the fill certification gate, the
    ///   `/Size`-suppression guard, [`EditError::ObjectNumbersExhausted`].
    ///
    /// A `Password` field (Table 228, bit 14) is drawn masked, one `*` per
    /// character, and its value is **not** stored in `/V` (see
    /// [`FillOutcome::password_value_withheld`]).
    pub fn fill_text_field(&mut self, fqn: &str, text: &str) -> Result<FillOutcome, EditError> {
        self.session
            .fill_text_field_inner(fqn, text, RichFill::Refuse, false)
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
    ) -> Result<FillOutcome, EditError> {
        self.session
            .fill_text_field_inner(fqn, text, RichFill::Refuse, true)
    }

    /// **Fill a rich-text field with plain text, converting it to a plain
    /// field** — an explicit, conformant downgrade.
    ///
    /// # Why this exists as a SEPARATE, differently-named entry point
    ///
    /// [`Self::fill_text_field`] refuses a rich-text field, because writing
    /// `/V` while leaving `/RV` in place makes conforming readers regenerate
    /// the appearance from the OLD text (see
    /// [`EditError::FieldIsRichText`] for the two `shall`s that make that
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
    /// [`EditError::FieldIsRichText`] is precisely the case this accepts.
    pub fn fill_text_field_downgrading_rich_text(
        &mut self,
        fqn: &str,
        text: &str,
    ) -> Result<FillOutcome, EditError> {
        self.session
            .fill_text_field_inner(fqn, text, RichFill::Downgrade, false)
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
    /// - [`EditError::InvalidRichText`] — `rv` is not readable rich text.
    /// - [`EditError::FieldNotRichText`] — the field lacks `/Ff` bit 26.
    /// - Otherwise as [`Self::fill_text_field`].
    pub fn fill_rich_text_field(
        &mut self,
        fqn: &str,
        rv: &str,
        flat: crate::richtext::FlatText,
    ) -> Result<RichFillOutcome, EditError> {
        let runs =
            crate::richtext::parse(rv, None).map_err(|source| EditError::InvalidRichText {
                name: fqn.to_owned(),
                source,
            })?;
        let text = crate::richtext::flat_text(&runs, flat);
        let fill = self
            .session
            .fill_text_field_inner(fqn, &text, RichFill::Set(rv), false)?;
        let notes = self.session.rich_notes(fill.field_id);
        Ok(RichFillOutcome { fill, notes })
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
    /// - [`EditError::FieldNotFound`] — no such button field.
    /// - [`EditError::FieldNotFillable`] — the field is read-only or not a
    ///   check-box/radio.
    /// - [`EditError::FieldStateUnknown`] — no widget defines `on_state`.
    /// - The fill certification/encryption guards.
    pub fn set_button_state(
        &mut self,
        fqn: &str,
        on_state: &str,
    ) -> Result<ButtonOutcome, EditError> {
        set_button_state(self.session, fqn, on_state)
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
    /// [`EditError::NoInteractiveForm`] when the document has no `/AcroForm`;
    /// any fill error raised while applying a matched field (the guards,
    /// [`EditError::VariableText`], …).
    pub fn import_form_data(
        &mut self,
        data: &crate::fdf::FormData,
    ) -> Result<ImportOutcome, EditError> {
        import_form_data(self.session, data)
    }
}

fn set_button_state(
    this: &mut EditSession,
    fqn: &str,
    on_state: &str,
) -> Result<ButtonOutcome, EditError> {
    // Buttons author no new objects, so the /Size guard is not needed;
    // the encryption + certification guards still are.
    if crate::encryption_gate::forbids(
        &this.core.base,
        &[PermissionBit::FillForms, PermissionBit::Annotate],
    ) {
        return Err(EditError::DocumentEncrypted);
    }
    this.check_certification_for_fill()?;

    let form = forms::parse_acroform(&this.graph()).ok_or_else(|| EditError::FieldNotFound {
        name: fqn.to_owned(),
    })?;
    let targets: Vec<Field> = form
        .fields
        .iter()
        .filter(|f| f.fully_qualified_name == fqn)
        .cloned()
        .collect();
    let Some(primary) = targets.first() else {
        return Err(EditError::FieldNotFound {
            name: fqn.to_owned(),
        });
    };
    if !matches!(
        primary.button_kind,
        Some(ButtonKind::Check | ButtonKind::Radio)
    ) || primary.flags.read_only()
    {
        return Err(EditError::FieldNotFillable {
            name: fqn.to_owned(),
        });
    }

    // Normalise the requested state; empty ⇒ Off (§12.7.4.2.3 off name).
    let want = if on_state.is_empty() { "Off" } else { on_state };
    let want_bytes = want.as_bytes();

    // Unless clearing to Off, the state must be one some widget defines.
    if want != "Off" {
        let mut available: Vec<String> = Vec::new();
        let mut found = false;
        for field in &targets {
            for w in &field.widgets {
                for s in &w.on_states {
                    if s == want_bytes {
                        found = true;
                    }
                    available.push(String::from_utf8_lossy(s).into_owned());
                }
            }
        }
        if !found {
            available.sort();
            available.dedup();
            return Err(EditError::FieldStateUnknown {
                name: fqn.to_owned(),
                state: want.to_owned(),
                available,
            });
        }
    }

    let mut objects: Vec<ObjectWrite> = Vec::new();
    let v_name = Object::Name(Name(want_bytes.to_vec()));

    for field in &targets {
        // Each widget's /AS: the requested state if this widget offers it,
        // else Off (a radio's non-selected kids, or a cleared checkbox).
        for widget in &field.widgets {
            let this_state: &[u8] =
                if want != "Off" && widget.on_states.iter().any(|s| s == want_bytes) {
                    want_bytes
                } else {
                    b"Off"
                };
            if widget.merged {
                // Shape A: /AS lives on the field dict, patched below with
                // /V — but a merged checkbox is its own single widget, so
                // fold /AS in with the field patch.
                continue;
            }
            objects.push(this.set_widget_as(widget.id, this_state)?);
        }

        // Patch the field dict: /V, and (merged) its own /AS.
        let Some(Object::Dict(field_dict)) = this.value(field.id) else {
            return Err(EditError::NotADictionary {
                id: field.id,
                key: "V",
            });
        };
        let before = this.core.state.get(&field.id).cloned();
        let mut updated = field_dict.clone();
        updated.insert(Name::from(b"V"), v_name.clone());
        if let Some(w) = field.widgets.iter().find(|w| w.merged) {
            let this_state: &[u8] = if want != "Off" && w.on_states.iter().any(|s| s == want_bytes)
            {
                want_bytes
            } else {
                b"Off"
            };
            updated.insert(Name::from(b"AS"), Object::Name(Name(this_state.to_vec())));
        }
        objects.push(ObjectWrite {
            id: field.id,
            before,
            after: Some(Object::Dict(updated)),
        });
    }

    let (xfa, xfa_write) = this.plan_xfa_sync(fqn, XfaValue::Button(want));
    objects.extend(xfa_write);
    this.commit(Command {
        kind: CommandKind::SetButtonState,
        objects,
        removals: Vec::new(),
        trailer: None,
    });
    Ok(ButtonOutcome { xfa })
}

fn import_form_data(
    this: &mut EditSession,
    data: &crate::fdf::FormData,
) -> Result<ImportOutcome, EditError> {
    if forms::parse_acroform(&this.graph()).is_none() {
        return Err(EditError::NoInteractiveForm);
    }
    // THE DOCUMENT-WIDE GATE IS ASKED ONCE, UP FRONT.
    //
    // A certification signature that forbids filling forbids it for
    // EVERY entry, so discovering that on entry seventeen — after
    // sixteen have already been committed — is both late and
    // destructive. Asked here, it fails before anything is written and
    // the document is untouched.
    //
    // This is also what makes the per-entry policy below safe to state
    // as "skip": with the document-wide refusals taken out, what remains
    // is genuinely per-field.
    if let Some(err) = this.fill_refusal() {
        return Err(err);
    }
    if crate::encryption_gate::forbids(
        &this.core.base,
        &[PermissionBit::FillForms, PermissionBit::Annotate],
    ) {
        return Err(EditError::DocumentEncrypted);
    }

    let mut applied = 0usize;
    let mut skipped = 0usize;
    let mut password_values_withheld = 0usize;
    for entry in &data.fields {
        // Re-model each time so later imports see earlier overlay writes.
        let Some(form) = forms::parse_acroform(&this.graph()) else {
            return Err(EditError::NoInteractiveForm);
        };
        let Some(field) = form.field_by_name(&entry.name) else {
            skipped += 1;
            continue;
        };
        // A PER-ENTRY FAILURE SKIPS; IT DOES NOT ABANDON THE IMPORT.
        //
        // Every verb below COMMITS — `set_button_state`,
        // `set_choice_value` and `fill_text_field` all push their own
        // undo entry. So a `?` here does not merely stop: it stops
        // AFTER writing everything before it, and hands the caller an
        // `Err` describing a document that has already changed, with
        // nothing saying how far it got.
        //
        // With the document-wide gates taken above, what can still fail
        // here is per-field and local — an on-state the file does not
        // have, an option that is not in `/Opt`, a rich-text field. Each
        // is the same question the signature arm has always answered by
        // skipping: pdfcer cannot apply THIS entry.
        //
        // `applied` + `skipped` is the disclosure, and it now always
        // sums to the entries examined.
        let outcome = match field.field_type {
            Some(FieldType::Button) => {
                let state = entry.values.first().map_or("Off", String::as_str);
                this.forms_mut()
                    .set_button_state(&entry.name, state)
                    .map(|_| ())
            }
            Some(FieldType::Choice) => {
                let sel: Vec<&str> = entry.values.iter().map(String::as_str).collect();
                this.forms_mut()
                    .set_choice_value(&entry.name, &sel)
                    .map(|_| ())
            }
            Some(FieldType::Text) => {
                // A RICH-TEXT FIELD IS SKIPPED, NOT FATAL.
                //
                // `fill_text_field` refuses one, and correctly:
                // §12.7.3.4 makes `/DS` + `/RV` the inputs to appearance
                // generation, so writing `/V` and leaving `/RV` stale
                // makes every conforming reader regenerate from the OLD
                // text — a wrong value on screen, not a lost style.
                //
                // Here it is skipped, as the signature arm skips, so one
                // rich-text field does not cost every other entry.
                //
                // The direct verb is UNCHANGED and still refuses by name.
                // This is the importer choosing how to handle a refusal,
                // not a weakening of the guard.
                if field.is_rich_text() {
                    skipped += 1;
                    continue;
                }
                let text = entry.values.first().map_or("", String::as_str);
                this.forms_mut()
                    .fill_text_field(&entry.name, text)
                    .map(|o| {
                        password_values_withheld += usize::from(o.password_value_withheld);
                    })
            }
            Some(FieldType::Signature) | None => {
                skipped += 1;
                continue;
            }
        };
        if outcome.is_ok() {
            applied += 1;
        } else {
            skipped += 1;
        }
    }
    Ok(ImportOutcome {
        applied,
        skipped,
        password_values_withheld,
    })
}
