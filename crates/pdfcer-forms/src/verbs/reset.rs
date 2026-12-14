//! Resetting form fields to their defaults (§12.7.6.3.3 reset-form action).

use pdfcer_fonts::textstring::encode_text_string;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_session::apply;
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

use super::choice::{ChoiceSelection, default_choice_selection};
use super::host::FormHost;
use super::outcome::{ResetIneligible, ResetOutcome, ResetPreviewRow};
use super::pending::PendingWidgetEdit;
use super::{FormEditError, appearance, guard, set_widget_as};
use crate::forms::{self, Field, FieldType};

/// `/I` and `/TI` follow the default selection, as a fill writes them.
fn set_choice_index_keys(
    updated: &mut Dict,
    field: &Field,
    sel: &ChoiceSelection,
    list_box: bool,
    default_da: &[u8],
) {
    let multi = field.flags.has(forms::FieldFlags::MULTI_SELECT);
    if multi && !sel.indices.is_empty() {
        updated.insert(
            Name::from(b"I"),
            Object::Array(sel.indices.iter().map(|i| Object::Integer(*i)).collect()),
        );
    } else {
        updated.remove(b"I");
    }
    let top_index = if list_box {
        appearance::derive_top_index(field, &sel.indices, default_da)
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

/// Resets `only` (all eligible fields when `None`) to their defaults in one
/// command, regenerating appearances; pushbuttons, signatures and read-only
/// fields are skipped and counted. Contract: `FormHandle::reset_form`.
pub fn reset_form<H: FormHost + ?Sized>(
    host: &mut H,
    only: Option<&[String]>,
) -> Result<ResetOutcome, FormEditError> {
    let precedence = host.rich_style_precedence();
    guard::fill_guards(host.core())?;

    let form = forms::parse_acroform(host.core()).ok_or_else(|| FormEditError::FieldNotFound {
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
                return Err(FormEditError::FieldNotFound { name: name.clone() });
            }
        }
    }

    let targets: Vec<Field> = form
        .fields
        .iter()
        .filter(|f| only.is_none_or(|names| names.contains(&f.fully_qualified_name)))
        .cloned()
        .collect();

    let fonts = appearance::resolve_dr_fonts(host.core());
    let default_da = form
        .default_appearance
        .clone()
        .unwrap_or_else(|| b"/Helv 0 Tf 0 g".to_vec());

    let changing: std::collections::HashSet<String> = reset_preview(host.core(), only)
        .into_iter()
        .filter(|r| r.would_change)
        .map(|r| r.field)
        .collect();
    let mut objects: Vec<ObjectWrite> = Vec::new();
    let mut out = ResetOutcome::default();

    for field in &targets {
        // Pushbutton: the standard says the action has no effect.
        if field.button_kind == Some(forms::ButtonKind::Push) {
            out.skipped_pushbuttons = out.skipped_pushbuttons.saturating_add(1);
            continue;
        }
        if matches!(field.value, forms::FieldValue::Signature)
            || field.field_type == Some(FieldType::Signature)
        {
            out.skipped_signatures = out.skipped_signatures.saturating_add(1);
            continue;
        }
        if field.flags.read_only() {
            out.skipped_read_only = out.skipped_read_only.saturating_add(1);
            continue;
        }

        let has_default = field.default_value.is_present();
        let Some(Object::Dict(field_dict)) = host.core().value(field.id) else {
            return Err(FormEditError::NotADictionary {
                id: field.id,
                key: "V",
            });
        };
        let field_dict = field_dict.clone();
        let before = host.core().state.get(&field.id).cloned();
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
                    objects.push(set_widget_as(host.core(), widget.id, &state)?);
                    out.widgets_updated = out.widgets_updated.saturating_add(1);
                }
                if field.merged {
                    updated.insert(Name::from(b"AS"), Object::Name(Name(state.clone())));
                    out.widgets_updated = out.widgets_updated.saturating_add(1);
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
                            top_index: appearance::derive_top_index(
                                field,
                                &sel.indices,
                                &default_da,
                            ),
                        }
                    }),
                    ..PendingWidgetEdit::default()
                };
                let merged_ap = appearance::regen_field_appearance(
                    host.core_mut(),
                    precedence,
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
                out.widgets_updated = out.widgets_updated.saturating_add(field.widgets.len());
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
                        .or_else(|| inherited_dv(host.core(), field.id))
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
                    set_choice_index_keys(&mut updated, field, sel, list_box, &default_da);
                }
            }
        }

        // A field already at its reset value is rewritten (its appearance
        // is regenerated) but is not a reset: the counters match the preview.
        if changing.contains(&field.fully_qualified_name) {
            if has_default {
                out.values_defaulted = out.values_defaulted.saturating_add(1);
            } else {
                out.values_removed = out.values_removed.saturating_add(1);
            }
            out.fields_reset = out.fields_reset.saturating_add(1);
        }
        objects.push(ObjectWrite {
            id: field.id,
            before,
            after: Some(Object::Dict(updated)),
        });
    }

    apply::commit(
        host,
        Command {
            kind: CommandKind::ResetForm,
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );
    Ok(out)
}

/// What `Self::reset_form` would do, without doing any of it.
///
/// # Why this is in the core rather than in each shell
///
/// Because both shells need it and they were each deciding it for
/// themselves. The CLI's dry run and the GUI's panel independently
/// re-derived which fields are eligible and what each would become —
/// two implementations of one rule, free to drift, with the drift
/// showing only as "the CLI says it will clear five fields and the GUI
/// says four". That is exactly the shape standing rule **R171** names:
/// read the value off the one place that owns it, never restate it.
///
/// The rule is owned here because `Self::reset_form` enforces it, and
/// a preview that disagreed with the act it previews would be worse than
/// no preview at all.
///
/// Rows are returned for **every** field in scope, including ineligible
/// ones and ones already at their default. Filtering is the shell's
/// business; a preview that silently dropped rows could not be used to
/// explain why a field the operator expected to see is missing.
#[must_use]
pub fn reset_preview(core: &SessionCore, only: Option<&[String]>) -> Vec<ResetPreviewRow> {
    let Some(form) = forms::parse_acroform(core) else {
        return Vec::new();
    };
    form.fields
        .iter()
        .filter(|f| only.is_none_or(|names| names.contains(&f.fully_qualified_name)))
        .map(|field| {
            let ineligible = if field.button_kind == Some(forms::ButtonKind::Push) {
                Some(ResetIneligible::PushButton)
            } else if matches!(field.value, forms::FieldValue::Signature)
                || field.field_type == Some(FieldType::Signature)
            {
                Some(ResetIneligible::Signature)
            } else if field.flags.read_only() {
                Some(ResetIneligible::ReadOnly)
            } else {
                None
            };
            let has_default = field.default_value.is_present();
            let current = field.value.display_text();
            let target = if has_default {
                field.default_value.display_text()
            } else {
                String::new()
            };
            // "Already at its reset value" is not simply `current ==
            // target`: a field with no default whose `/V` is an empty
            // STRING still has a key to remove, and removing it is a real
            // edit even though nothing visible changes.
            let would_change = if ineligible.is_some() {
                false
            } else if has_default {
                field.value != field.default_value
            } else {
                field.value.is_present()
            };
            ResetPreviewRow {
                field: field.fully_qualified_name.clone(),
                current,
                target,
                would_remove: !has_default,
                would_change,
                ineligible,
            }
        })
        .collect()
}

/// The `/DV` a field inherits from its nearest ancestor that sets one
/// (§12.7.3.1, Table 220).
///
/// `Field::default_value` already reports the RESOLVED default, which is what
/// decides whether a reset takes the set-or-remove branch. This exists for
/// the other half of the job: writing `/V` needs the default's own OBJECT,
/// with its original COS type intact, and the resolved projection has already
/// flattened a name or an array into a typed enum. Re-encoding from that
/// would turn a choice field's `/DV` array into a single string.
fn inherited_dv<G: ObjectGraph + ?Sized>(graph: &G, start: ObjId) -> Option<Object> {
    let mut id = start;
    let mut seen = std::collections::HashSet::new();
    // Bounded like every other walk in this crate: a `/Parent` cycle in a
    // hostile file must not spin.
    while seen.insert(id) {
        let dict = graph.resolved(id).as_dict()?;
        if let Some(dv) = dict.get(b"DV") {
            return Some(graph.resolve(dv).clone());
        }
        id = dict.get(b"Parent").and_then(Object::as_reference)?;
    }
    None
}
