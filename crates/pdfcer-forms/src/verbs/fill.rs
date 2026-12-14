//! Filling a text field, setting a button state, importing form data.

use pdfcer_fonts::textstring::encode_text_string;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_session::apply;
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::encryption_forbids;

use super::choice::set_choice_value;
use super::host::{FormHost, XfaPlan, XfaValue};
use super::outcome::{ButtonOutcome, FillOutcome, ImportOutcome};
use super::pending::PendingWidgetEdit;
use super::{FormEditError, appearance, guard, set_widget_as};
use crate::forms::{self, ButtonKind, Field, FieldType};
use pdfcer_model::crypto::PermissionBit;

/// What a text fill does about a rich-text field.
#[derive(Debug, Clone, Copy)]
pub enum RichFill<'a> {
    /// Refuse it (`EditError::FieldIsRichText`).
    Refuse,
    /// Convert it to a plain field.
    Downgrade,
    /// Write this `/RV` (the fill's text is its plain form).
    Set(&'a str),
}

/// The shared body of the text fills; `rich` decides whether a
/// rich-text field is refused, converted or given a new `/RV`.
pub fn fill_text_field_inner<H: FormHost + ?Sized>(
    host: &mut H,
    fqn: &str,
    text: &str,
    rich: RichFill<'_>,
    store_password: bool,
) -> Result<FillOutcome<H::Xfa>, FormEditError> {
    let precedence = host.rich_style_precedence();
    guard::fill_guards(host.core())?;

    let form = forms::parse_acroform(host.core()).ok_or_else(|| FormEditError::FieldNotFound {
        name: fqn.to_owned(),
    })?;
    let targets: Vec<Field> = form
        .fields
        .iter()
        .filter(|f| f.fully_qualified_name == fqn)
        .cloned()
        .collect();
    // The primary target dictates fillability; all same-FQN reps share it.
    let Some(primary) = targets.first() else {
        return Err(FormEditError::FieldNotFound {
            name: fqn.to_owned(),
        });
    };
    if !matches!(
        primary.field_type,
        Some(FieldType::Text | FieldType::Choice)
    ) || primary.flags.read_only()
    {
        return Err(FormEditError::FieldNotFillable {
            name: fqn.to_owned(),
        });
    }
    // THE RICH-TEXT GATE. `Field::is_rich_text()` and not a bare
    // `flags.has(RICH_TEXT)`: bit 26 is the only overloaded position in
    // the whole `/Ff` family (`RadiosInUnison` on a button), so the bare
    // test would misfire. The predicate resolves `/FT` first.
    let is_rich = primary.is_rich_text();
    match rich {
        RichFill::Refuse if is_rich => {
            return Err(FormEditError::FieldIsRichText {
                name: fqn.to_owned(),
            });
        }
        RichFill::Set(_) if !is_rich => {
            return Err(FormEditError::FieldNotRichText {
                name: fqn.to_owned(),
            });
        }
        _ => {}
    }
    let rv_string = match rich {
        RichFill::Set(rv) => Some(encode_text_string(rv)),
        _ => None,
    };
    let pending = PendingWidgetEdit {
        rich_value: is_rich.then(|| rv_string.clone()),
        ..PendingWidgetEdit::default()
    };
    let primary_id = primary.id;
    let withhold = !store_password && primary.flags.has(forms::FieldFlags::PASSWORD);
    let exceeds_max_len = primary
        .max_len
        .filter(|&n| usize::try_from(n).is_ok_and(|n| text.chars().count() > n));

    let fonts = appearance::resolve_dr_fonts(host.core());
    let default_da = form
        .default_appearance
        .clone()
        .unwrap_or_else(|| b"/Helv 0 Tf 0 g".to_vec());

    let mut objects: Vec<ObjectWrite> = Vec::new();
    let mut widgets_updated = 0usize;
    let mut applied_autosize = None;
    let mut applied_autosize_bound = None;
    let mut da_colour_unmodelled = false;
    let mut unencodable_chars = 0usize;
    // The new /V string, shared across every same-FQN representation.
    let v_string = Object::String(encode_text_string(text));

    let mut removals = Vec::new();
    for field in &targets {
        let multiline = field.flags.has(forms::FieldFlags::MULTILINE);
        if field.flags.has(forms::FieldFlags::PASSWORD) {
            removals.extend(appearance::superseded_session_appearances(
                host.core(),
                field,
            ));
        }

        // THE SHARED REGENERATOR (R92: one appearance path, never two).
        //
        // Two copies of an appearance generator could disagree about how a value
        // is drawn, so a regeneration without an edit would change the field.
        //
        // A merged (Shape A) widget's `/AP` patch comes back rather than
        // being written, so it can be folded into the field-dict patch
        // below rather than written as a second object write.
        let merged_ap = appearance::regen_field_appearance(
            host.core_mut(),
            precedence,
            field,
            text,
            &default_da,
            multiline,
            &fonts,
            &mut objects,
            &mut applied_autosize,
            &mut applied_autosize_bound,
            &mut da_colour_unmodelled,
            &mut unencodable_chars,
            // Not a rotation call: each widget's own `/MK /R` is read
            // inside the loop, so a rotated field stays rotated. Only the
            // rich value this fill writes is staged.
            &pending,
            &mut crate::field_display::DisplayCounts::default(),
        )?;
        widgets_updated = widgets_updated.saturating_add(field.widgets.len());

        // Patch the field dictionary: set /V, and (Shape A) its own /AP.
        let Some(Object::Dict(field_dict)) = host.core().value(field.id) else {
            return Err(FormEditError::NotADictionary {
                id: field.id,
                key: "V",
            });
        };
        let before = host.core().state.get(&field.id).cloned();
        let updated = rewrite_field_dict(
            field_dict,
            &v_string,
            rv_string.as_deref(),
            withhold,
            is_rich,
            merged_ap,
        );
        objects.push(ObjectWrite {
            id: field.id,
            before,
            after: Some(Object::Dict(updated)),
        });
    }

    let value = if withhold {
        XfaValue::Withheld
    } else {
        XfaValue::Text(text)
    };
    let XfaPlan {
        sync: xfa,
        written,
        write: xfa_write,
    } = host.plan_xfa_sync(fqn, value);
    objects.extend(xfa_write);
    apply::commit(
        host,
        Command {
            kind: CommandKind::FillTextField,
            objects,
            removals,
            trailer: None,
        },
    );
    Ok(FillOutcome {
        field_id: primary_id,
        widgets_updated,
        applied_autosize,
        applied_autosize_bound,
        da_colour_unmodelled,
        unencodable_chars,
        // Read from the form modelled at the top of this function, so it
        // reflects the session rather than the file on disk.
        xfa_may_disagree: form.xfa.is_present() && !written,
        xfa,
        // `/TI` is a CHOICE-field key (§12.7.4.4 Table 231). A text
        // field has no option list to scroll.
        top_index: None,
        password_value_withheld: withhold,
        exceeds_max_len,
    })
}

/// The field dictionary a fill writes: `/V` (and `/RV`) set or withheld, a
/// rich-text field downgraded when the fill carries no rich value, and a
/// merged (Shape A) widget's regenerated `/AP` folded in.
fn rewrite_field_dict(
    field_dict: &Dict,
    v_string: &Object,
    rv_string: Option<&[u8]>,
    withhold: bool,
    is_rich: bool,
    merged_ap: Option<ObjId>,
) -> Dict {
    let mut updated = field_dict.clone();
    if withhold {
        updated.remove(b"V");
    } else {
        updated.insert(Name::from(b"V"), v_string.clone());
    }
    if let Some(rv) = rv_string {
        // A withheld password is withheld from `/RV` too.
        if withhold {
            updated.remove(b"RV");
        } else {
            updated.insert(Name::from(b"RV"), Object::String(rv.to_vec()));
        }
    } else if is_rich {
        // THE DOWNGRADE, and both halves are load-bearing.
        //
        // Removing `/RV` alone would leave bit 26 set on a field with
        // no rich value — malformed. Clearing bit 26 alone would leave
        // a stale `/RV` sitting in the dictionary, which is exactly
        // the state a future reader (or a future pdfcer) could resurrect
        // the old text from. So the flag and the value go together, in
        // one command, or the field is left in neither state.
        //
        // `/RV` is removed rather than emptied: §12.7.3.4 gives no
        // meaning to an empty rich value, and an absent key is the
        // unambiguous way to say "this field has none".
        updated.remove(b"RV");
        // `/DS` (default style, Table 222) goes with it — it exists to
        // style the rich value and means nothing without one.
        updated.remove(b"DS");
        // Bit 26 cleared on the field's OWN `/Ff` only when it has one.
        // The resolved flags may have been INHERITED through /Parent
        // (§12.7.3.1); writing a synthesised /Ff onto a child that had
        // none would silently sever that inheritance for every OTHER
        // flag too, which is a much larger change than asked for.
        if let Some(own) = field_dict.get(b"Ff").and_then(Object::as_int) {
            let cleared = own & !i64::from(forms::FieldFlags::RICH_TEXT);
            updated.insert(Name::from(b"Ff"), Object::Integer(cleared));
        }
    }
    if let Some(ap_id) = merged_ap {
        let mut ap = Dict::new();
        ap.insert(Name::from(b"N"), Object::Reference(ap_id));
        updated.insert(Name::from(b"AP"), Object::Dict(ap));
    }
    updated
}

/// The `/AS` a widget takes when the field is set to `want`: that state if
/// the widget offers it, else `Off` (a radio's unselected kids).
fn widget_state<'a>(widget: &forms::Widget, want: &'a str) -> &'a [u8] {
    if want != "Off" && widget.on_states.iter().any(|s| s == want.as_bytes()) {
        want.as_bytes()
    } else {
        b"Off"
    }
}

/// Refuses `want` when no widget of `targets` defines it (`Off` always exists).
fn check_state_defined(targets: &[Field], fqn: &str, want: &str) -> Result<(), FormEditError> {
    if want == "Off" {
        return Ok(());
    }
    let want_bytes = want.as_bytes();
    let mut available: Vec<String> = Vec::new();
    let mut found = false;
    for field in targets {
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
        return Err(FormEditError::FieldStateUnknown {
            name: fqn.to_owned(),
            state: want.to_owned(),
            available,
        });
    }
    Ok(())
}

/// Sets a check box or radio group to `on_state` (empty or `Off` clears it),
/// patching `/V` and each widget's `/AS`.
pub fn set_button_state<H: FormHost + ?Sized>(
    host: &mut H,
    fqn: &str,
    on_state: &str,
) -> Result<ButtonOutcome<H::Xfa>, FormEditError> {
    // Buttons author no new objects, so the /Size guard is not needed;
    // the encryption + certification guards still are.
    if encryption_forbids(
        &host.core().base,
        &[PermissionBit::FillForms, PermissionBit::Annotate],
    ) {
        return Err(FormEditError::DocumentEncrypted);
    }
    guard::check_certification_for_fill(host.core())?;

    let form = forms::parse_acroform(host.core()).ok_or_else(|| FormEditError::FieldNotFound {
        name: fqn.to_owned(),
    })?;
    let targets: Vec<Field> = form
        .fields
        .iter()
        .filter(|f| f.fully_qualified_name == fqn)
        .cloned()
        .collect();
    let Some(primary) = targets.first() else {
        return Err(FormEditError::FieldNotFound {
            name: fqn.to_owned(),
        });
    };
    if !matches!(
        primary.button_kind,
        Some(ButtonKind::Check | ButtonKind::Radio)
    ) || primary.flags.read_only()
    {
        return Err(FormEditError::FieldNotFillable {
            name: fqn.to_owned(),
        });
    }

    // Normalise the requested state; empty ⇒ Off (§12.7.4.2.3 off name).
    let want = if on_state.is_empty() { "Off" } else { on_state };
    let want_bytes = want.as_bytes();

    // Unless clearing to Off, the state must be one some widget defines.
    check_state_defined(&targets, fqn, want)?;

    let mut objects: Vec<ObjectWrite> = Vec::new();
    let v_name = Object::Name(Name(want_bytes.to_vec()));

    for field in &targets {
        // Each widget's /AS: the requested state if this widget offers it,
        // else Off (a radio's non-selected kids, or a cleared checkbox).
        for widget in &field.widgets {
            let this_state = widget_state(widget, want);
            if widget.merged {
                // Shape A: /AS lives on the field dict, patched below with
                // /V — but a merged checkbox is its own single widget, so
                // fold /AS in with the field patch.
                continue;
            }
            objects.push(set_widget_as(host.core(), widget.id, this_state)?);
        }

        // Patch the field dict: /V, and (merged) its own /AS.
        let Some(Object::Dict(field_dict)) = host.core().value(field.id) else {
            return Err(FormEditError::NotADictionary {
                id: field.id,
                key: "V",
            });
        };
        let before = host.core().state.get(&field.id).cloned();
        let mut updated = field_dict.clone();
        updated.insert(Name::from(b"V"), v_name.clone());
        if let Some(w) = field.widgets.iter().find(|w| w.merged) {
            let this_state = widget_state(w, want);
            updated.insert(Name::from(b"AS"), Object::Name(Name(this_state.to_vec())));
        }
        objects.push(ObjectWrite {
            id: field.id,
            before,
            after: Some(Object::Dict(updated)),
        });
    }

    let XfaPlan {
        sync: xfa,
        written: _,
        write: xfa_write,
    } = host.plan_xfa_sync(fqn, XfaValue::Button(want));
    objects.extend(xfa_write);
    apply::commit(
        host,
        Command {
            kind: CommandKind::SetButtonState,
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );
    Ok(ButtonOutcome { xfa })
}

/// Applies parsed FDF/XFDF `data` to every matching field in one command;
/// entries with no fillable target are counted as skipped, not fatal.
pub fn import_form_data<H: FormHost + ?Sized>(
    host: &mut H,
    data: &crate::fdf::FormData,
) -> Result<ImportOutcome, FormEditError> {
    if forms::parse_acroform(host.core()).is_none() {
        return Err(FormEditError::NoInteractiveForm);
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
    guard::fill_guards(host.core())?;
    if encryption_forbids(
        &host.core().base,
        &[PermissionBit::FillForms, PermissionBit::Annotate],
    ) {
        return Err(FormEditError::DocumentEncrypted);
    }

    let mut applied = 0usize;
    let mut skipped = 0usize;
    let mut password_values_withheld = 0usize;
    for entry in &data.fields {
        // Re-model each time so later imports see earlier overlay writes.
        let Some(form) = forms::parse_acroform(host.core()) else {
            return Err(FormEditError::NoInteractiveForm);
        };
        let Some(field) = form.field_by_name(&entry.name) else {
            skipped = skipped.saturating_add(1);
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
                set_button_state(host, &entry.name, state).map(|_| ())
            }
            Some(FieldType::Choice) => {
                let sel: Vec<&str> = entry.values.iter().map(String::as_str).collect();
                set_choice_value(host, &entry.name, &sel).map(|_| ())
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
                    skipped = skipped.saturating_add(1);
                    continue;
                }
                let text = entry.values.first().map_or("", String::as_str);
                fill_text_field_inner(host, &entry.name, text, RichFill::Refuse, false).map(|o| {
                    password_values_withheld = password_values_withheld
                        .saturating_add(usize::from(o.password_value_withheld));
                })
            }
            Some(FieldType::Signature) | None => {
                skipped = skipped.saturating_add(1);
                continue;
            }
        };
        if outcome.is_ok() {
            applied = applied.saturating_add(1);
        } else {
            skipped = skipped.saturating_add(1);
        }
    }
    Ok(ImportOutcome {
        applied,
        skipped,
        password_values_withheld,
    })
}
