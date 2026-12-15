//! Moving a radio member from one radio group into another (§12.7.4.2.3:
//! a member's identity is the non-`Off` key of its `/AP /N`), including into
//! a group that does not exist yet.

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree::page_slots;
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::checkpoint;
use pdfcer_session::fold;
use pdfcer_session::history::{Command, ObjectWrite, Removal};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

use super::author_kernel::place_new_field;
use super::author_merge::promote_merged_field;
use super::prune::remove_fields_from_form;
use super::radio_state::{
    field_has_opt, fresh_radio_state, pending_on_states, radio_export_collision,
    rename_appearance_state,
};
use super::tree::{deletion_preflight, refuse_in_page_tree, sweep_action_targets};
use super::{FieldRefusal, FormEditError};
use crate::forms;
use crate::forms_author::{self, FieldPath, FieldShape};

/// What `FormsMut::move_widget_to_field` did.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct WidgetRegroup {
    /// The moved widget. Its object number is unchanged.
    pub widget: ObjId,
    /// The on-state (export value) it carries in its new group: its old one,
    /// or a fresh one when the old one was already a member's there.
    pub on_state: Option<String>,
    /// Whether the source group was left with no buttons and removed.
    pub source_removed: bool,
    /// Whether the target named no field, so the move created it as a new
    /// radio group with this button its first member.
    pub target_created: bool,
    /// Action target names (`/ResetForm`, `/SubmitForm`, `/Hide`) that named
    /// the removed source group and now name nothing. Zero when the source
    /// survives.
    pub action_targets_orphaned: usize,
    /// One line per thing the move decided on its own (a renamed on-state,
    /// a removed source group, a cleared selection).
    pub disclosures: Vec<String>,
}

/// Field keys a merged field+widget sheds when it becomes only a widget.
/// `/AA` stays: a widget's own triggers (`/E`, `/X`, `/D`, `/U`) live there.
const SHED_KEYS: &[&[u8]] = &[
    b"T", b"FT", b"Kids", b"Ff", b"V", b"DV", b"Opt", b"TU", b"TM", b"MaxLen", b"Q", b"DS", b"RV",
    b"TI", b"I",
];

/// Workspace-internal body of `FormsMut::move_widget_to_field`.
///
/// # Errors
///
/// As that verb.
pub fn move_widget_to_field<H: SessionHost + ?Sized>(
    host: &mut H,
    fqn: &str,
    index: usize,
    target_fqn: &str,
) -> Result<WidgetRegroup, FormEditError> {
    if names_no_field(host.core(), target_fqn) {
        return move_widget_to_new_field(host, fqn, index, target_fqn);
    }
    move_widget_to_existing_field(host, fqn, index, target_fqn)
}

fn names_no_field(core: &SessionCore, fqn: &str) -> bool {
    matches!(
        forms_author::resolve_field_path(core, fqn),
        Ok(FieldPath::Vacant { .. })
    )
}

fn out_of_range(fqn: &str, index: usize, widgets: usize) -> FormEditError {
    FormEditError::WidgetIndexOutOfRange {
        name: fqn.to_owned(),
        index,
        widgets,
    }
}

fn move_widget_to_existing_field<H: SessionHost + ?Sized>(
    host: &mut H,
    fqn: &str,
    index: usize,
    target_fqn: &str,
) -> Result<WidgetRegroup, FormEditError> {
    let source = deletion_preflight(host.core(), fqn)?;
    let target = deletion_preflight(host.core(), target_fqn)?;
    refuse_regroup(host.core(), &source, &target)?;
    let Some(member) = source.widgets.get(index).cloned() else {
        return Err(out_of_range(fqn, index, source.widgets.len()));
    };
    let mut disclosures = Vec::new();
    let (widget, on_state) = regrouped_widget(host.core(), &member, &target, &mut disclosures)?;
    let source_removed = source.widgets.len() == 1;
    let (mut objects, removals, orphaned) = release_from_source(
        host.core(),
        &source,
        &member,
        source_removed,
        &mut disclosures,
    )?;
    objects.extend(adopt_into_target(host.core_mut(), &target, member.id)?);
    objects.push(ObjectWrite {
        id: member.id,
        before: host.core().state.get(&member.id).cloned(),
        after: Some(Object::Dict(widget)),
    });
    apply::commit(
        host,
        Command {
            kind: CommandKind::MoveWidgetToField,
            objects,
            removals,
            trailer: None,
        },
    );
    Ok(WidgetRegroup {
        widget: member.id,
        on_state: on_state.map(|s| String::from_utf8_lossy(&s).into_owned()),
        source_removed,
        target_created: false,
        action_targets_orphaned: orphaned,
        disclosures,
    })
}

fn refuse_regroup(
    core: &SessionCore,
    source: &forms::Field,
    target: &forms::Field,
) -> Result<(), FormEditError> {
    refuse_unless_plain_radio(core, source)?;
    refuse_unless_plain_radio(core, target)?;
    if source.id == target.id {
        return Err(FieldRefusal::WidgetAlreadyInField {
            fqn: target.fully_qualified_name.clone(),
        }
        .into());
    }
    Ok(())
}

/// Refuse a field that is not a radio group, or whose on-states index an
/// `/Opt`.
fn refuse_unless_plain_radio(core: &SessionCore, f: &forms::Field) -> Result<(), FormEditError> {
    let fqn = f.fully_qualified_name.clone();
    if f.button_kind != Some(forms::ButtonKind::Radio) {
        return Err(FieldRefusal::NotARadioGroup { fqn }.into());
    }
    if field_has_opt(core, f.id) {
        return Err(FieldRefusal::RadioGroupUsesPositionalOpt { fqn }.into());
    }
    Ok(())
}

/// The widget dictionary as a member of `target`: field keys shed when it
/// was merged, `/Parent` set, on-state claimed, `/AS` agreeing with the
/// target's `/V`.
fn regrouped_widget(
    core: &SessionCore,
    member: &forms::Widget,
    target: &forms::Field,
    disclosures: &mut Vec<String>,
) -> Result<(Dict, Option<Vec<u8>>), FormEditError> {
    let Some(Object::Dict(dict)) = core.value(member.id) else {
        return Err(FieldRefusal::NotAWidget { id: member.id.num }.into());
    };
    let mut widget = dict.clone();
    if member.merged {
        for key in SHED_KEYS {
            widget.remove(key);
        }
    }
    widget.insert(Name::from(b"Parent"), Object::Reference(target.id));
    if let Some(taken) = radio_export_collision(core, target.id, &widget, &[]) {
        let fresh = fresh_radio_state(core, target.id, &taken);
        inline_appearance_dicts(core, &mut widget);
        rename_appearance_state(&mut widget, &mut [], &taken, &fresh);
        disclosures.push(format!(
            "move: \"{}\" already exports \"{}\", so the moved button exports \"{}\".",
            target.fully_qualified_name,
            String::from_utf8_lossy(&taken),
            String::from_utf8_lossy(&fresh),
        ));
    }
    let on_state = pending_on_states(core, &widget, &[]).into_iter().next();
    let selected = matches!(
        (&target.value, &on_state),
        (forms::FieldValue::Name(v), Some(s)) if v == s
    );
    let shown: &[u8] = match (&on_state, selected) {
        (Some(s), true) => s,
        _ => b"Off",
    };
    widget.insert(Name::from(b"AS"), Object::Name(Name::from(shown)));
    Ok((widget, on_state))
}

/// Copy `/AP` and its `/N`, `/D`, `/R` sub-dictionaries inline, so a rename
/// touches this widget alone and never an object another widget shares. The
/// appearance streams themselves stay shared.
fn inline_appearance_dicts(core: &SessionCore, widget: &mut Dict) {
    let Some(mut ap) = widget
        .get(b"AP")
        .and_then(|o| core.resolve(o).as_dict().cloned())
    else {
        return;
    };
    for key in [&b"N"[..], b"D", b"R"] {
        if let Some(Object::Reference(_)) = ap.get(key)
            && let Some(d) = ap.get(key).and_then(|o| core.resolve(o).as_dict().cloned())
        {
            ap.insert(Name::from(key), Object::Dict(d));
        }
    }
    widget.insert(Name::from(b"AP"), Object::Dict(ap));
}

type Released = (Vec<ObjectWrite>, Vec<Removal>, usize);

/// The source side: either the whole source field leaves the form (the
/// widget was its last), or the widget leaves its `/Kids`.
fn release_from_source(
    core: &SessionCore,
    source: &forms::Field,
    member: &forms::Widget,
    source_removed: bool,
    disclosures: &mut Vec<String>,
) -> Result<Released, FormEditError> {
    let name = source.fully_qualified_name.clone();
    if source_removed {
        let (orphaned, _) = sweep_action_targets(core, &|n: &str| n == name, None);
        let (writes, emptied) = remove_fields_from_form(core, &[source.id])?;
        // A merged member IS the source dict, and it lives on as the widget.
        let doomed: Vec<ObjId> = (!member.merged)
            .then_some(source.id)
            .into_iter()
            .chain(emptied)
            .collect();
        refuse_in_page_tree(core, &format!("the form field {name:?}"), &doomed)?;
        let removals = doomed
            .into_iter()
            .map(|id| Removal {
                id,
                was_deleted: core.deleted.contains(&id),
                is_deleted: true,
            })
            .collect();
        disclosures.push(format!(
            "move: \"{name}\" had no other buttons, so it was removed from the form."
        ));
        return Ok((writes, removals, orphaned));
    }
    let Some(Object::Dict(dict)) = core.value(source.id) else {
        return Err(FormEditError::NotADictionary {
            id: source.id,
            key: "Kids",
        });
    };
    let mut updated = dict.clone();
    if let Some(Object::Array(kids)) = updated.get(b"Kids").cloned() {
        let kept: Vec<Object> = kids
            .into_iter()
            .filter(|o| o.as_reference() != Some(member.id))
            .collect();
        updated.insert(Name::from(b"Kids"), Object::Array(kept));
    }
    if matches!(&source.value, forms::FieldValue::Name(v) if member.on_states.contains(v)) {
        updated.insert(Name::from(b"V"), Object::Name(Name::from(b"Off")));
        disclosures.push(format!(
            "move: \"{name}\" was selected on the moved button, so it is now unselected."
        ));
    }
    let write = ObjectWrite {
        id: source.id,
        before: core.state.get(&source.id).cloned(),
        after: Some(Object::Dict(updated)),
    };
    Ok((vec![write], Vec::new(), 0))
}

/// The target side: `widget` appended to its `/Kids`, splitting a merged
/// target into field + one kid first.
fn adopt_into_target(
    core: &mut SessionCore,
    target: &forms::Field,
    widget: ObjId,
) -> Result<Vec<ObjectWrite>, FormEditError> {
    let shape = match forms_author::resolve_field_path(&*core, &target.fully_qualified_name) {
        Ok(FieldPath::Terminal { shape, .. }) => shape,
        _ => {
            return Err(FormEditError::FieldNotFound {
                name: target.fully_qualified_name.clone(),
            });
        }
    };
    let Some(Object::Dict(dict)) = core.value(target.id) else {
        return Err(FormEditError::NotADictionary {
            id: target.id,
            key: "Kids",
        });
    };
    let dict = dict.clone();
    let mut updated = dict.clone();
    // A field with an empty `/Kids` and no widget keys of its own (as a new
    // group starts) has no widget to split off.
    let empty_group = dict
        .get(b"Kids")
        .is_some_and(|k| core.resolve(k).as_array().is_some_and(<[Object]>::is_empty))
        && dict.get(b"Subtype").is_none();
    let (mut writes, mut kids) = match shape {
        FieldShape::MergedSingleWidget if !empty_group => {
            let slots = page_slots(&*core)?;
            let (writes, promoted, _) =
                promote_merged_field(core, target.id, &dict, &mut updated, &slots, None)?;
            (writes, vec![Object::Reference(promoted)])
        }
        _ => {
            let kids = dict
                .get(b"Kids")
                .and_then(|o| core.resolve(o).as_array().map(<[Object]>::to_vec))
                .unwrap_or_default();
            (Vec::new(), kids)
        }
    };
    kids.push(Object::Reference(widget));
    updated.insert(Name::from(b"Kids"), Object::Array(kids));
    writes.push(ObjectWrite {
        id: target.id,
        before: core.state.get(&target.id).cloned(),
        after: Some(Object::Dict(updated)),
    });
    Ok(writes)
}

/// [`move_widget_to_existing_field`] when `target_fqn` names no field.
fn move_widget_to_new_field<H: SessionHost + ?Sized>(
    host: &mut H,
    fqn: &str,
    index: usize,
    target_fqn: &str,
) -> Result<WidgetRegroup, FormEditError> {
    let source = deletion_preflight(host.core(), fqn)?;
    refuse_unless_plain_radio(host.core(), &source)?;
    let Some(member) = source.widgets.get(index) else {
        return Err(out_of_range(fqn, index, source.widgets.len()));
    };
    let selected = match &source.value {
        forms::FieldValue::Name(v) => member.on_states.iter().find(|s| *s == v).cloned(),
        _ => None,
    };
    let before = checkpoint::checkpoint(host.core());
    create_radio_group(host, target_fqn, source.flags, selected.as_deref())?;
    match move_widget_to_existing_field(host, fqn, index, target_fqn) {
        Ok(mut out) => {
            fold::coalesce(host, 2, CommandKind::MoveWidgetToField);
            out.target_created = true;
            out.disclosures.push(format!(
                "move: no field was named \"{target_fqn}\", so a new radio group was \
                 made with the button its only member."
            ));
            Ok(out)
        }
        Err(e) => {
            checkpoint::abandon(host, before);
            Err(e)
        }
    }
}

/// Commit an empty radio group at `fqn`, with `flags` as its `/Ff` and `/V`
/// either `selected` or `Off`.
fn create_radio_group<H: SessionHost + ?Sized>(
    host: &mut H,
    fqn: &str,
    flags: forms::FieldFlags,
    selected: Option<&[u8]>,
) -> Result<ObjId, FormEditError> {
    let FieldPath::Vacant { deepest, remaining } =
        forms_author::resolve_field_path(host.core(), fqn)?
    else {
        return Err(forms_author::FormAuthorError::NameIsGroupingNode {
            fqn: fqn.to_owned(),
        }
        .into());
    };
    let number = host
        .core_mut()
        .alloc_number()
        .ok_or(FormEditError::ObjectNumbersExhausted)?;
    let field_id = ObjId::new(number, 0);
    let (mut objects, parent, partial) =
        place_new_field(host.core_mut(), deepest, &remaining, field_id)?;
    let mut d = Dict::new();
    d.insert(Name::from(b"FT"), Object::Name(Name::from(b"Btn")));
    d.insert(Name::from(b"Ff"), Object::Integer(i64::from(flags.0)));
    d.insert(
        Name::from(b"T"),
        Object::String(pdfcer_fonts::textstring::encode_text_string(&partial)),
    );
    d.insert(
        Name::from(b"V"),
        Object::Name(Name::from(selected.unwrap_or(b"Off"))),
    );
    d.insert(Name::from(b"Kids"), Object::Array(Vec::new()));
    if let Some(p) = parent {
        d.insert(Name::from(b"Parent"), Object::Reference(p));
    }
    objects.push(ObjectWrite {
        id: field_id,
        before: None,
        after: Some(Object::Dict(d)),
    });
    apply::commit(
        host,
        Command {
            kind: CommandKind::MoveWidgetToField,
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );
    Ok(field_id)
}
