//! Deleting fields, grouping nodes and single widgets (ISO 32000-1
//! §12.7.3.2, §12.5.2).

use pdfcer_model::object::{Name, ObjId, Object};
use pdfcer_model::page_tree::page_slots;
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, ObjectWrite, Removal};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

use super::FormEditError;
use super::outcome::{FieldDeletion, FieldGroupDeletion};
use super::prune::remove_fields_from_form;
use super::tree::{
    deletion_preflight, group_deletion_preflight, refuse_in_page_tree, set_widget_as,
    sweep_action_targets, unlist_widgets,
};

/// Workspace-internal body of `FormsMut::delete_field`.
///
/// # Errors
///
/// As that verb.
pub fn delete_field<H: SessionHost + ?Sized>(
    host: &mut H,
    fqn: &str,
) -> Result<FieldDeletion, FormEditError> {
    let field = deletion_preflight(host.core(), fqn)?;
    let slots = page_slots(host.core())?;

    // Counted BEFORE anything is removed, off the document as it still
    // stands, and deliberately not repaired -- see
    // `FieldDeletion::action_targets_orphaned`. A terminal field has no
    // descendants, so the match is exact rather than prefixed.
    let deleted_name = field.fully_qualified_name.clone();
    let (action_targets_orphaned, _) =
        sweep_action_targets(host.core(), &|name: &str| name == deleted_name, None);

    let widget_ids: Vec<ObjId> = field
        .widgets
        .iter()
        .filter(|w| !w.merged)
        .map(|w| w.id)
        .collect();
    let objects = unlist_widgets(host.core(), &field.widgets, &slots)?;

    let (form_writes, emptied) = remove_fields_from_form(host.core(), &[field.id])?;
    let mut objects = objects;
    objects.extend(form_writes);

    // REFUSE before committing if any object about to be removed is a
    // page-tree node. See `refuse_if_in_page_tree`: a fuzzer found a form
    // whose `/Fields` named a `/Page`, and the release build has no
    // postcondition to catch it.
    let doomed: Vec<ObjId> = std::iter::once(field.id)
        .chain(widget_ids.iter().copied())
        .chain(emptied.iter().copied())
        .collect();
    refuse_in_page_tree(host.core(), &format!("the form field {fqn:?}"), &doomed)?;

    // The field dict, its non-merged widgets, and every grouping node the
    // removal emptied. A merged widget IS the field dict, so it is not
    // deleted twice.
    let removals = removals_of(host.core(), &doomed);

    apply::commit(
        host,
        Command {
            kind: CommandKind::DeleteFormField,
            objects,
            removals,
            trailer: None,
        },
    );
    Ok(FieldDeletion {
        widgets_removed: field.widgets.len(),
        field_removed: true,
        selection_cleared: false,
        emptied_parents: emptied.len(),
        action_targets_orphaned,
    })
}

/// Workspace-internal body of `FormsMut::field_group_deletion_preview`.
///
/// # Errors
///
/// As that verb.
pub fn field_group_deletion_preview<H: SessionHost + ?Sized>(
    host: &mut H,
    fqn: &str,
) -> Result<FieldGroupDeletion, FormEditError> {
    let (_, preview) = group_deletion_preflight(host.core(), fqn)?;
    Ok(preview)
}

/// Workspace-internal body of `FormsMut::delete_field_group`.
///
/// # Errors
///
/// As that verb.
pub fn delete_field_group<H: SessionHost + ?Sized>(
    host: &mut H,
    fqn: &str,
) -> Result<FieldGroupDeletion, FormEditError> {
    let (terminals, preview) = group_deletion_preflight(host.core(), fqn)?;
    let slots = page_slots(host.core())?;

    // Every widget of every terminal, and every terminal's own id. A
    // merged widget IS the field dict (§12.7.3.1's one-widget
    // short-hand), so it must not be listed for deletion twice — the
    // same filter `delete_field` applies, for the same reason.
    let mut widgets: Vec<crate::forms::Widget> = Vec::new();
    let mut widget_ids: Vec<ObjId> = Vec::new();
    let mut field_ids: Vec<ObjId> = Vec::new();
    for field in &terminals {
        field_ids.push(field.id);
        for w in &field.widgets {
            if !w.merged {
                widget_ids.push(w.id);
            }
            widgets.push(w.clone());
        }
    }

    // One page write per page, not one per widget: `unlist_widgets`
    // groups by page because two writes to one page dict computed from
    // the same pre-command state overwrite rather than compose. A
    // subtree spanning pages is exactly the case that makes that bite.
    let mut objects = unlist_widgets(host.core(), &widgets, &slots)?;
    let (form_writes, emptied) = remove_fields_from_form(host.core(), &field_ids)?;
    objects.extend(form_writes);

    // Same guard as `delete_field`, at its own removal set rather than
    // borrowed from it. The two build their sets in different functions,
    // and a guard added to one is exactly the kind of fix that leaves the
    // other broken beside it.
    let doomed: Vec<ObjId> = field_ids
        .iter()
        .copied()
        .chain(widget_ids.iter().copied())
        .chain(emptied.iter().copied())
        .collect();
    refuse_in_page_tree(host.core(), &format!("the form field {fqn:?}"), &doomed)?;

    let removals = removals_of(host.core(), &doomed);

    apply::commit(
        host,
        Command {
            kind: CommandKind::DeleteFormField,
            objects,
            removals,
            trailer: None,
        },
    );

    // `nodes_removed` is reported from what the cascade ACTUALLY emptied,
    // not from the preview's prediction. The two agree today; reporting
    // the prediction would make them agree even on the day they stop.
    //
    // They are two INDEPENDENT derivations of one set — `emptied` is
    // `remove_fields_from_form`'s fixed point over the field ids,
    // `preview.nodes` is a walk of the group tree — so their agreement
    // is a real invariant and worth catching in dev rather than
    // discovering as a wrong number in a disclosure. Not a hard assert:
    // a miscount must not take down an operator's session over a
    // reporting discrepancy when the document edit itself is committed
    // and sound.
    debug_assert_eq!(
        emptied.len(),
        preview.nodes.len(),
        "grouping-node cascade and prediction disagree for {fqn:?}: \
         emptied {:?} vs predicted {:?}",
        emptied.len(),
        preview.nodes,
    );
    // Counted BEFORE the removal, off the document as it still stands,
    // and by PREFIX because a grouping node takes its whole subtree.
    let group_prefix = format!("{fqn}.");
    let (action_targets_orphaned, _) = sweep_action_targets(
        host.core(),
        &|name: &str| name == fqn || name.starts_with(&group_prefix),
        None,
    );
    // ONE DERIVATION IN, ONE DERIVATION OUT (`Pass 190.0`).
    //
    // This used to be `nodes_removed: emptied.len(), ..preview` — the
    // COUNT from the cascade and the LIST from the prediction, spliced
    // into one struct by a struct-update. Two names for one quantity,
    // filled from two different walks.
    //
    // And the two shells read different ones. `pdfcer` prints
    // `nodes_removed`; `pdfcer-gui` prints `nodes.len() - 1`, with a comment
    // saying it reads the list "so the number and the keys just purged
    // cannot disagree" — reasoning that was exactly right about the hazard
    // and pointed at the wrong field. So the same deletion on the same
    // document reported different numbers depending on which program the
    // operator ran, and `--dry-run` disagreed with the real run on a
    // DESTRUCTIVE verb.
    //
    // The two walks now agree by construction (both keyed by object id),
    // so this could be left as a splice. It is not, because "they agree"
    // is a property of today's code and "there is only one of them" is a
    // property of the type. The list is truncated to the cascade's own
    // membership rather than to its length: a name whose node the cascade
    // did not take must not appear in the list either.
    let mut nodes = preview.nodes;
    if nodes.len() > emptied.len() {
        nodes.truncate(emptied.len());
    }
    let nodes_removed = nodes.len();
    Ok(FieldGroupDeletion {
        nodes,
        nodes_removed,
        action_targets_orphaned,
        ..preview
    })
}

/// Workspace-internal body of `FormsMut::delete_widget`.
///
/// # Errors
///
/// As that verb.
pub fn delete_widget<H: SessionHost + ?Sized>(
    host: &mut H,
    fqn: &str,
    index: usize,
) -> Result<FieldDeletion, FormEditError> {
    let field = deletion_preflight(host.core(), fqn)?;
    let Some(widget) = field.widgets.get(index).cloned() else {
        return Err(FormEditError::WidgetIndexOutOfRange {
            name: fqn.to_owned(),
            index,
            widgets: field.widgets.len(),
        });
    };

    // Rule 3: the last widget takes the whole field with it. Delegated
    // rather than reimplemented, so the two paths cannot disagree about
    // what "gone" means.
    if field.widgets.len() == 1 {
        return delete_field(host, fqn);
    }

    let slots = page_slots(host.core())?;
    let mut objects = unlist_widgets(host.core(), std::slice::from_ref(&widget), &slots)?;

    // Rule 2: did this widget hold the field's value?
    let held_selection = match &field.value {
        crate::forms::FieldValue::Name(v) => widget.on_states.iter().any(|s| s == v),
        _ => false,
    };

    // The field dict loses this kid from /Kids, and (rule 2) its /V.
    objects.push(kids_pruned_write(
        host.core(),
        &field,
        widget.id,
        held_selection,
    )?);

    // Rule 2 continued: every REMAINING kid goes to /Off, because the
    // value they were agreeing with no longer exists.
    if held_selection {
        for w in field.widgets.iter().filter(|w| w.id != widget.id) {
            objects.push(set_widget_as(host.core(), w.id, b"Off")?);
        }
    }

    // Third route, guarded on its own terms. A widget annotation that is
    // ALSO a page is the same collision one level down, and `delete_widget`
    // reaches it without going through either verb above.
    if !widget.merged {
        refuse_in_page_tree(
            host.core(),
            &format!("the form field {fqn:?}"),
            &[widget.id],
        )?;
    }

    let removals = if widget.merged {
        // Unreachable (a merged widget is a one-widget field, delegated
        // above); deleting the field dict here would take its siblings.
        Vec::new()
    } else {
        vec![Removal {
            id: widget.id,
            was_deleted: host.core().deleted.contains(&widget.id),
            is_deleted: true,
        }]
    };

    apply::commit(
        host,
        Command {
            kind: CommandKind::DeleteFormField,
            objects,
            removals,
            trailer: None,
        },
    );
    Ok(FieldDeletion {
        widgets_removed: 1,
        field_removed: false,
        selection_cleared: held_selection,
        emptied_parents: 0,
        // The field and its name survive, so no action is orphaned.
        action_targets_orphaned: 0,
    })
}

/// Removal records for the ids that exist in the document, in the order given.
fn removals_of(core: &SessionCore, ids: &[ObjId]) -> Vec<Removal> {
    ids.iter()
        .copied()
        .filter(|id| core.base.get(*id).is_some() || core.state.contains_key(id))
        .map(|id| Removal {
            id,
            was_deleted: core.deleted.contains(&id),
            is_deleted: true,
        })
        .collect()
}

/// The write that drops `widget` from `field`'s `/Kids`, and sets `/V` to
/// `/Off` when the widget held the selection.
fn kids_pruned_write(
    core: &SessionCore,
    field: &crate::forms::Field,
    widget: ObjId,
    clear_selection: bool,
) -> Result<ObjectWrite, FormEditError> {
    let Some(Object::Dict(field_dict)) = core.value(field.id) else {
        return Err(FormEditError::NotADictionary {
            id: field.id,
            key: "Kids",
        });
    };
    let mut updated = field_dict.clone();
    if let Some(Object::Array(kids)) = updated.get(b"Kids").cloned() {
        let pruned: Vec<Object> = kids
            .into_iter()
            .filter(|o| o.as_reference() != Some(widget))
            .collect();
        updated.insert(Name::from(b"Kids"), Object::Array(pruned));
    }
    if clear_selection {
        updated.insert(Name::from(b"V"), Object::Name(Name::from(b"Off")));
    }
    Ok(ObjectWrite {
        id: field.id,
        before: core.state.get(&field.id).cloned(),
        after: Some(Object::Dict(updated)),
    })
}
