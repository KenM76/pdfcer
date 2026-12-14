//! The field-tree lookups the delete and rename verbs share: which pages list
//! a widget, which actions name a field, and the guards a field deletion runs first (ISO 32000-1
//! §12.7.3, §12.7.4).

use std::collections::{BTreeMap, BTreeSet};

use pdfcer_annot::verbs::remove_from_annots;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Name, ObjId, Object};
use pdfcer_model::page_tree::PageSlot;
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::session::SessionCore;

use super::outcome::FieldGroupDeletion;
use super::prune::field_subtree_ids;
use super::{FormEditError, check_certification, refuse_if_encrypted};
/// **Find — and optionally repair — every action that names a field by
/// fully-qualified name** (`Pass 184.0`).
///
/// Returns how many name strings matched, and the object writes that
/// would repair them. With `replacement` as `None` nothing is rewritten
/// and the count alone comes back, which is the delete case: pdfcer can
/// say what a deletion orphaned but has nothing to repoint it at.
///
/// # Two passes, because a target list may live in its own object
///
/// `/Fields` and `/Hide`'s `/T` are ordinary values, so a producer may
/// write `5 0 R` instead of an inline array.
/// [`crate::forms::retarget_action_field_names`] does not follow references —
/// that is what makes a per-object sweep complete without a graph walk —
/// so it reports those ids and the second pass below visits them.
///
/// Missing that case would repair most buttons and silently leave the
/// rest, which is worse than repairing none: a partial repair reads as a
/// complete one.
///
/// # What it will not touch
///
/// JavaScript. Scripts name fields constantly and `R55` requires every
/// script carrier to round-trip byte-identical; rewriting inside one is a
/// corruption with good intentions. A form whose logic lives in a script
/// is not made correct by this and the disclosure must not imply it is.
pub fn sweep_action_targets(
    core: &SessionCore,
    matches: &dyn Fn(&str) -> bool,
    replacement: Option<&dyn Fn(&str) -> String>,
) -> (usize, Vec<ObjectWrite>) {
    let mut matched = 0usize;
    let mut writes: Vec<ObjectWrite> = Vec::new();
    let mut deferred_ids: Vec<ObjId> = Vec::new();

    // Pass 1 — every live object, looking for action dictionaries.
    for id in core.live_object_ids() {
        let Some(value) = core.value(id).cloned() else {
            continue;
        };
        let mut offer = |name: &str| -> Option<String> {
            if !matches(name) {
                return None;
            }
            matched = matched.saturating_add(1);
            replacement.map(|r| r(name))
        };
        let (rewritten, deferred) = crate::forms::retarget_action_field_names(&value, &mut offer);
        deferred_ids.extend(deferred.into_iter().map(|d| d.id));
        if let Some(new) = rewritten {
            writes.push(ObjectWrite {
                id,
                before: core.state.get(&id).cloned(),
                after: Some(new),
            });
        }
    }

    // Pass 2 — the target lists that live in their own objects. Deduped
    // because one array object may be shared by several actions, and
    // rewriting it twice would double the count and stage two writes for
    // one object.
    deferred_ids.sort_unstable();
    deferred_ids.dedup();
    for id in deferred_ids {
        if writes.iter().any(|w| w.id == id) {
            continue;
        }
        let Some(value) = core.value(id).cloned() else {
            continue;
        };
        let mut offer = |name: &str| -> Option<String> {
            if !matches(name) {
                return None;
            }
            matched = matched.saturating_add(1);
            replacement.map(|r| r(name))
        };
        if let Some(new) = crate::forms::retarget_target_list(&value, &mut offer) {
            writes.push(ObjectWrite {
                id,
                before: core.state.get(&id).cloned(),
                after: Some(new),
            });
        }
    }

    (matched, writes)
}

/// An [`ObjectWrite`] setting a Shape-B widget dict's `/AS` to `state`,
/// preserving every other key.
pub fn set_widget_as(
    core: &SessionCore,
    widget_id: ObjId,
    state: &[u8],
) -> Result<ObjectWrite, FormEditError> {
    let Some(Object::Dict(dict)) = core.value(widget_id) else {
        return Err(FormEditError::NotADictionary {
            id: widget_id,
            key: "AS",
        });
    };
    let before = core.state.get(&widget_id).cloned();
    let mut updated = dict.clone();
    updated.insert(Name::from(b"AS"), Object::Name(Name(state.to_vec())));
    Ok(ObjectWrite {
        id: widget_id,
        before,
        after: Some(Object::Dict(updated)),
    })
}

/// The page a widget appears on: its `/P` back-reference, or (failing
/// that) the page whose `/Annots` array lists the widget id.
pub fn page_of_widget(
    core: &SessionCore,
    widget: &crate::forms::Widget,
    slots: &[PageSlot],
) -> Option<ObjId> {
    if let Some(p) = widget.page
        && slots.iter().any(|s| s.id == p)
    {
        return Some(p);
    }
    let graph = core;
    for slot in slots {
        if let Some(Object::Dict(page)) = core.value(slot.id) {
            let annots = page.get(b"Annots").map(|o| graph.resolve(o));
            if let Some(arr) = annots.and_then(Object::as_array)
                && arr.iter().any(|o| o.as_reference() == Some(widget.id))
            {
                return Some(slot.id);
            }
        }
    }
    None
}

/// Un-list `widgets` from whichever pages carry them, returning the page
/// writes.
///
/// Grouped by page so each page is written ONCE. Two writes to one page
/// dict computed from the same pre-command state overwrite rather than
/// compose — the defect that broke `flatten_fields` and again F1's
/// promotion, both of which produced documents that parsed and drew the
/// wrong picture.
pub fn unlist_widgets(
    core: &SessionCore,
    widgets: &[crate::forms::Widget],
    slots: &[PageSlot],
) -> Result<Vec<ObjectWrite>, FormEditError> {
    let mut by_page: BTreeMap<ObjId, Vec<ObjId>> = BTreeMap::new();
    for w in widgets {
        if let Some(page_id) = page_of_widget(core, w, slots) {
            by_page.entry(page_id).or_default().push(w.id);
        }
    }
    let mut writes = Vec::new();
    for (page_id, ids) in by_page {
        let Some(Object::Dict(page_dict)) = core.value(page_id) else {
            continue;
        };
        let mut updated = page_dict.clone();
        // An indirect `/Annots` array shared between pages is its own
        // object and returns its own write; an inline one is composed
        // into the page dict here.
        if let Some(shared) = remove_from_annots(core, &mut updated, &ids) {
            writes.push(shared);
        } else {
            writes.push(ObjectWrite {
                id: page_id,
                before: core.state.get(&page_id).cloned(),
                after: Some(Object::Dict(updated)),
            });
        }
    }
    Ok(writes)
}

/// Resolve `fqn` to a terminal field and run the guards every field deletion
/// shares: encryption, then strict certification (a deletion is a structural
/// change, which certification freezes).
///
/// # Errors
///
/// [`FormEditError::DocumentEncrypted`], [`FormEditError::CertificationForbidsChange`],
/// [`FormEditError::FieldNotFound`], or the authoring refusal when `fqn` names a
/// grouping node.
pub fn deletion_preflight(
    core: &SessionCore,
    fqn: &str,
) -> Result<crate::forms::Field, FormEditError> {
    refuse_if_encrypted(core)?;
    // STRICT, not the `/P`-aware fill gate: removing a field changes the
    // form's structure, which is what certification exists to freeze.
    check_certification(core)?;
    let form = crate::forms::parse_acroform(core).ok_or_else(|| FormEditError::FieldNotFound {
        name: fqn.to_owned(),
    })?;
    let field = form
        .fields
        .iter()
        .find(|f| f.fully_qualified_name == fqn)
        .cloned()
        .ok_or_else(|| FormEditError::FieldNotFound {
            name: fqn.to_owned(),
        })?;
    Ok(field)
}

/// Resolve a grouping node, run the deletion gates, and describe what
/// would go. Shared by the preview and the deletion so the two cannot
/// disagree about either the gates or the removal set.
///
/// Returns the terminal fields themselves (which the deletion needs for
/// their widgets) alongside the caller-facing description.
///
/// The `nodes_removed` in the returned description is a **prediction**:
/// the named node plus every ancestor the removal would empty. The
/// deletion overwrites it with what the cascade actually did.
pub fn group_deletion_preflight(
    core: &SessionCore,
    fqn: &str,
) -> Result<(Vec<crate::forms::Field>, FieldGroupDeletion), FormEditError> {
    refuse_if_encrypted(core)?;
    // STRICT, matching `deletion_preflight`: removing a subtree is a
    // structural change to the form, which is what certification freezes.
    check_certification(core)?;

    let form = crate::forms::parse_acroform(core).ok_or_else(|| FormEditError::FieldNotFound {
        name: fqn.to_owned(),
    })?;

    // A GROUPING node specifically. A terminal's name reaching here is a
    // caller error, not a request to delete that terminal — see the
    // preview's `# Errors`.
    //
    // The two failures are reported apart because they mean opposite
    // things to whoever reads them. "This name is a terminal" is a wrong
    // verb on a document that is fine; "no such name" is a wrong name.
    // Collapsing them told an operator their visible field did not
    // exist.
    // EVERY NODE BEARING THIS NAME, BY ID — not "the one node called
    // this" (`Pass 190.0`).
    //
    // Two grouping nodes share one fully qualified name more easily than
    // the model suggests, and neither way is malformed:
    //
    // * §12.7.3.2 — a node with **no `/T`** contributes no segment, so it
    //   silently ALIASES its parent's name. `A -> (no /T) -> X` gives two
    //   nodes both called `A`.
    // * Nothing forbids two siblings with the **same `/T`**.
    //
    // A `Vec<String>` cannot represent two nodes bearing one name, and the
    // cascade this list is checked against is keyed by OBJECT. That is the
    // whole disagreement: the prediction collapsed n nodes to one entry
    // while the removal took all n.
    let named: Vec<&crate::forms::FieldGroupNode> = form
        .groups
        .iter()
        .filter(|g| g.fully_qualified_name == fqn)
        .collect();
    if named.is_empty() {
        return Err(if form.field_by_name(fqn).is_some() {
            FormEditError::NotAGroupingNode {
                name: fqn.to_owned(),
            }
        } else {
            FormEditError::FieldNotFound {
                name: fqn.to_owned(),
            }
        });
    }
    let named_ids: BTreeSet<ObjId> = named.iter().map(|g| g.id).collect();

    // THE SUBTREE IS SELECTED STRUCTURALLY, NOT BY NAME PREFIX.
    //
    // `descendants_of` is a **string prefix match** on `"{fqn}."`. A
    // `/T`-less descendant contributes no segment, so its FQN *equals* its
    // parent's and never starts with the prefix — the whole subtree is
    // invisible to a name-keyed search.
    //
    // The consequence was not a wrong count. `terminals` came back EMPTY,
    // so `field_ids` was empty, so the removal removed nothing — and the
    // verb returned `Ok`. An operator asked to delete a subtree, was told
    // it worked, and the document was unchanged. Measured on
    // `fixtures/synthetic/forms/group-delete-t-less-child.pdf`.
    //
    // Walking `/Kids` down from each named node answers the question the
    // name was standing in for, and answers it for the aliased case too.
    let subtree = field_subtree_ids(core, &named_ids);
    let terminals: Vec<crate::forms::Field> = form
        .fields
        .iter()
        .filter(|f| subtree.contains(&f.id))
        .cloned()
        .collect();

    // The grouping nodes this removal takes, BY ID: every named node, plus
    // every other node whose descendants all lie inside this subtree. A
    // node with a terminal elsewhere survives — that is the
    // `Personal.Name` case, and getting it wrong would take a field in a
    // branch nobody named.
    //
    // `form.groups` is already deepest-first, so this inherits that order
    // and the named nodes are appended last, keeping the whole list
    // deepest-first including its own roots.
    let mut nodes: Vec<String> = form
        .groups
        .iter()
        .filter(|g| !named_ids.contains(&g.id))
        .filter(|g| {
            let mut d = form.descendants_of(&g.fully_qualified_name).peekable();
            // A node with NO descendants is not swept up by this removal —
            // it is already childless, which means an earlier deletion
            // failed to prune it. Not this operation's to fix, and
            // claiming it would overstate what was removed.
            d.peek().is_some() && d.all(|t| terminals.iter().any(|already| already.id == t.id))
        })
        .map(|g| g.fully_qualified_name.clone())
        .collect();
    // One entry per NODE, not per NAME. An aliased name appears once per
    // object bearing it, so `nodes.len()` counts the same quantity the
    // cascade counts — which is the invariant the `debug_assert` states
    // and `form_group_deletion_shapes.rs` now asserts in release too.
    nodes.extend(named.iter().map(|g| g.fully_qualified_name.clone()));

    let widgets_removed = terminals.iter().map(|f| f.widgets.len()).sum();
    let preview = FieldGroupDeletion {
        // See the field's own doc comment: zero here is "not measured",
        // and the deletion overwrites it with the real count.
        action_targets_orphaned: 0,
        group_name: fqn.to_owned(),
        terminals: terminals
            .iter()
            .map(|f| f.fully_qualified_name.clone())
            .collect(),
        widgets_removed,
        nodes_removed: nodes.len(),
        nodes,
    };
    Ok((terminals, preview))
}

/// Refuse a deletion whose doomed objects include a page-tree node.
///
/// # Errors
///
/// [`FormEditError::FieldObjectIsInPageTree`] when any id in `ids` is a
/// page or a node above one; [`FormEditError::PageTree`] if the tree cannot
/// be walked, in which case there is nothing to protect.
pub fn refuse_in_page_tree(
    core: &SessionCore,
    name: &str,
    ids: &[ObjId],
) -> Result<(), FormEditError> {
    match core.first_in_page_tree(ids)? {
        Some(id) => Err(FormEditError::FieldObjectIsInPageTree {
            name: name.to_owned(),
            object: id.num,
        }),
        None => Ok(()),
    }
}
