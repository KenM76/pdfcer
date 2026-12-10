//! Moving an outline item, with its subtree, to a new place in the outline.

use std::collections::BTreeMap;

use pdfcer_model::object::ObjId;
use pdfcer_session::apply::SessionHost;
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

use super::error::not_found;
use super::items::commit_writes;
use super::scratch::{Scratch, Slot};
use super::tree::{
    count_chain, dict_of, is_under_root, link, placed_item, visible_count, visible_delta,
};
use super::{OutlineEditError, check_editable};
use crate::outline::MAX_OUTLINE_DEPTH;
use crate::outline_change::{OutlineMove, OutlinePlacement};

/// Workspace-internal body of `OutlineItemsMut::move_outline_item`.
///
/// # Errors
///
/// As that verb.
pub fn move_outline_item<H: SessionHost + ?Sized>(
    host: &mut H,
    item_id: ObjId,
    to: OutlinePlacement,
) -> Result<OutlineMove, OutlineEditError> {
    let core = host.core();
    check_editable(core)?;
    let placed = placed_item(core, item_id, "Title")?;
    let old = Slot {
        parent: placed.parent,
        prev: link(&placed.dict, b"Prev"),
        next: link(&placed.dict, b"Next"),
    };
    let visible = visible_count(core, item_id);
    let unchanged = OutlineMove {
        moved: false,
        from_parent: old.parent,
        to_parent: old.parent,
        reparented: false,
        visible_items: visible,
    };
    // Before or after itself is where it already is. Asked before unlinking,
    // which leaves the item's own links stale.
    if let OutlinePlacement::Before { sibling } | OutlinePlacement::After { sibling } = to
        && sibling == item_id
    {
        return Ok(unchanged);
    }
    let new_parent = destination_parent(core, to, placed.root)?;
    refuse_own_subtree(core, item_id, new_parent)?;
    let reparented = new_parent != old.parent;

    let mut scratch = Scratch::new(core);
    scratch.unlink(old);
    let anchor = match to {
        OutlinePlacement::FirstChild { .. } => None,
        OutlinePlacement::LastChild { .. } => scratch.link(new_parent, b"Last"),
        OutlinePlacement::After { sibling } => Some(sibling),
        OutlinePlacement::Before { sibling } => scratch.link(sibling, b"Prev"),
    };
    if !reparented && anchor == old.prev {
        return Ok(unchanged);
    }
    let next = match anchor {
        Some(a) => scratch.link(a, b"Next"),
        None => scratch.link(new_parent, b"First"),
    };
    let slot = Slot {
        parent: new_parent,
        prev: anchor,
        next,
    };
    scratch.splice(item_id, slot);
    if reparented {
        for (id, delta) in count_deltas(core, placed.root, old.parent, new_parent, visible) {
            scratch.adjust_counts([id], delta);
        }
    }

    let objects = scratch.into_writes();
    if objects.is_empty() {
        return Ok(unchanged);
    }
    commit_writes(host, CommandKind::EditOutlineItem, objects);
    Ok(OutlineMove {
        moved: true,
        to_parent: new_parent,
        reparented,
        ..unchanged
    })
}

/// The parent `to` puts an item under, checked to be in this outline.
fn destination_parent(
    core: &SessionCore,
    to: OutlinePlacement,
    root: ObjId,
) -> Result<ObjId, OutlineEditError> {
    match to {
        OutlinePlacement::FirstChild { parent } | OutlinePlacement::LastChild { parent } => {
            let p = parent.unwrap_or(root);
            if dict_of(core, p).is_none() || (p != root && !is_under_root(core, p, root)) {
                return Err(not_found(p));
            }
            Ok(p)
        }
        OutlinePlacement::Before { sibling } | OutlinePlacement::After { sibling } => {
            if !is_under_root(core, sibling, root) {
                return Err(not_found(sibling));
            }
            dict_of(core, sibling)
                .and_then(|d| link(d, b"Parent"))
                .ok_or_else(|| not_found(sibling))
        }
    }
}

/// Refuse a destination under the item being moved: a `/Parent` cycle.
///
/// Walked upward from `target`, which is at most [`MAX_OUTLINE_DEPTH`] links
/// below the root, so the bound reaches every ancestor. A downward subtree
/// walk truncates at `MAX_OUTLINE_ITEMS` and could miss one.
fn refuse_own_subtree(
    core: &SessionCore,
    item: ObjId,
    target: ObjId,
) -> Result<(), OutlineEditError> {
    let mut cursor = Some(target);
    for _ in 0..=MAX_OUTLINE_DEPTH {
        let Some(id) = cursor else { break };
        if id == item {
            return Err(OutlineEditError::OutlineMoveIntoOwnSubtree { item, target });
        }
        cursor = dict_of(core, id)
            .and_then(|d| link(d, b"Parent"))
            .filter(|parent| *parent != id);
    }
    Ok(())
}

/// The net `/Count` change of every node above a re-parented item: a common
/// ancestor loses and regains the same number, and is then left alone.
fn count_deltas(
    core: &SessionCore,
    root: ObjId,
    from: ObjId,
    to: ObjId,
    visible: usize,
) -> BTreeMap<ObjId, i64> {
    let carried = visible_delta(visible);
    let mut deltas: BTreeMap<ObjId, i64> = BTreeMap::new();
    for (parent, delta) in [(from, carried.saturating_neg()), (to, carried)] {
        for id in count_chain(core, parent, root) {
            let net = deltas.entry(id).or_insert(0);
            *net = net.saturating_add(delta);
        }
    }
    deltas.retain(|_, delta| *delta != 0);
    deltas
}
