//! Reordering a page's `/Annots` array (ISO 32000-1 §12.5.1, Table 30
//! `/Tabs`), with the `/TrapNet` `/AnnotStates` and `/GoToE` `/A` indices
//! that are positional in it.

use std::collections::{BTreeSet, HashMap, HashSet};

use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree::{self, PageSlot};
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::{SessionCore, encryption_forbids};

use super::{AnnotEditError, check_certification};
use crate::annot_change::{AnnotsReorder, PageTabs};

/// Workspace-internal body of `AnnotationsMut::reorder_annotations`.
///
/// # Errors
///
/// As that verb.
pub fn reorder_annotations<H: SessionHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    new_order: &[ObjId],
) -> Result<AnnotsReorder, AnnotEditError> {
    if encryption_forbids(&host.core().base, &[PermissionBit::Annotate]) {
        return Err(AnnotEditError::DocumentEncrypted);
    }
    check_certification(host.core())?;

    let slots = page_tree::page_slots(host.core())?;
    let page_id = slots
        .get(page_index)
        .map(|s| s.id)
        .ok_or(AnnotEditError::PageOutOfRange {
            index: page_index,
            count: slots.len(),
        })?;
    let Some(Object::Dict(page)) = host.core().value(page_id) else {
        return Err(AnnotEditError::NotADictionary {
            id: page_id,
            key: "Annots",
        });
    };
    let page = page.clone();
    let tabs = PageTabs::from_entry(page.get(b"Tabs"));

    // The array's current entries, and where they live.
    enum Holder {
        Missing,
        Inline,
        Indirect(ObjId),
    }
    let (entries, holder): (Vec<Object>, Holder) = match page.get(b"Annots") {
        None => (Vec::new(), Holder::Missing),
        Some(Object::Array(arr)) => (arr.clone(), Holder::Inline),
        Some(Object::Reference(array_id)) => match host.core().value(*array_id) {
            Some(Object::Array(arr)) => (arr.clone(), Holder::Indirect(*array_id)),
            // A dangling reference resolves to null (§7.3.10): no
            // annotations, not a malformed array.
            None | Some(Object::Null) => (Vec::new(), Holder::Missing),
            Some(_) => return Err(AnnotEditError::AnnotsNotAnArray { page: page_id }),
        },
        Some(_) => return Err(AnnotEditError::AnnotsNotAnArray { page: page_id }),
    };

    // ---- classify every entry: movable reference, pinned trap network,
    //      or pinned non-reference.
    let subtype_of = |s: &SessionCore, id: ObjId| -> Option<Vec<u8>> {
        s.value(id)
            .and_then(Object::as_dict)
            .and_then(|d| d.get(b"Subtype"))
            .and_then(Object::as_name)
            .map(|n| n.as_bytes().to_vec())
    };
    let mut movable: Vec<ObjId> = Vec::new();
    let mut seen: HashSet<ObjId> = HashSet::new();
    let mut trap_nets: Vec<(usize, ObjId)> = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        if let Some(id) = entry.as_reference() {
            if !seen.insert(id) {
                return Err(AnnotEditError::AnnotsDuplicateReference { page_index, id });
            }
            if subtype_of(host.core(), id).as_deref() == Some(b"TrapNet") {
                trap_nets.push((index, id));
            } else {
                movable.push(id);
            }
        }
    }

    // ---- the trap network may be listed LAST, and only last
    // (§12.5.6.21). Anywhere else is a request to print the trap network
    // under the page's other content, which the standard does not allow
    // and the operator did not mean.
    let mut order: Vec<ObjId> = new_order.to_vec();
    let trap_ids: HashSet<ObjId> = trap_nets.iter().map(|(_, id)| *id).collect();
    while let Some(last) = order.last().copied() {
        if trap_ids.contains(&last) {
            order.pop();
        } else {
            break;
        }
    }
    if let Some(id) = order.iter().copied().find(|id| trap_ids.contains(id)) {
        return Err(AnnotEditError::TrapNetMustStayLast { page_index, id });
    }

    // ---- validate: the order is a permutation of the movable entries
    let mut listed: HashSet<ObjId> = HashSet::new();
    let mut repeated: Vec<ObjId> = Vec::new();
    let mut unknown: Vec<ObjId> = Vec::new();
    for id in &order {
        if !listed.insert(*id) {
            if !repeated.contains(id) {
                repeated.push(*id);
            }
        } else if !seen.contains(id) {
            unknown.push(*id);
        }
    }
    let missing: Vec<ObjId> = movable
        .iter()
        .copied()
        .filter(|id| !listed.contains(id))
        .collect();
    if !missing.is_empty() || !unknown.is_empty() || !repeated.is_empty() {
        return Err(AnnotEditError::AnnotsNotAPermutation {
            page_index,
            expected: movable.len(),
            listed: new_order.len(),
            missing,
            unknown,
            repeated,
        });
    }

    // ---- lay the references into the movable slots, in the new order.
    // `from[p]` is the OLD index of the entry that now sits at `p` — the
    // permutation, kept so the two index-parallel structures below can
    // be moved by exactly the same map rather than a re-derivation.
    let old_index: HashMap<ObjId, usize> = entries
        .iter()
        .enumerate()
        .filter_map(|(i, e)| e.as_reference().map(|id| (id, i)))
        .collect();
    let mut next = order.iter().copied();
    let mut moved = 0usize;
    let mut non_widgets_moved = 0usize;
    let mut pinned = 0usize;
    let mut reordered: Vec<Object> = Vec::with_capacity(entries.len());
    let mut from: Vec<usize> = Vec::with_capacity(entries.len());
    for (index, entry) in entries.iter().enumerate() {
        match entry.as_reference() {
            Some(was) if !trap_ids.contains(&was) => {
                let Some(now) = next.next() else {
                    // Unreachable after validation (same count); kept as
                    // a guard rather than an unwrap so a future edit to
                    // the check above cannot turn this into a panic.
                    reordered.push(entry.clone());
                    from.push(index);
                    continue;
                };
                if now != was {
                    moved = moved.saturating_add(1);
                    if subtype_of(host.core(), now).as_deref() != Some(b"Widget") {
                        non_widgets_moved = non_widgets_moved.saturating_add(1);
                    }
                }
                reordered.push(Object::Reference(now));
                from.push(old_index.get(&now).copied().unwrap_or(index));
            }
            Some(_) => {
                // The trap network stays where it is.
                reordered.push(entry.clone());
                from.push(index);
            }
            None => {
                pinned = pinned.saturating_add(1);
                reordered.push(entry.clone());
                from.push(index);
            }
        }
    }
    let trap_net_pinned = !trap_nets.is_empty();

    let unmoved = |tabs: PageTabs, pinned: usize| AnnotsReorder {
        entries: entries.len(),
        moved: 0,
        non_widgets_moved: 0,
        pinned,
        tabs,
        array_copied: false,
        trap_net_pinned,
        annot_states_permuted: false,
        goto_e_targets_reindexed: 0,
    };
    if moved == 0 {
        return Ok(unmoved(tabs, pinned));
    }

    // ---- the write, in whichever object holds the array
    let mut array_copied = false;
    let mut objects: Vec<ObjectWrite> = match holder {
        // Unreachable with moved > 0 (no entries ⇒ nothing moved), but
        // the match must be total and "write nothing" is the honest arm.
        Holder::Missing => Vec::new(),
        Holder::Inline => {
            let mut updated = page.clone();
            updated.insert(Name::from(b"Annots"), Object::Array(reordered));
            vec![page_write(host.core(), page_id, updated)]
        }
        Holder::Indirect(array_id) => {
            if annots_array_is_shared(host.core(), array_id, &slots) {
                array_copied = true;
                let new_id = alloc_id(host.core_mut())?;
                let mut updated = page.clone();
                updated.insert(Name::from(b"Annots"), Object::Reference(new_id));
                vec![
                    ObjectWrite {
                        id: new_id,
                        before: None,
                        after: Some(Object::Array(reordered)),
                    },
                    page_write(host.core(), page_id, updated),
                ]
            } else {
                vec![ObjectWrite {
                    id: array_id,
                    before: host.core().state.get(&array_id).cloned(),
                    after: Some(Object::Array(reordered)),
                }]
            }
        }
    };
    if objects.is_empty() {
        return Ok(unmoved(tabs, pinned));
    }

    // ---- `/AnnotStates` follows the same permutation (Table 366/403).
    // The array describes every entry EXCEPT the trap network itself, in
    // `/Annots` order, so its index space is the array's with the
    // trap-network slot removed.
    let mut annot_states_permuted = false;
    if let Some(&(trap_index, trap_id)) = trap_nets.first()
        && let Some(Object::Dict(trap)) = host.core().value(trap_id)
        && let Some(states) = trap
            .get(b"AnnotStates")
            .map(|o| host.core().resolve(o))
            .and_then(Object::as_array)
            .map(<[Object]>::to_vec)
    {
        let expected = entries.len().saturating_sub(trap_nets.len());
        if states.len() != expected {
            return Err(AnnotEditError::AnnotStatesMismatch {
                page_index,
                expected,
                got: states.len(),
            });
        }
        // Map an `/Annots` index to its `/AnnotStates` index: identical
        // below the trap network's slot, one less above it.
        let state_index = |annots_index: usize| -> Option<usize> {
            if annots_index == trap_index {
                None
            } else if annots_index > trap_index {
                annots_index.checked_sub(1)
            } else {
                Some(annots_index)
            }
        };
        let mut permuted: Vec<Object> = Vec::with_capacity(states.len());
        for (new_index, &old) in from.iter().enumerate() {
            if state_index(new_index).is_none() {
                continue;
            }
            let value = state_index(old)
                .and_then(|i| states.get(i))
                .cloned()
                .unwrap_or(Object::Null);
            permuted.push(value);
        }
        let mut updated = trap.clone();
        updated.insert(Name::from(b"AnnotStates"), Object::Array(permuted));
        objects.push(ObjectWrite {
            id: trap_id,
            before: host.core().state.get(&trap_id).cloned(),
            after: Some(Object::Dict(updated)),
        });
        annot_states_permuted = true;
    }

    // ---- `/GoToE` target dictionaries indexing this page's `/Annots`
    // (Table 202/205): re-index every integer `/A` whose `/P` is this
    // page, wherever in the document the action lives.
    let new_index_of_old = inverse_permutation(&from);
    let goto_e_targets_reindexed = reindex_goto_e_targets(
        host.core(),
        page_id,
        page_index,
        &new_index_of_old,
        &mut objects,
    );
    let command = Command {
        kind: CommandKind::ReorderAnnotations { count: moved },
        objects,
        removals: Vec::new(),
        trailer: None,
    };
    apply::commit(host, command);

    Ok(AnnotsReorder {
        entries: entries.len(),
        moved,
        non_widgets_moved,
        pinned,
        tabs,
        array_copied,
        trap_net_pinned,
        annot_states_permuted,
        goto_e_targets_reindexed,
    })
}

/// Re-index every `/GoToE` target dictionary in the document whose `/A`
/// is an integer index into `page_id`'s `/Annots` (Table 202 / 2.0 Table
/// 205), after that array was permuted by `new_index_of_old`.
///
/// Appends one [`ObjectWrite`] per indirect object that carried at least
/// one such target, and returns how many targets were re-indexed.
///
/// # What is and is not a match
///
/// Only the **first** target dictionary of an action (the one reached
/// from the action's own `/T`) refers to pages of *this* document — a
/// nested `/T` describes the embedded file's pages, whose annotation
/// arrays this verb did not touch. `/P` is matched as either a
/// zero-based page index or a reference to the page object, both of
/// which Table 202 permits. A target whose `/A` is a text string names
/// the annotation by `/NM` and is permutation-immune, so it is left
/// alone.
///
/// # Why a whole-document sweep is acceptable here
///
/// `/GoToE` actions may sit on annotations, in `/AA` trees, on outline
/// items, on the catalog's `/OpenAction`, or inside an action's `/Next`
/// chain — there is no index to consult, so the honest answer is to look
/// everywhere, once, per reorder. Every indirect object is visited and
/// its direct sub-structure walked; an object that is not a dictionary
/// or array is skipped at the first test. A reorder is an operator
/// gesture, not a hot loop.
fn reindex_goto_e_targets(
    core: &SessionCore,
    page_id: ObjId,
    page_index: usize,
    new_index_of_old: &[usize],
    objects: &mut Vec<ObjectWrite>,
) -> usize {
    fn is_this_page(p: Option<&Object>, page_id: ObjId, page_index: usize) -> bool {
        match p {
            Some(Object::Integer(i)) => usize::try_from(*i).ok() == Some(page_index),
            Some(Object::Reference(r)) => *r == page_id,
            _ => false,
        }
    }
    /// Rewrite the first-level target of a `/GoToE` action dict in
    /// place; returns how many `/A` integers changed.
    fn fix_action(action: &mut Dict, page_id: ObjId, page_index: usize, map: &[usize]) -> usize {
        let Some(Object::Dict(target)) = action.get(b"T").cloned() else {
            return 0;
        };
        if !is_this_page(target.get(b"P"), page_id, page_index) {
            return 0;
        }
        let Some(Object::Integer(old)) = target.get(b"A") else {
            return 0;
        };
        let Some(new) = usize::try_from(*old).ok().and_then(|i| map.get(i)) else {
            return 0;
        };
        if usize::try_from(*old).ok() == Some(*new) {
            return 0;
        }
        let mut target = target;
        target.insert(
            Name::from(b"A"),
            Object::Integer(i64::try_from(*new).unwrap_or(i64::MAX)),
        );
        action.insert(Name::from(b"T"), Object::Dict(target));
        1
    }
    /// Walk a direct value, fixing every `/GoToE` action dict found.
    fn walk(
        value: &mut Object,
        page_id: ObjId,
        page_index: usize,
        map: &[usize],
        depth: u32,
    ) -> usize {
        if depth > 64 {
            return 0;
        }
        let mut fixed = 0usize;
        let next = depth.saturating_add(1);
        match value {
            Object::Dict(d) => {
                if d.get(b"S").and_then(Object::as_name).map(Name::as_bytes) == Some(b"GoToE") {
                    fixed = fixed.saturating_add(fix_action(d, page_id, page_index, map));
                }
                for (_, v) in d.0.iter_mut() {
                    fixed = fixed.saturating_add(walk(v, page_id, page_index, map, next));
                }
            }
            Object::Stream(s) => {
                for (_, v) in s.dict.0.iter_mut() {
                    fixed = fixed.saturating_add(walk(v, page_id, page_index, map, next));
                }
            }
            Object::Array(a) => {
                for v in a.iter_mut() {
                    fixed = fixed.saturating_add(walk(v, page_id, page_index, map, next));
                }
            }
            _ => {}
        }
        fixed
    }

    let mut ids: BTreeSet<ObjId> = core.base.objects().map(|o| o.id).collect();
    ids.extend(core.state.keys().copied());
    let mut total = 0usize;
    for id in ids {
        if core.deleted.contains(&id) {
            continue;
        }
        let Some(value) = core.value(id) else {
            continue;
        };
        if !matches!(
            value,
            Object::Dict(_) | Object::Array(_) | Object::Stream(_)
        ) {
            continue;
        }
        let mut updated = value.clone();
        let fixed = walk(&mut updated, page_id, page_index, new_index_of_old, 0);
        if fixed == 0 {
            continue;
        }
        total = total.saturating_add(fixed);
        // If this object is already being written by the reorder (the
        // page dictionary itself, say), fold the re-index into that
        // write rather than issuing a second one for the same id — two
        // writes to one object in one command do not compose.
        if let Some(existing) = objects.iter_mut().find(|w| w.id == id) {
            if let Some(after) = existing.after.as_mut() {
                walk(after, page_id, page_index, new_index_of_old, 0);
            }
        } else {
            objects.push(ObjectWrite {
                id,
                before: core.state.get(&id).cloned(),
                after: Some(updated),
            });
        }
    }
    total
}

/// Whether an indirect `/Annots` array is referenced by more than one
/// page — the copy-on-write trigger (X7). Short-circuits at the second
/// referrer.
pub fn annots_array_is_shared(core: &SessionCore, array_id: ObjId, slots: &[PageSlot]) -> bool {
    let mut count = 0usize;
    for slot in slots {
        if let Some(Object::Dict(d)) = core.value(slot.id)
            && matches!(d.get(b"Annots"), Some(Object::Reference(r)) if *r == array_id)
        {
            count = count.saturating_add(1);
            if count > 1 {
                return true;
            }
        }
    }
    false
}

/// An [`ObjectWrite`] replacing `page_id`'s dictionary with `updated`, with
/// the overlay's value as `before` so undo restores exactly what was there.
fn page_write(core: &SessionCore, page_id: ObjId, updated: Dict) -> ObjectWrite {
    ObjectWrite {
        id: page_id,
        before: core.state.get(&page_id).cloned(),
        after: Some(Object::Dict(updated)),
    }
}

/// `from[p]` is the old index of the entry now at `p`; the result maps each
/// old index to its new one.
fn inverse_permutation(from: &[usize]) -> Vec<usize> {
    let mut new_index_of_old: Vec<usize> = vec![0; from.len()];
    for (new_index, &old) in from.iter().enumerate() {
        if let Some(slot) = new_index_of_old.get_mut(old) {
            *slot = new_index;
        }
    }
    new_index_of_old
}

/// A fresh object id, or the refusal when object numbers are exhausted.
fn alloc_id(core: &mut SessionCore) -> Result<ObjId, AnnotEditError> {
    let number = core
        .alloc_number()
        .ok_or(AnnotEditError::ObjectNumbersExhausted)?;
    Ok(ObjId::new(number, 0))
}
