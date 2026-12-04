//! Resetting form fields on [`FormsMut`].

use super::FormsMut;
use crate::edit::*;

impl FormsMut<'_> {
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
    /// dictionary. [`Field::default_value`] is already the resolved value, so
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
    /// - [`EditError::FieldNotFound`] — the document has no form, or a name
    ///   in `only` matches nothing. A named field that does not exist is a
    ///   mistake worth surfacing, not a silent no-op.
    /// - The fill certification/encryption guards.
    pub fn reset_form(&mut self, only: Option<&[String]>) -> Result<ResetOutcome, EditError> {
        reset_form(self.session, only)
    }
}

fn reset_form(this: &mut EditSession, only: Option<&[String]>) -> Result<ResetOutcome, EditError> {
    this.fill_guards()?;

    let form = forms::parse_acroform(&this.graph()).ok_or_else(|| EditError::FieldNotFound {
        name: only
            .and_then(<[String]>::first)
            .cloned()
            .unwrap_or_else(|| "<any>".to_owned()),
    })?;

    // A requested name that matches nothing is an error, checked BEFORE
    // anything is written so a typo cannot half-reset a form.
    if let Some(names) = only {
        for name in names {
            if !form.fields.iter().any(|f| &f.fully_qualified_name == name) {
                return Err(EditError::FieldNotFound { name: name.clone() });
            }
        }
    }

    let targets: Vec<Field> = form
        .fields
        .iter()
        .filter(|f| only.is_none_or(|names| names.contains(&f.fully_qualified_name)))
        .cloned()
        .collect();

    let fonts = this.resolve_dr_fonts();
    let default_da = form
        .default_appearance
        .clone()
        .unwrap_or_else(|| b"/Helv 0 Tf 0 g".to_vec());

    let changing: std::collections::HashSet<String> = this
        .reset_preview(only)
        .into_iter()
        .filter(|r| r.would_change)
        .map(|r| r.field)
        .collect();
    let mut objects: Vec<ObjectWrite> = Vec::new();
    let mut out = ResetOutcome::default();

    for field in &targets {
        // Pushbutton: the standard says the action has no effect.
        if field.button_kind == Some(forms::ButtonKind::Push) {
            out.skipped_pushbuttons += 1;
            continue;
        }
        if matches!(field.value, forms::FieldValue::Signature)
            || field.field_type == Some(FieldType::Signature)
        {
            out.skipped_signatures += 1;
            continue;
        }
        if field.flags.read_only() {
            out.skipped_read_only += 1;
            continue;
        }

        let has_default = field.default_value.is_present();
        let Some(Object::Dict(field_dict)) = this.value(field.id) else {
            return Err(EditError::NotADictionary {
                id: field.id,
                key: "V",
            });
        };
        let field_dict = field_dict.clone();
        let before = this.core.state.get(&field.id).cloned();
        let mut updated = field_dict.clone();

        match field.field_type {
            Some(FieldType::Button) => {
                // Check box / radio: the state is the default's name, or
                // `Off`. `/AS` follows on every widget — a `/V` without a
                // matching `/AS` leaves the box drawn in its old state,
                // which is the visible half of the reset simply not
                // happening.
                let state: Vec<u8> = match &field.default_value {
                    forms::FieldValue::Name(n) => n.clone(),
                    _ => b"Off".to_vec(),
                };
                for widget in &field.widgets {
                    if widget.id == field.id {
                        // Shape A: `/AS` lives on the field dict, folded
                        // into the single patch below.
                        continue;
                    }
                    objects.push(this.set_widget_as(widget.id, &state)?);
                    out.widgets_updated += 1;
                }
                if field.merged {
                    updated.insert(Name::from(b"AS"), Object::Name(Name(state.clone())));
                    out.widgets_updated += 1;
                }
                if has_default {
                    updated.insert(Name::from(b"V"), Object::Name(Name(state)));
                } else {
                    // `Off` is the absence of a selection, and §12.7.4.2.3
                    // reaches it through an absent `/V` as readily as
                    // through the name. Removing follows the clause.
                    updated.remove(b"V");
                }
            }
            _ => {
                // Text and choice, plus the unmodelled fallback. The
                // appearance is regenerated from the default's text, or
                // from nothing — a reset that left the old text drawn on
                // the widget would clear the value and not the page.
                let choice = (field.field_type == Some(FieldType::Choice))
                    .then(|| default_choice_selection(field));
                let text = match (&choice, &field.default_value) {
                    (Some(sel), _) => sel.display.join("\n"),
                    (None, forms::FieldValue::Absent) => String::new(),
                    (None, other) => other.display_text(),
                };
                let list_box = !field.flags.has(forms::FieldFlags::COMBO);
                let multiline = match choice {
                    Some(_) => list_box,
                    None => field.flags.has(forms::FieldFlags::MULTILINE),
                };
                // The list box draws the selection and `/TI` written below.
                let pending = PendingWidgetEdit {
                    list_selection: choice.as_ref().filter(|_| list_box).map(|sel| {
                        crate::field_display::ListSelection {
                            indices: sel.indices.clone(),
                            top_index: this.derive_top_index(field, &sel.indices, &default_da),
                        }
                    }),
                    ..PendingWidgetEdit::default()
                };
                let merged_ap = this.regen_field_appearance(
                    field,
                    &text,
                    &default_da,
                    multiline,
                    &fonts,
                    &mut objects,
                    &mut out.layout.applied_autosize,
                    &mut out.layout.applied_autosize_bound,
                    &mut out.layout.da_colour_unmodelled,
                    &mut out.layout.unencodable_chars,
                    // Not a rotation call -- see the sibling above.
                    &pending,
                    &mut out.layout.display,
                )?;
                out.widgets_updated += field.widgets.len();
                if let Some(ap_id) = merged_ap {
                    let mut ap = Dict::new();
                    ap.insert(Name::from(b"N"), Object::Reference(ap_id));
                    updated.insert(Name::from(b"AP"), Object::Dict(ap));
                }
                if has_default {
                    // Copied from the field's OWN resolved default rather
                    // than re-encoded from `text`: a `/DV` that is a name
                    // or an array must survive as one, and round-tripping
                    // it through a display string would flatten it.
                    let dv = field_dict
                        .get(b"DV")
                        .cloned()
                        .or_else(|| inherited_dv(&this.graph(), field.id))
                        .unwrap_or_else(|| Object::String(encode_text_string(&text)));
                    updated.insert(Name::from(b"V"), dv);
                } else {
                    updated.remove(b"V");
                    // `/I` is the choice field's selected-index cache
                    // (§12.7.4.4). Left behind, it names a selection the
                    // value no longer has.
                    updated.remove(b"I");
                }
                // `/I` and `/TI` are positions in `/Opt` of the selection `/V`
                // holds (Table 231), so they follow the default, as a fill does.
                if let Some(sel) = &choice {
                    let multi = field.flags.has(forms::FieldFlags::MULTI_SELECT);
                    if multi && !sel.indices.is_empty() {
                        updated.insert(
                            Name::from(b"I"),
                            Object::Array(
                                sel.indices.iter().map(|i| Object::Integer(*i)).collect(),
                            ),
                        );
                    } else {
                        updated.remove(b"I");
                    }
                    let top_index = if list_box {
                        this.derive_top_index(field, &sel.indices, &default_da)
                    } else {
                        None
                    };
                    match top_index {
                        Some(ti) => {
                            updated.insert(Name::from(b"TI"), Object::Integer(ti));
                        }
                        None => {
                            updated.remove(b"TI");
                        }
                    }
                }
            }
        }

        // A field already at its reset value is rewritten (its appearance
        // is regenerated) but is not a reset: the counters match the preview.
        if changing.contains(&field.fully_qualified_name) {
            if has_default {
                out.values_defaulted += 1;
            } else {
                out.values_removed += 1;
            }
            out.fields_reset += 1;
        }
        objects.push(ObjectWrite {
            id: field.id,
            before,
            after: Some(Object::Dict(updated)),
        });
    }

    this.commit(Command {
        kind: CommandKind::ResetForm,
        objects,
        removals: Vec::new(),
        trailer: None,
    });
    Ok(out)
}
