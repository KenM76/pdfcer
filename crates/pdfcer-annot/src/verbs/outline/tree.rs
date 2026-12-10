//! Reading the outline's link structure (ISO 32000-1 §12.3.3): its root, a
//! subtree's ids, and the `/Count` chain above an item.
//!
//! Every walk is bounded, because a damaged or hostile file's links can form
//! a cycle (`ARCHITECTURE.md` §10).

use std::collections::{BTreeMap, HashSet};

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_session::session::SessionCore;

use super::OutlineEditError;
use super::error::{not_a_dictionary, not_found};
use crate::outline::{MAX_OUTLINE_DEPTH, MAX_OUTLINE_ITEMS};
use crate::verbs::AnnotEditError;

/// The object `dict`'s `key` refers to.
pub(super) fn link(dict: &Dict, key: &[u8]) -> Option<ObjId> {
    dict.get(key).and_then(Object::as_reference)
}

/// `id`'s dictionary, when it is a dictionary proper.
pub(super) fn dict_of(core: &SessionCore, id: ObjId) -> Option<&Dict> {
    match core.value(id) {
        Some(Object::Dict(d)) => Some(d),
        _ => None,
    }
}

/// The document's outline root. A catalog without `/Outlines`, or with one
/// that is not a dictionary, has none: the caller's next move is to create
/// one, which is better than refusing over a damaged `/Outlines`.
pub(super) fn outline_root(core: &SessionCore) -> Option<(ObjId, Dict)> {
    let id = link(dict_of(core, core.catalog_id()?)?, b"Outlines")?;
    Some((id, dict_of(core, id)?.clone()))
}

/// The document's outline root, or a new empty one with the catalog that
/// points at it. Nothing is staged; the caller writes both.
pub(super) struct Root {
    pub id: ObjId,
    pub dict: Dict,
    pub new_catalog: Option<(ObjId, Dict)>,
}

/// [`outline_root`], or a new one; the catalog is read through `scratch`.
pub(super) fn root_or_new(
    core: &mut SessionCore,
    scratch: &BTreeMap<ObjId, Object>,
) -> Result<Root, OutlineEditError> {
    let catalog_id = core
        .catalog_id()
        .ok_or_else(|| not_a_dictionary(ObjId::new(0, 0), "Root"))?;
    if let Some((id, dict)) = outline_root(core) {
        return Ok(Root {
            id,
            dict,
            new_catalog: None,
        });
    }
    let mut catalog = core
        .staged_dict(catalog_id, scratch)
        .ok_or_else(|| not_a_dictionary(catalog_id, "Root"))?;
    let id = alloc(core)?;
    catalog.insert(Name::from(b"Outlines"), Object::Reference(id));
    let mut dict = Dict::new();
    dict.insert(Name::from(b"Type"), Object::Name(Name::from(b"Outlines")));
    Ok(Root {
        id,
        dict,
        new_catalog: Some((catalog_id, catalog)),
    })
}

/// A fresh object id.
pub(super) fn alloc(core: &mut SessionCore) -> Result<ObjId, OutlineEditError> {
    let num = core
        .alloc_number()
        .ok_or(AnnotEditError::ObjectNumbersExhausted)?;
    Ok(ObjId::new(num, 0))
}

/// Whether `candidate` is an outline item: whether its `/Parent` chain
/// reaches `root_id` within [`MAX_OUTLINE_DEPTH`] links.
///
/// Reachability, not a key check: items carry no `/Type`, and a page has
/// `/Parent` too, so a check on keys would splice a bookmark into the page
/// tree.
pub(super) fn is_under_root(core: &SessionCore, candidate: ObjId, root_id: ObjId) -> bool {
    let mut cursor = candidate;
    for _ in 0..MAX_OUTLINE_DEPTH {
        match dict_of(core, cursor).and_then(|d| link(d, b"Parent")) {
            Some(parent) if parent == root_id => return true,
            Some(parent) if parent != cursor => cursor = parent,
            _ => return false,
        }
    }
    false
}

/// An existing item, checked to be in this document's outline.
pub(super) struct Placed {
    pub root: ObjId,
    pub parent: ObjId,
    pub dict: Dict,
}

/// Look `item_id` up; `key` names what the verb reads, for the refusal.
pub(super) fn placed_item(
    core: &SessionCore,
    item_id: ObjId,
    key: &'static str,
) -> Result<Placed, OutlineEditError> {
    let (root, _) = outline_root(core).ok_or_else(|| not_found(item_id))?;
    let dict = dict_of(core, item_id).ok_or_else(|| not_a_dictionary(item_id, key))?;
    let parent =
        link(dict, b"Parent").ok_or(OutlineEditError::OutlineRootIsNotAnItem { id: item_id })?;
    if !is_under_root(core, item_id, root) {
        return Err(not_found(item_id));
    }
    Ok(Placed {
        root,
        parent,
        dict: dict.clone(),
    })
}

/// Every object id in the subtree rooted at `item_id`, including it.
pub(super) fn subtree(core: &SessionCore, item_id: ObjId) -> Vec<ObjId> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut stack = vec![(item_id, 0usize)];
    for _ in 0..MAX_OUTLINE_ITEMS {
        let Some((id, depth)) = stack.pop() else {
            break;
        };
        if depth > MAX_OUTLINE_DEPTH {
            break;
        }
        if !seen.insert(id) {
            continue;
        }
        out.push(id);
        let mut child = dict_of(core, id).and_then(|d| link(d, b"First"));
        for _ in 0..MAX_OUTLINE_ITEMS {
            let Some(c) = child else { break };
            stack.push((c, depth.saturating_add(1)));
            child = dict_of(core, c).and_then(|d| link(d, b"Next"));
        }
    }
    out
}

/// How many items the subtree at `item_id` contributes to an ancestor's
/// `/Count`: the item plus its **visible** descendants. A closed item
/// contributes exactly 1.
pub(super) fn visible_count(core: &SessionCore, item_id: ObjId) -> usize {
    let Some(d) = dict_of(core, item_id) else {
        return 0;
    };
    match d.get(b"Count") {
        Some(Object::Integer(n)) if *n > 0 => usize::try_from(*n).unwrap_or(0).saturating_add(1),
        _ => 1,
    }
}

/// [`visible_count`] as a `/Count` delta.
pub(super) fn visible_delta(visible: usize) -> i64 {
    i64::try_from(visible).unwrap_or(i64::MAX)
}

/// The nodes whose `/Count` a change under `parent_id` must adjust: the
/// parent, then every ancestor up to the root or the **first closed one**.
///
/// A closed node's own magnitude changes, but it contributes exactly 1 to
/// its parent whatever its size (§12.3.3 Table 153), so nothing above it
/// changes, and rewriting it would break minimal-diff.
pub(super) fn count_chain(core: &SessionCore, parent_id: ObjId, root_id: ObjId) -> Vec<ObjId> {
    let mut out = Vec::new();
    let mut cursor = Some(parent_id);
    for _ in 0..=MAX_OUTLINE_DEPTH {
        let Some(id) = cursor else { break };
        if out.contains(&id) {
            break;
        }
        out.push(id);
        if id == root_id {
            break;
        }
        let Some(d) = dict_of(core, id) else { break };
        // The sign is the open/closed state; absent reads as open, because a
        // leaf about to gain its first child is not a collapsed subtree.
        if matches!(d.get(b"Count"), Some(Object::Integer(n)) if *n < 0) {
            break;
        }
        cursor = link(d, b"Parent");
    }
    out
}

/// Adjust a node's `/Count` by `delta` visible items.
///
/// On an item (§12.3.3 Table 153) the sign is the open/closed state and the
/// magnitude counts visible descendants, so `delta` applies to the magnitude
/// and the sign is kept. A root's `/Count` (Table 152) is a different
/// quantity the same arithmetic serves: absent or positive adds, and a
/// malformed negative root keeps its sign, since pdfcer did not author it. A
/// magnitude of zero drops the key: Table 153 ties it to having descendants.
pub(super) fn adjust_count(d: &mut Dict, delta: i64) {
    let current = match d.get(b"Count") {
        Some(Object::Integer(n)) => *n,
        _ => 0,
    };
    let magnitude = current.saturating_abs().saturating_add(delta).max(0);
    if magnitude == 0 {
        d.remove(b"Count");
        return;
    }
    let signed = if current >= 0 {
        magnitude
    } else {
        magnitude.saturating_neg()
    };
    d.insert(Name::from(b"Count"), Object::Integer(signed));
}
