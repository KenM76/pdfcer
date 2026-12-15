//! Changing a field's field-scope properties in place (ISO 32000-1 §12.7.3,
//! Tables 222, 226, 228 and 230).

use pdfcer_fonts::textstring::{decode_text_string, encode_text_string};
use pdfcer_fonts::vartext::{Quadding, default_appearance_string};
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_session::apply;
use pdfcer_session::history::{Command, ObjectWrite, Removal};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

use super::appearance::{derive_top_index, superseded_session_appearances};
use super::author_appearance::{FieldAppearance, FieldFont};
use super::author_choice_opts::{
    ChoiceOption, choice_opt_array, duplicate_choice_export, sort_choice_options,
};
use super::author_da::field_da_key;
use super::author_dr::acroform_ensure_font_write;
use super::author_spec::TooltipChoice;
use super::button_look::{Redraw, StagedFont};
use super::field_edit_types::{FieldEdit, FieldEditOutcome};
use super::outcome::LayoutDisclosure;
use super::pending::PendingWidgetEdit;
use super::property_redraw::regen_after_property_change;
use super::tree::deletion_preflight;
use super::{FieldRefusal, FormEditError, FormHost};
use crate::forms::{self, match_option};

/// The state an edit resolves to before anything is written.
struct Resolved {
    flags: forms::FieldFlags,
    /// `/MaxLen` after the edit; `None` is absent.
    max_len: Option<i64>,
    options: Option<Vec<ChoiceOption>>,
    da_key: Option<Vec<u8>>,
    /// `Some(None)` removes `/DV`; `Some(Some(v))` writes it.
    default_selection: Option<Option<Object>>,
}

/// What writing the dictionary disclosed.
struct Written {
    tooltip_removed: bool,
    password_value_removed: bool,
}

/// The `/DA` font staged by an edit, resolved for the redraw.
#[must_use]
pub fn staged_font(app: &FieldAppearance) -> StagedFont {
    let (key, metrics) = app.font.staged_key();
    StagedFont {
        key,
        metrics,
        size: app.size,
        color: app.color,
    }
}

/// Change the field-scope properties of the field named `fqn`; see
/// `FormsMut::edit_field` for the contract.
///
/// The Table 228/230 gates are checked against the resolved post-edit state,
/// not against the request.
///
/// # Errors
///
/// As that verb.
pub fn edit_field<H: FormHost + ?Sized>(
    host: &mut H,
    fqn: &str,
    edit: &FieldEdit,
) -> Result<FieldEditOutcome, FormEditError> {
    let field = deletion_preflight(host.core(), fqn)?;
    let da_key = check_request(host.core(), fqn, edit)?;
    refuse_type_mismatches(fqn, &field, edit)?;

    let flags = resolved_flags(field.flags, edit);
    let max_len = edit.max_len.unwrap_or(field.max_len);
    check_flag_preconditions(fqn, flags, max_len)?;

    let (options, options_sorted) = options_to_write(edit);
    if let Some(list) = &options {
        refuse_duplicate_exports(list)?;
    }
    let default_selection = match &edit.default_selections {
        Some(items) => Some(resolve_default_selection(
            fqn,
            &field,
            flags,
            options.as_deref(),
            items,
        )?),
        None => None,
    };
    let value_no_longer_fits = value_fit_complaint(&field, max_len, options.as_deref());
    let sort_claim_unmet = sort_claim_unmet(&field, flags, options.as_deref());
    let resolved = Resolved {
        flags,
        max_len,
        options,
        da_key,
        default_selection,
    };

    let Some(Object::Dict(dict)) = host.core().value(field.id) else {
        return Err(FormEditError::FieldNotFound {
            name: fqn.to_owned(),
        });
    };
    let mut dict = dict.clone();
    let written = write_properties(host.core(), &field, edit, &resolved, &mut dict);
    let acroform_write = match &edit.appearance {
        Some(FieldAppearance {
            font: FieldFont::Standard(f),
            ..
        }) => acroform_ensure_font_write(host.core_mut(), *f)?,
        _ => None,
    };
    let mut objects = vec![ObjectWrite {
        id: field.id,
        before: host.core().state.get(&field.id).cloned(),
        after: Some(Object::Dict(dict)),
    }];
    objects.extend(acroform_write.into_iter().flatten());

    let redraw = redraw_after_edit(host, &field, edit, &resolved, &mut objects)?;
    host_commit(host, objects, redraw.password_removals);

    Ok(FieldEditOutcome {
        name: fqn.to_owned(),
        flags_before: field.flags.0,
        flags_after: flags.0,
        widgets_affected: field.widgets.len(),
        appearance_regenerated: redraw.regenerated,
        appearance_stale: redraw.stale,
        value_no_longer_fits,
        tooltip_removed: written.tooltip_removed,
        sort_claim_unmet,
        options_sorted,
        password_value_removed: written.password_value_removed,
        layout: redraw.layout,
    })
}

fn host_commit<H: FormHost + ?Sized>(
    host: &mut H,
    objects: Vec<ObjectWrite>,
    removals: Vec<Removal>,
) {
    apply::commit(
        host,
        Command {
            kind: CommandKind::EditFormField,
            objects,
            removals,
            trailer: None,
        },
    );
}

/// The refusals that depend on the request alone, and the `/DA` font key.
///
/// R105: an edit that TOUCHES the tooltip must say what it wants. Table 222
/// defines exactly three justifications, so a fourth is refused rather than
/// clamped. A `/DA` naming a key absent from `/DR /Font` is refused: it would
/// draw in a substituted face and look normal.
fn check_request(
    core: &SessionCore,
    fqn: &str,
    edit: &FieldEdit,
) -> Result<Option<Vec<u8>>, FormEditError> {
    if matches!(edit.tooltip, Some(TooltipChoice::Undecided)) {
        return Err(FieldRefusal::TooltipDecisionRequired {
            name: fqn.to_owned(),
        }
        .into());
    }
    if let Some(Some(q)) = edit.quadding
        && !(0..=2).contains(&q)
    {
        return Err(FieldRefusal::QuaddingInvalid { given: q }.into());
    }
    edit.appearance
        .as_ref()
        .map(|app| field_da_key(core, app))
        .transpose()
}

/// Every type-gated property, refused by name before anything is written.
fn refuse_type_mismatches(
    fqn: &str,
    field: &forms::Field,
    edit: &FieldEdit,
) -> Result<(), FormEditError> {
    let ft = field.field_type;
    let type_name = match ft {
        Some(forms::FieldType::Text) => "text",
        Some(forms::FieldType::Choice) => "choice",
        Some(forms::FieldType::Button) => match field.button_kind {
            Some(forms::ButtonKind::Radio) => "radio button",
            Some(forms::ButtonKind::Push) => "push button",
            _ => "check box",
        },
        Some(forms::FieldType::Signature) => "signature",
        None => "untyped",
    };
    let is_radio = field.button_kind == Some(forms::ButtonKind::Radio);
    let text = [
        (edit.multiline.is_some(), "multiline"),
        (edit.password.is_some(), "password"),
        (edit.comb.is_some(), "comb"),
        (edit.max_len.is_some(), "max_len"),
    ];
    let choice = [
        (edit.combo.is_some(), "combo"),
        (edit.editable.is_some(), "editable"),
        (edit.multi_select.is_some(), "multi_select"),
        (edit.sort.is_some(), "sort"),
        (edit.options.is_some(), "options"),
        (edit.default_selections.is_some(), "default_selections"),
    ];
    let radio = [
        (edit.no_toggle_to_off.is_some(), "no_toggle_to_off"),
        (edit.radios_in_unison.is_some(), "radios_in_unison"),
    ];
    let gates: [(bool, &[(bool, &'static str)]); 3] = [
        (ft == Some(forms::FieldType::Text), &text),
        (ft == Some(forms::FieldType::Choice), &choice),
        (is_radio, &radio),
    ];
    for (applies, props) in gates {
        if applies {
            continue;
        }
        if let Some((_, property)) = props.iter().find(|(touched, _)| *touched) {
            return Err(FieldRefusal::FieldPropertyTypeMismatch {
                name: fqn.to_owned(),
                property,
                field_type: type_name.to_owned(),
            }
            .into());
        }
    }
    Ok(())
}

/// The `/Ff` word after the edit's flag changes.
fn resolved_flags(before: forms::FieldFlags, edit: &FieldEdit) -> forms::FieldFlags {
    let mut flags = before;
    for (touched, bit) in [
        (edit.required, forms::FieldFlags::REQUIRED),
        (edit.no_export, forms::FieldFlags::NO_EXPORT),
        (edit.file_select, forms::FieldFlags::FILE_SELECT),
        (edit.no_spell_check, forms::FieldFlags::DO_NOT_SPELL_CHECK),
        (edit.no_scroll, forms::FieldFlags::DO_NOT_SCROLL),
        (
            edit.commit_on_sel_change,
            forms::FieldFlags::COMMIT_ON_SEL_CHANGE,
        ),
        (edit.read_only, forms::FieldFlags::READ_ONLY),
        (edit.multiline, forms::FieldFlags::MULTILINE),
        (edit.password, forms::FieldFlags::PASSWORD),
        (edit.comb, forms::FieldFlags::COMB),
        (edit.no_toggle_to_off, forms::FieldFlags::NO_TOGGLE_TO_OFF),
        (edit.radios_in_unison, forms::FieldFlags::RADIOS_IN_UNISON),
        (edit.combo, forms::FieldFlags::COMBO),
        (edit.editable, forms::FieldFlags::EDIT),
        (edit.multi_select, forms::FieldFlags::MULTI_SELECT),
        (edit.sort, forms::FieldFlags::SORT),
    ] {
        match touched {
            Some(true) => flags.0 |= bit,
            Some(false) => flags.0 &= !bit,
            None => {}
        }
    }
    flags
}

/// Table 228 bit 25 (Comb) and Table 230 bit 19 (Edit), checked on the RESULT:
/// clearing `/MaxLen` on a comb field breaks the gate without the request
/// naming comb.
fn check_flag_preconditions(
    fqn: &str,
    flags: forms::FieldFlags,
    max_len: Option<i64>,
) -> Result<(), FormEditError> {
    if flags.has(forms::FieldFlags::COMB) {
        let reason = if max_len.is_none() {
            Some(
                "the field has no /MaxLen, and Table 228 permits Comb only when /MaxLen is present",
            )
        } else if flags.has(forms::FieldFlags::MULTILINE) {
            Some("the field is Multiline, and Table 228 permits Comb only when Multiline is clear")
        } else if flags.has(forms::FieldFlags::PASSWORD) {
            Some("the field is Password, and Table 228 permits Comb only when Password is clear")
        } else if flags.has(forms::FieldFlags::FILE_SELECT) {
            Some(
                "the field is FileSelect, and Table 228 permits Comb only when FileSelect is clear",
            )
        } else {
            None
        };
        if let Some(reason) = reason {
            return Err(FieldRefusal::CombPreconditionUnmet {
                name: fqn.to_owned(),
                reason,
            }
            .into());
        }
    }
    if flags.has(forms::FieldFlags::EDIT) && !flags.has(forms::FieldFlags::COMBO) {
        return Err(FieldRefusal::ChoiceEditWithoutCombo {
            name: fqn.to_owned(),
        }
        .into());
    }
    Ok(())
}

/// The `/Opt` list this edit writes, and whether pdfcer sorted it.
///
/// `FieldEdit::sort` alone is a provenance claim that reorders nothing
/// (Table 230 calls bit 20 "intended for use by writers, not by readers").
/// When the claim arrives with a COMPLETE replacement list there is no
/// pre-existing order to destroy, so the list is sorted exactly as
/// `add_choice_field` sorts at placement, and the outcome says so.
fn options_to_write(edit: &FieldEdit) -> (Option<Vec<ChoiceOption>>, bool) {
    let mut options = edit.options.clone();
    let sorted = if edit.sort == Some(true)
        && let Some(list) = options.as_mut()
    {
        let before = list.clone();
        sort_choice_options(list);
        *list != before
    } else {
        false
    };
    (options, sorted)
}

/// Whether Sort is claimed over a list that is not in order. Readers "shall
/// display the options in the order in which they occur", so pdfcer says so
/// rather than silently reordering a list whose order the standard makes
/// significant. Compared over the list that will BE there, as text.
fn sort_claim_unmet(
    field: &forms::Field,
    flags: forms::FieldFlags,
    options: Option<&[ChoiceOption]>,
) -> bool {
    let effective: Vec<String> = match options {
        Some(list) => list.iter().map(|o| o.display.clone()).collect(),
        None => field
            .options
            .iter()
            .map(|o| decode_text_string(&o.display).text)
            .collect(),
    };
    flags.has(forms::FieldFlags::SORT) && !effective.is_sorted()
}

/// The two refusals' shared rule is [`duplicate_choice_export`].
fn refuse_duplicate_exports(options: &[ChoiceOption]) -> Result<(), FormEditError> {
    match duplicate_choice_export(options) {
        Some(value) => Err(FieldRefusal::ChoiceOptionDuplicate {
            value: value.to_owned(),
        }
        .into()),
        None => Ok(()),
    }
}

/// Rule 4: the complaint when the stored value no longer fits the edited
/// field. pdfcer neither truncates nor re-points it.
fn value_fit_complaint(
    field: &forms::Field,
    max_len_after: Option<i64>,
    options_after: Option<&[ChoiceOption]>,
) -> Option<String> {
    match &field.value {
        forms::FieldValue::Text(bytes) => {
            let len = decode_text_string(bytes).text.chars().count();
            let limit = usize::try_from(max_len_after?).ok()?;
            (len > limit).then(|| {
                format!(
                    "the field holds {len} character(s) and the new /MaxLen is {limit}; \
                     pdfcer did NOT truncate the value, so the field is over its own limit \
                     until someone shortens it"
                )
            })
        }
        forms::FieldValue::Choice(selected) => {
            let options = options_after?;
            let orphaned: Vec<String> = selected
                .iter()
                .map(|v| decode_text_string(v).text)
                .filter(|v| !options.iter().any(|o| o.export == *v))
                .collect();
            (!orphaned.is_empty()).then(|| {
                format!(
                    "the field's selected value(s) {} are not in the new option list; \
                     pdfcer did NOT re-point the selection, because choosing a different \
                     option on the operator's behalf is inventing an answer they did not give",
                    orphaned.join(", ")
                )
            })
        }
        _ => None,
    }
}

/// The options as the field's own byte-string records.
fn option_records(options: &[ChoiceOption]) -> Vec<forms::ChoiceOption> {
    options
        .iter()
        .map(|o| forms::ChoiceOption {
            export: encode_text_string(&o.export),
            display: encode_text_string(&o.display),
        })
        .collect()
}

/// The `/DV` an edit's `default_selections` resolves to: the matching export
/// values, or free text on an editable combo.
fn resolve_default_selection(
    fqn: &str,
    field: &forms::Field,
    flags: forms::FieldFlags,
    options_after: Option<&[ChoiceOption]>,
    items: &[String],
) -> Result<Option<Object>, FormEditError> {
    if items.is_empty() {
        return Ok(None);
    }
    let multi = flags.has(forms::FieldFlags::MULTI_SELECT);
    if items.len() > 1 && !multi {
        return Err(FormEditError::ChoiceRequiresMultiSelect {
            name: fqn.to_owned(),
            count: items.len(),
        });
    }
    let options = match options_after {
        Some(list) => option_records(list),
        None => field.options.clone(),
    };
    let editable_combo = flags.has(forms::FieldFlags::COMBO) && flags.has(forms::FieldFlags::EDIT);
    let mut exports: Vec<Object> = Vec::with_capacity(items.len());
    for item in items {
        match match_option(&options, item) {
            Some((_, opt)) => exports.push(Object::String(opt.export.clone())),
            None if editable_combo => exports.push(Object::String(encode_text_string(item))),
            None => {
                return Err(FormEditError::ChoiceValueNotInOptions {
                    name: fqn.to_owned(),
                    value: item.clone(),
                    available: options
                        .iter()
                        .map(|o| decode_text_string(&o.display).text)
                        .collect(),
                });
            }
        }
    }
    Ok(Some(if multi {
        Object::Array(exports)
    } else {
        exports.swap_remove(0)
    }))
}

/// Re-derive `/I` and `/TI` for the selection against the new option list.
fn reindex_choice_selection(
    core: &SessionCore,
    field: &forms::Field,
    flags: forms::FieldFlags,
    options: &[ChoiceOption],
    dict: &mut Dict,
) {
    if field.field_type != Some(forms::FieldType::Choice) {
        return;
    }
    let forms::FieldValue::Choice(selected) = &field.value else {
        dict.remove(b"I");
        dict.remove(b"TI");
        return;
    };
    let mut indices: Vec<i64> = selected
        .iter()
        .map(|v| decode_text_string(v).text)
        .filter_map(|v| options.iter().position(|o| o.export == v))
        .filter_map(|i| i64::try_from(i).ok())
        .collect();
    indices.sort_unstable();
    indices.dedup();
    if flags.has(forms::FieldFlags::MULTI_SELECT) && !indices.is_empty() {
        dict.insert(
            Name::from(b"I"),
            Object::Array(indices.iter().map(|i| Object::Integer(*i)).collect()),
        );
    } else {
        dict.remove(b"I");
    }
    let top_index = if flags.has(forms::FieldFlags::COMBO) {
        None
    } else {
        let mut after = field.clone();
        after.options = option_records(options);
        let default_da = forms::parse_acroform(core)
            .and_then(|f| f.default_appearance)
            .unwrap_or_else(|| b"/Helv 0 Tf 0 g".to_vec());
        derive_top_index(&after, &indices, &default_da)
    };
    match top_index {
        Some(ti) => {
            dict.insert(Name::from(b"TI"), Object::Integer(ti));
        }
        None => {
            dict.remove(b"TI");
        }
    }
}

/// The value `key` would take on `field` if its own entry were removed: the
/// nearest ancestor's (§12.7.3.1), or `None`. Removing a key is only a no-op
/// "clear" when this is `None`.
fn ancestor_entry<G: ObjectGraph + ?Sized>(graph: &G, field: ObjId, key: &[u8]) -> Option<Object> {
    let mut current = graph
        .resolved(field)
        .as_dict()
        .and_then(|d| d.get(b"Parent").and_then(Object::as_reference));
    for _ in 0..forms::MAX_FIELD_TREE_DEPTH {
        let dict = graph.resolved(current?).as_dict()?;
        if let Some(v) = dict.get(key) {
            return Some(graph.resolve(v).clone());
        }
        current = dict.get(b"Parent").and_then(Object::as_reference);
    }
    None
}

/// `/Q` inherited by `field_id`: own -> ancestors -> `/AcroForm` -> 0
/// (§12.7.3.2). Bounded by the field-tree depth cap, so a `/Parent` cycle in a
/// malformed file cannot spin.
fn inherited_quadding(core: &SessionCore, field_id: ObjId) -> Quadding {
    let mut current = core
        .resolved(field_id)
        .as_dict()
        .and_then(|d| d.get(b"Parent").and_then(Object::as_reference));
    for _ in 0..forms::MAX_FIELD_TREE_DEPTH {
        let Some(id) = current else { break };
        let Some(dict) = core.resolved(id).as_dict() else {
            break;
        };
        if let Some(q) = dict
            .get(b"Q")
            .map(|o| core.resolve(o))
            .and_then(Object::as_int)
        {
            return Quadding::from_code(q);
        }
        current = dict.get(b"Parent").and_then(Object::as_reference);
    }
    let q = super::acroform_id(core)
        .and_then(|id| core.resolved(id).as_dict().cloned())
        .and_then(|d| d.get(b"Q").map(|o| core.resolve(o).clone()))
        .as_ref()
        .and_then(Object::as_int)
        .unwrap_or(0);
    Quadding::from_code(q)
}

/// Write the edit's properties onto the field dictionary.
fn write_properties(
    core: &SessionCore,
    field: &forms::Field,
    edit: &FieldEdit,
    r: &Resolved,
    dict: &mut Dict,
) -> Written {
    // Removing `/Ff` re-exposes an ancestor's flags (§12.7.3.1), so a
    // cleared word is only dropped when nothing above would take its place.
    if r.flags.0 == 0 && ancestor_entry(core, field.id, b"Ff").is_none() {
        dict.remove(b"Ff");
    } else {
        dict.insert(Name::from(b"Ff"), Object::Integer(i64::from(r.flags.0)));
    }
    if edit.max_len.is_some() {
        match r.max_len {
            Some(n) => {
                dict.insert(Name::from(b"MaxLen"), Object::Integer(n));
            }
            None => {
                dict.remove(b"MaxLen");
            }
        }
    }
    let mut tooltip_removed = false;
    match &edit.tooltip {
        Some(TooltipChoice::Text(t)) => {
            dict.insert(Name::from(b"TU"), Object::String(encode_text_string(t)));
        }
        Some(TooltipChoice::Declined) => tooltip_removed = dict.remove(b"TU").is_some(),
        Some(TooltipChoice::Undecided) | None => {}
    }
    if let Some(options) = &r.options {
        dict.insert(Name::from(b"Opt"), choice_opt_array(options));
        reindex_choice_selection(core, field, r.flags, options, dict);
    }
    write_text_keys(edit, r, dict);
    write_default_value(core, field, edit, r, dict);
    let password_value_removed = edit.password == Some(true)
        && field.field_type == Some(forms::FieldType::Text)
        && dict.remove(b"V").is_some();
    Written {
        tooltip_removed,
        password_value_removed,
    }
}

/// `/Q` (Table 222), `/DA` (§12.7.3.3) and `/TM` (Table 226).
///
/// `Some(None)` for `/Q` REMOVES the key, which is not the same fact as an
/// explicit 0: the field then INHERITS one again (§12.7.3.2).
fn write_text_keys(edit: &FieldEdit, r: &Resolved, dict: &mut Dict) {
    match edit.quadding {
        Some(Some(q)) => {
            dict.insert(Name::from(b"Q"), Object::Integer(q));
        }
        Some(None) => {
            dict.remove(b"Q");
        }
        None => {}
    }
    if let (Some(app), Some(key)) = (&edit.appearance, &r.da_key) {
        dict.insert(
            Name::from(b"DA"),
            Object::String(default_appearance_string(key, app.size, app.color)),
        );
    }
    match &edit.mapping_name {
        Some(Some(v)) => {
            dict.insert(Name::from(b"TM"), Object::String(encode_text_string(v)));
        }
        Some(None) => {
            dict.remove(b"TM");
        }
        None => {}
    }
}

/// `/DV` (Table 228). Its TYPE follows `/V`: a NAME for a button and a text
/// string everywhere else. Removing it would inherit an ancestor's default,
/// so under one a cleared default is written as the type's empty value.
fn write_default_value(
    core: &SessionCore,
    field: &forms::Field,
    edit: &FieldEdit,
    r: &Resolved,
    dict: &mut Dict,
) {
    let is_button = field.field_type == Some(forms::FieldType::Button);
    let default_value = match &r.default_selection {
        Some(Some(value)) => {
            dict.insert(Name::from(b"DV"), value.clone());
            None
        }
        Some(None) => Some(None),
        None => edit.default_value.clone(),
    };
    match &default_value {
        Some(Some(v)) => {
            let value = if is_button {
                Object::Name(Name::from(v.as_bytes()))
            } else {
                Object::String(encode_text_string(v))
            };
            dict.insert(Name::from(b"DV"), value);
        }
        Some(None) if ancestor_entry(core, field.id, b"DV").is_some() => {
            let empty = if is_button {
                Object::Name(Name::from(b"Off"))
            } else {
                Object::String(encode_text_string(""))
            };
            dict.insert(Name::from(b"DV"), empty);
        }
        Some(None) => {
            dict.remove(b"DV");
        }
        None => {}
    }
}

/// What the redraw after an edit did.
struct EditRedraw {
    regenerated: bool,
    stale: Option<String>,
    layout: LayoutDisclosure,
    password_removals: Vec<Removal>,
}

/// Whether the edit changes how the value is drawn. The baked stream depends
/// on `multiline`/`comb` (text), `combo` (choice), `/DA`, `/Q` (justification
/// is drawn into the stream), `Password` (asterisks) and the option list.
fn changes_layout(edit: &FieldEdit, options: Option<&[ChoiceOption]>) -> bool {
    edit.multiline.is_some()
        || edit.comb.is_some()
        || edit.combo.is_some()
        || edit.max_len.is_some()
        || edit.appearance.is_some()
        || edit.quadding.is_some()
        || edit.password.is_some()
        || options.is_some()
}

/// Rebuild the appearance through the ONE regenerator, so an edited field and
/// a filled one cannot disagree about how a value is drawn.
///
/// The snapshot is made truthful rather than overridden: `field` was read
/// before this command's writes, so its `/DA`, `/Q`, `/Opt`, flags and
/// `/MaxLen` are updated to the values being written. `/Q` is inheritable,
/// so clearing it resolves to the inherited justification, not to left.
fn redraw_after_edit<H: FormHost + ?Sized>(
    host: &mut H,
    field: &forms::Field,
    edit: &FieldEdit,
    r: &Resolved,
    objects: &mut Vec<ObjectWrite>,
) -> Result<EditRedraw, FormEditError> {
    let mut out = EditRedraw {
        regenerated: false,
        stale: None,
        layout: LayoutDisclosure::default(),
        password_removals: Vec::new(),
    };
    if !changes_layout(edit, r.options.as_deref()) {
        return Ok(out);
    }
    let mut field = field.clone();
    field.flags = r.flags;
    field.max_len = r.max_len;
    if edit.password == Some(true) {
        out.password_removals = superseded_session_appearances(host.core(), &field);
    }
    if let (Some(app), Some(key)) = (&edit.appearance, &r.da_key) {
        field.default_appearance = Some(default_appearance_string(key, app.size, app.color));
    }
    if let Some(options) = &r.options {
        field.options = option_records(options);
    }
    if let Some(q) = edit.quadding {
        field.own_quadding = q.map(Quadding::from_code);
        field.quadding = match field.own_quadding {
            Some(own) => own,
            None => inherited_quadding(host.core(), field.id),
        };
    }
    let staged = edit.appearance.as_ref().map(staged_font);
    let precedence = host.rich_style_precedence();
    let redraw = regen_after_property_change(
        host.core_mut(),
        precedence,
        &field,
        r.flags,
        objects,
        &PendingWidgetEdit::default(),
        staged.as_ref(),
        &mut out.layout,
    )?;
    if redraw == Redraw::Unchanged && edit.appearance.is_some() {
        out.stale = Some(
            "pdfcer wrote this field's /DA but did NOT redraw its appearance -- pdfcer's \
             check-box and radio artwork is drawn as shapes, not from /DA, so the widget \
             looks exactly as before; a processor that regenerates appearances from /DA \
             may show the new font or colour"
                .to_owned(),
        );
    }
    out.regenerated = redraw == Redraw::Rebuilt;
    Ok(out)
}
