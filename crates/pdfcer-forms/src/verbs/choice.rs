//! Setting a choice field's value (§12.7.4.4).

use pdfcer_fonts::textstring::{decode_text_string, encode_text_string};
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_session::apply;
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;

use super::host::{FormHost, XfaPlan, XfaValue};
use super::outcome::FillOutcome;
use super::pending::PendingWidgetEdit;
use super::{FormEditError, appearance, guard};
use crate::forms::{self, Field, FieldType, match_option};

/// Export values, display values and option indices, parallel per selection.
type ResolvedSelections = (Vec<Vec<u8>>, Vec<String>, Vec<i64>);

/// Each selection resolved to its export value, display value and (when it
/// names an option) option index; an editable combo keeps a free-text value.
fn resolve_selections(
    primary: &Field,
    fqn: &str,
    selections: &[&str],
    editable_combo: bool,
) -> Result<ResolvedSelections, FormEditError> {
    let mut export_values: Vec<Vec<u8>> = Vec::new();
    let mut display_values: Vec<String> = Vec::new();
    let mut indices: Vec<i64> = Vec::new();
    for sel in selections {
        match match_option(&primary.options, sel) {
            Some((idx, opt)) => {
                export_values.push(opt.export.clone());
                display_values.push(String::from_utf8_lossy(&opt.display).into_owned());
                indices.push(i64::try_from(idx).unwrap_or(0));
            }
            None if editable_combo => {
                // Free-text combo value: export == display == the typed text.
                export_values.push(encode_text_string(sel));
                display_values.push((*sel).to_owned());
            }
            None => {
                let available: Vec<String> = primary
                    .options
                    .iter()
                    .map(|o| String::from_utf8_lossy(&o.display).into_owned())
                    .collect();
                return Err(FormEditError::ChoiceValueNotInOptions {
                    name: fqn.to_owned(),
                    value: (*sel).to_owned(),
                    available,
                });
            }
        }
    }
    Ok((export_values, display_values, indices))
}

/// The field dictionary a choice fill writes: `/V`, `/I` (multi-select only,
/// removed otherwise), `/TI`, and a merged widget's regenerated `/AP`.
fn rewrite_field_dict(
    field_dict: &Dict,
    v_object: &Object,
    multi: bool,
    indices: &[i64],
    top_index: Option<i64>,
    merged_ap: Option<ObjId>,
) -> Dict {
    let mut updated = field_dict.clone();
    updated.insert(Name::from(b"V"), v_object.clone());
    // `/I` — the selected-index array (§12.7.4.4 Table 231). Written
    // ONLY for a multi-select field, and removed otherwise.
    //
    // # Why single-select loses an entry it used to get
    //
    // Table 231 opens `/I` with *"for choice fields that allow
    // multiple selection"* and closes it with a note that it "should
    // not be used for single-selection fields". A single-select
    // field's `/V` is one string and is unambiguous on its own, so
    // `/I` adds a second statement of the same fact — and Table 231
    // also says that when the two disagree, `/V` wins. A redundant
    // key whose only defined behaviour on conflict is to be ignored
    // is not a helpful key: it is a second thing for a later editor
    // to forget to update.
    //
    // The removal is unconditional rather than "remove if we wrote
    // it", so filling a single-select field that ALREADY carried a
    // stale `/I` from another producer clears it instead of leaving
    // an index array pointing at the previous selection.
    if multi && !indices.is_empty() {
        updated.insert(
            Name::from(b"I"),
            Object::Array(indices.iter().map(|i| Object::Integer(*i)).collect()),
        );
    } else {
        updated.remove(b"I");
    }
    // `/TI` — absent means 0 (Table 231's stated default), so a
    // top-of-list result writes no key rather than writing `0`.
    // Removing on the absent branch matters for the same reason `/I`
    // does: a previous fill may have scrolled this field down, and a
    // new selection at the top must not inherit that window.
    match top_index {
        Some(ti) => {
            updated.insert(Name::from(b"TI"), Object::Integer(ti));
        }
        None => {
            updated.remove(b"TI");
        }
    }
    if let Some(ap_id) = merged_ap {
        let mut ap = Dict::new();
        ap.insert(Name::from(b"N"), Object::Reference(ap_id));
        updated.insert(Name::from(b"AP"), Object::Dict(ap));
    }
    updated
}

/// Sets a choice field to `selections` (export or display values), rewriting
/// `/V`, `/I`, `/TI` and the widget appearances; values outside `/Opt` are
/// refused unless the field is an editable combo.
pub fn set_choice_value<H: FormHost + ?Sized>(
    host: &mut H,
    fqn: &str,
    selections: &[&str],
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
    let Some(primary) = targets.first() else {
        return Err(FormEditError::FieldNotFound {
            name: fqn.to_owned(),
        });
    };
    if primary.field_type != Some(FieldType::Choice) || primary.flags.read_only() {
        return Err(FormEditError::FieldNotFillable {
            name: fqn.to_owned(),
        });
    }
    let multi = primary.flags.has(forms::FieldFlags::MULTI_SELECT);
    let editable_combo =
        primary.flags.has(forms::FieldFlags::COMBO) && primary.flags.has(forms::FieldFlags::EDIT);
    let list_box = !primary.flags.has(forms::FieldFlags::COMBO);
    if selections.len() > 1 && !multi {
        return Err(FormEditError::ChoiceRequiresMultiSelect {
            name: fqn.to_owned(),
            count: selections.len(),
        });
    }

    let (export_values, display_values, mut indices) =
        resolve_selections(primary, fqn, selections, editable_combo)?;

    // §12.7.4.4 Table 231: `/I` is "an array of integers, SORTED IN
    // ASCENDING ORDER". They are collected above in the order the caller
    // named the selections, which is the order a human types them and not
    // the order the spec asks for — `--value MX --value CA` against
    // `[CA MX AR]` produces `[1 0]`, which is a conforming reader's cue
    // that the array is not to be trusted. Sorted here rather than at the
    // point of collection so the index↔export correspondence stays intact
    // for the `/V` array, which is NOT sorted (its order is the caller's).
    //
    // Deduplicated as well: naming one option twice is not an error worth
    // refusing, but `[0 0]` is a malformed index array either way.
    indices.sort_unstable();
    indices.dedup();

    // `/TI` — the top index (Table 231): "the index in `Opt` of the first
    // visible option" for a SCROLLABLE LIST BOX. Derived so that the
    // first selected option is on screen when the form is opened.
    //
    // # Why this is set at all, given pdfcer's own renderer ignores it
    //
    // pdfcer's list-box appearance paints the SELECTED values only, not a
    // scrollable option list, so `/TI` changes nothing about what pdfcer
    // draws. It changes a great deal about Acrobat, which renders a list
    // box as a live control from `/Opt` regardless of `/AP` — fill the
    // fortieth option of a fifty-option list and, without `/TI`, the
    // operator opens the form to a window showing options one through six
    // and no visible selection at all.
    //
    // # The rule, stated so it is checkable
    //
    // Scroll only when the selection is below the fold, and put it at the
    // top of the window when scrolling: `0` while the first selection
    // fits in the first window, otherwise `min(first, count - visible)`.
    // The `min` is what guarantees the selection stays visible when it is
    // near the END of the list — scrolling to `first` there would run off
    // the bottom, and the clamp lands the window on the last full page
    // instead, which still contains `first`.
    //
    // # The two approximations, named rather than left implicit
    //
    // The window height comes from `widgets[0]`, because `/TI` is a FIELD
    // key while `/Rect` is a widget one: a list box shown in two places
    // at two sizes has one top index and there is no reading under which
    // that is not a compromise. And the font size is the resolved `/DA`
    // size, auto-sized against that same widget when the `/DA` says `0`.
    //
    // Neither is fuzzy in rule 4's sense — nothing is guessed, both are
    // derived — but the RESULT is reported in
    // [`FillOutcome::top_index`] anyway, because it is document state
    // pdfcer wrote that the operator did not ask for.
    // (Derived below, once the AcroForm-level `/DA` fallback exists.)

    // /V: single string, or an array under MultiSelect.
    let v_object = if multi {
        Object::Array(
            export_values
                .iter()
                .map(|b| Object::String(b.clone()))
                .collect(),
        )
    } else {
        Object::String(export_values.first().cloned().unwrap_or_default())
    };
    // The appearance shows the display value(s): joined by newline for a
    // (multiline) list box, a single line for a combo.
    let display_text = display_values.join("\n");

    let fonts = appearance::resolve_dr_fonts(host.core());
    let default_da = form
        .default_appearance
        .clone()
        .unwrap_or_else(|| b"/Helv 0 Tf 0 g".to_vec());

    // The `/TI` derivation, placed here because it needs the same
    // AcroForm-level `/DA` fallback the appearance generator uses — a
    // field with no `/DA` of its own must resolve to the form's, not to
    // "unreadable, so leave it unscrolled".
    let top_index = if list_box {
        appearance::derive_top_index(primary, &indices, &default_da)
    } else {
        // A combo box is not scrollable: it shows one line, collapsed.
        // Table 231 scopes `/TI` to list boxes, so this is an ABSENT key
        // rather than a zero one.
        None
    };

    let mut objects: Vec<ObjectWrite> = Vec::new();
    let mut widgets_updated = 0usize;
    let mut applied_autosize = None;
    let mut applied_autosize_bound = None;
    let mut da_colour_unmodelled = false;
    let mut unencodable_chars = 0usize;

    for field in &targets {
        let before_len = objects.len();
        let merged_ap = appearance::regen_field_appearance(
            host.core_mut(),
            precedence,
            field,
            &display_text,
            &default_da,
            list_box,
            &fonts,
            &mut objects,
            &mut applied_autosize,
            &mut applied_autosize_bound,
            &mut da_colour_unmodelled,
            &mut unencodable_chars,
            // Not a rotation call: each widget's own `/MK /R` is read
            // inside the loop, so a rotated field stays rotated.
            &PendingWidgetEdit {
                list_selection: list_box.then(|| crate::field_display::ListSelection {
                    indices: indices.clone(),
                    top_index,
                }),
                ..PendingWidgetEdit::default()
            },
            &mut crate::field_display::DisplayCounts::default(),
        )?;
        widgets_updated = widgets_updated.saturating_add(
            field
                .widgets
                .len()
                .max(objects.len().saturating_sub(before_len)),
        );

        let Some(Object::Dict(field_dict)) = host.core().value(field.id) else {
            return Err(FormEditError::NotADictionary {
                id: field.id,
                key: "V",
            });
        };
        let before = host.core().state.get(&field.id).cloned();
        let updated =
            rewrite_field_dict(field_dict, &v_object, multi, &indices, top_index, merged_ap);
        objects.push(ObjectWrite {
            id: field.id,
            before,
            after: Some(Object::Dict(updated)),
        });
    }

    let primary_id = primary.id;
    let exports = export_values
        .iter()
        .map(|v| decode_text_string(v).text)
        .collect();
    let XfaPlan {
        sync: xfa,
        written,
        write: xfa_write,
    } = host.plan_xfa_sync(fqn, XfaValue::Choice(exports));
    objects.extend(xfa_write);
    apply::commit(
        host,
        Command {
            kind: CommandKind::SetChoiceValue,
            objects,
            removals: Vec::new(),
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
        top_index,
        password_value_withheld: false,
        exceeds_max_len: None,
    })
}

/// A choice field's `/DV` resolved against its `/Opt`: the display value of
/// each selection (the selection itself when it is no option, as an editable
/// combo box allows) and the sorted, deduplicated option indices.
pub(super) struct ChoiceSelection {
    pub(super) display: Vec<String>,
    pub(super) indices: Vec<i64>,
}

/// The selection a choice field returns to on reset: its `/DV` resolved
/// against `/Opt`, else none.
pub(super) fn default_choice_selection(field: &Field) -> ChoiceSelection {
    let items: Vec<String> = match &field.default_value {
        forms::FieldValue::Choice(items) => {
            items.iter().map(|b| decode_text_string(b).text).collect()
        }
        forms::FieldValue::Text(b) => vec![decode_text_string(b).text],
        forms::FieldValue::Name(b) => vec![String::from_utf8_lossy(b).into_owned()],
        forms::FieldValue::Absent | forms::FieldValue::Signature => Vec::new(),
    };
    let mut display = Vec::with_capacity(items.len());
    let mut indices = Vec::new();
    for item in items {
        match match_option(&field.options, &item) {
            Some((idx, opt)) => {
                display.push(decode_text_string(&opt.display).text);
                indices.extend(i64::try_from(idx).ok());
            }
            None => display.push(item),
        }
    }
    indices.sort_unstable();
    indices.dedup();
    ChoiceSelection { display, indices }
}
