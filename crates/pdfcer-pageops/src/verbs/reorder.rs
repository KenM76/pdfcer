//! Reordering pages inside the existing page tree.

use std::collections::{BTreeMap, BTreeSet};

use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree::{self, PageSlot};
use pdfcer_pagemarks::page_labels;
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::Command;
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

use super::{PageEditError, check_certification, check_permission};
use crate::ReorderedPageLabels;

/// `PageOpsMut::reorder_pages_with_labels`.
pub fn reorder_pages_with_labels<H: SessionHost + ?Sized>(
    host: &mut H,
    new_order: &[usize],
    labels: ReorderedPageLabels,
) -> Result<usize, PageEditError> {
    let core = host.core();
    check_permission(core, PermissionBit::Assemble)?;
    check_certification(core)?;

    let slots = page_tree::page_slots(core)?;
    let count = slots.len();
    let distinct: BTreeSet<usize> = new_order.iter().copied().filter(|i| *i < count).collect();
    if new_order.len() != count || distinct.len() != count {
        return Err(PageEditError::NotAPermutation {
            expected: count,
            got: distinct.len(),
        });
    }
    if new_order.iter().copied().eq(0..count) {
        return Ok(0); // identity: nothing to record
    }

    let mut scratch: BTreeMap<ObjId, Object> = BTreeMap::new();
    let mut moved = 0usize;

    // Each leaf slot keeps its position in the tree; the page that occupies
    // it changes.
    for (position, source) in new_order.iter().copied().enumerate() {
        let (Some(target), Some(source)) = (slots.get(position), slots.get(source)) else {
            continue;
        };
        if target.id == source.id {
            continue;
        }
        moved += 1;
        put_in_slot(core, target, source.id, &mut scratch);
        reparent(core, source, target, &mut scratch);
    }
    if scratch.is_empty() {
        return Ok(0);
    }
    let ranges = match labels {
        ReorderedPageLabels::FollowPages => {
            super::labels::restage_labels(core, &mut scratch, |current| {
                page_labels::subset(current, count, new_order)
            })
        }
        ReorderedPageLabels::Positional => 0, // labels stay by position
    };
    let command = Command {
        kind: CommandKind::ReorderPages { count: moved },
        objects: core.object_writes(scratch),
        removals: Vec::new(),
        trailer: None,
    };
    apply::commit(host, command);
    Ok(ranges)
}

/// Name `page` in `slot`'s parent `/Kids`.
fn put_in_slot(
    core: &SessionCore,
    slot: &PageSlot,
    page: ObjId,
    scratch: &mut BTreeMap<ObjId, Object>,
) {
    let Some(parent_id) = slot.parent else {
        return;
    };
    let Some(mut parent) = core.staged_dict(parent_id, scratch) else {
        return;
    };
    let Some(mut kids) = parent
        .get(b"Kids")
        .map(|o| core.resolve(o))
        .and_then(Object::as_array)
        .map(<[Object]>::to_vec)
    else {
        return;
    };
    if let Some(entry) = kids.get_mut(slot.index_in_parent) {
        *entry = Object::Reference(page);
    }
    parent.insert(Name::from(b"Kids"), Object::Array(kids));
    scratch.insert(parent_id, Object::Dict(parent));
}

/// The moved page's own `/Parent`, and any attributes it is about to stop
/// inheriting. Nothing when it stays under the same node.
fn reparent(
    core: &SessionCore,
    source: &PageSlot,
    target: &PageSlot,
    scratch: &mut BTreeMap<ObjId, Object>,
) {
    if source.parent == target.parent {
        return;
    }
    let Some(page) = core.value(source.id).and_then(Object::as_dict) else {
        return;
    };
    let mut updated = page.clone();
    if let Some(new_parent) = target.parent {
        updated.insert(Name::from(b"Parent"), Object::Reference(new_parent));
    }
    for (key, replacement) in preserve_inherited(page, &source.inherited, &target.inherited) {
        updated.insert(Name::from(key), replacement);
    }
    scratch.insert(source.id, Object::Dict(updated));
}

/// The entries a page must gain to keep resolving the §7.7.3.4
/// inheritable attributes it had, now that it sits under `after` instead
/// of `before`.
///
/// ## The asymmetry that makes this more than a diff
///
/// Two directions, and only the first is obvious:
///
/// 1. **The old chain supplied a value and the new one does not (or
///    supplies a different one).** Write the old raw value onto the page.
///    Raw, not resolved — it is usually a single indirect reference, so
///    the shared resource dictionary stays shared.
/// 2. **The old chain supplied *nothing* and the new one supplies
///    something.** This is the case a naive implementation misses
///    entirely, because there is no old value to copy — and it is the one
///    that silently *changes* the page. A page that inherited no
///    `/Rotate` was displaying at 0°; moved under a node that says
///    `/Rotate 90`, it silently turns. The fix is to write §7.7.3.4's
///    **default** explicitly: `/Rotate 0`, and `/CropBox` = the
///    resolved `/MediaBox` (Table 30's documented default for it).
///
/// `Resources` and `MediaBox` have no "absent" default — §7.7.3.4 says a
/// value *"shall be supplied in an ancestor node"* — so direction 2
/// cannot arise for them in a conforming file, and in a malformed one
/// there is nothing to write that would not be invented. They are left
/// alone in that case, and the page keeps whatever the new chain gives
/// it, which is strictly better than a fabricated box.
///
/// An attribute the page already carries itself is never touched: its own
/// entry wins (§7.7.3.4) and restating it would modify an object pdfcer
/// was not asked to modify (§5).
pub fn preserve_inherited(
    page: &Dict,
    before: &page_tree::InheritedRaw,
    after: &page_tree::InheritedRaw,
) -> Vec<(&'static [u8], Object)> {
    let mut out: Vec<(&'static [u8], Object)> = Vec::new();
    let attributes: [(&'static [u8], &Option<Object>, &Option<Object>); 4] = [
        (b"Resources", &before.resources, &after.resources),
        (b"MediaBox", &before.media_box, &after.media_box),
        (b"CropBox", &before.crop_box, &after.crop_box),
        (b"Rotate", &before.rotate, &after.rotate),
    ];
    for (key, old, new) in attributes {
        // `contains_key` collapses a null-valued entry to absent
        // (§7.3.7), which is the right test: `/Rotate null` inherits.
        if page.contains_key(key) || old == new {
            continue;
        }
        match old {
            // Direction 1.
            Some(value) => out.push((key, value.clone())),
            // Direction 2 — write the spec default, where there is one.
            None => match key {
                b"Rotate" => out.push((key, Object::Integer(0))),
                b"CropBox" => {
                    if let Some(media) = before.media_box.clone() {
                        out.push((key, media));
                    }
                }
                _ => {}
            },
        }
    }
    out
}
