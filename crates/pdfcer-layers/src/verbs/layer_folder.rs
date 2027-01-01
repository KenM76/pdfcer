//! The layer-panel arrangement verbs: add, rename and delete a folder, move an
//! entry (ISO 32000-1 §8.11.4.3, `/D /Order`).

use std::collections::{BTreeMap, BTreeSet, HashSet};

use pdfcer_fonts::textstring::encode_text_string;
use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_session::apply::SessionHost;
use pdfcer_session::kind::CommandKind;
use pdfcer_session::pending::PendingGraph;
use pdfcer_session::session::SessionCore;

use super::layer_order::{
    RawOrder, drop_empty_groupings, layer_node, order_children_mut, order_extent,
    order_insert_point, order_node, prune_empty_order, strip_order,
};
use super::layer_props::{commit_staged, layer_guard, root_catalog};
use super::layer_writable::{CatalogWrites, D_ORDER, check_catalog, dict_slot};
use super::{LayerEditError, check_encryption};
use crate::layer_edit::LayerOrderOutcome;
use crate::layers::{LayerScan, MAX_ORDER_NODES, OrderNode, read_layers_with};

type Staged = BTreeMap<ObjId, Object>;
type Position = (Vec<usize>, usize, bool);

fn moved_while_read() -> LayerEditError {
    LayerEditError::LayerOrderNotEditable {
        reason: "its entries moved while it was read",
    }
}

fn path_not_found(path: &[usize]) -> LayerEditError {
    LayerEditError::LayerOrderPathNotFound {
        path: path.to_vec(),
    }
}

/// The catalog id and the loaded `/D /Order` root, after the guards.
fn load_order(core: &SessionCore) -> Result<(ObjId, RawOrder), LayerEditError> {
    layer_guard(core)?;
    let catalog_id = root_catalog(core)?;
    let writes = CatalogWrites {
        d: &[D_ORDER],
        ..CatalogWrites::default()
    };
    let ocp = check_catalog(core, catalog_id, writes)?.ok_or(LayerEditError::NotADictionary {
        id: catalog_id,
        key: "OCProperties",
    })?;
    let order =
        dict_slot(core, ocp.get(b"D"), "/OCProperties /D")?.and_then(|d| d.get(b"Order").cloned());
    let root = match order {
        None => RawOrder::Array {
            id: None,
            items: Vec::new(),
        },
        Some(o) => {
            let mut budget = MAX_ORDER_NODES;
            let raw = RawOrder::load(core, &o, 0, &mut BTreeSet::new(), &mut budget)
                .map_err(|reason| LayerEditError::LayerOrderNotEditable { reason })?;
            if !matches!(raw, RawOrder::Array { .. }) {
                return Err(LayerEditError::LayerOrderNotEditable {
                    reason: "/Order is not an array",
                });
            }
            raw
        }
    };
    Ok((catalog_id, root))
}

/// The layer-panel tree as it would read with `staged` applied.
fn pending_order(core: &SessionCore, staged: &Staged) -> Vec<OrderNode> {
    let removed = HashSet::new();
    let pending = PendingGraph {
        core,
        scratch: staged,
        removed: &removed,
    };
    read_layers_with(&pending, LayerScan::CatalogOnly).order
}

/// The folder at `at`, refusing a missing path or an entry that is a layer.
fn order_label_node<'a>(
    tree: &'a [OrderNode],
    at: &[usize],
) -> Result<&'a OrderNode, LayerEditError> {
    let node = order_node(tree, at).ok_or_else(|| path_not_found(at))?;
    if node.label.is_none() {
        return Err(LayerEditError::NotALayerFolder { path: at.to_vec() });
    }
    Ok(node)
}

/// Splice `seq` into `root` at `(container, at, wrap)`; whether a folder now
/// directly follows a layer (ambiguity DA-A3).
fn place_order(
    core: &SessionCore,
    root: &mut RawOrder,
    (container, at, wrap): Position,
    seq: Vec<RawOrder>,
) -> Result<bool, LayerEditError> {
    let seq = if wrap {
        vec![RawOrder::Array {
            id: None,
            items: seq,
        }]
    } else {
        seq
    };
    let folder_first = seq.first().is_some_and(RawOrder::is_folder);
    let items = root
        .items_at_mut(&container)
        .filter(|items| at <= items.len())
        .ok_or_else(moved_while_read)?;
    let follows = folder_first
        && at
            .checked_sub(1)
            .and_then(|i| items.get(i))
            .is_some_and(|prev| match prev {
                RawOrder::Item(Object::Reference(r)) => {
                    matches!(core.value(*r), Some(Object::Dict(_) | Object::Stream(_)))
                }
                _ => false,
            });
    items.splice(at..at, seq);
    Ok(follows)
}

/// Stage `root` as the default configuration's `/Order`.
fn stage_order(core: &SessionCore, catalog_id: ObjId, root: &RawOrder, staged: &mut Staged) {
    let load = |id: ObjId| core.value(id).cloned();
    let mut catalog = Object::Reference(catalog_id);
    layer_node(&load, staged, &mut catalog, |staged, c| {
        let Object::Dict(c) = c else { return };
        let Some(mut ocp) = c.get(b"OCProperties").cloned() else {
            return;
        };
        layer_node(&load, staged, &mut ocp, |staged, o| {
            let Object::Dict(o) = o else { return };
            let mut d = o.get(b"D").cloned().unwrap_or(Object::Dict(Dict::new()));
            layer_node(&load, staged, &mut d, |staged, d| {
                if !matches!(d, Object::Dict(_)) {
                    *d = Object::Dict(Dict::new());
                }
                let Object::Dict(d) = d else { return };
                let order = root.store(staged);
                d.insert(Name::from(b"Order"), order);
            });
            o.insert(Name::from(b"D"), d);
        });
        c.insert(Name::from(b"OCProperties"), ocp);
    });
}

/// Stage `root`, verify the panel reads back as `expected`, and commit.
fn commit_order<H: SessionHost + ?Sized>(
    host: &mut H,
    catalog_id: ObjId,
    root: &RawOrder,
    mut staged: Staged,
    expected: &[OrderNode],
) -> Result<bool, LayerEditError> {
    stage_order(host.core(), catalog_id, root, &mut staged);
    if strip_order(&pending_order(host.core(), &staged)) != expected {
        return Err(LayerEditError::LayerOrderInexpressible);
    }
    Ok(commit_staged(host, CommandKind::EditLayerOrder, staged))
}

fn outcome(changed: bool, path: Vec<usize>, follows_layer: bool) -> LayerOrderOutcome {
    LayerOrderOutcome {
        changed,
        path,
        follows_layer,
    }
}

/// Body of `LayersMut::add_layer_folder`.
///
/// # Errors
///
/// As that verb.
pub fn add_layer_folder<H: SessionHost + ?Sized>(
    host: &mut H,
    parent: &[usize],
    index: usize,
    label: &str,
) -> Result<LayerOrderOutcome, LayerEditError> {
    check_encryption(host.core(), PermissionBit::ModifyContents)?;
    if label.is_empty() {
        return Err(LayerEditError::EmptyLayerName);
    }
    let core = host.core();
    let (catalog_id, mut root) = load_order(core)?;
    let tree = pending_order(core, &BTreeMap::new());
    let point =
        order_insert_point(&tree, &root, parent, index).ok_or_else(|| path_not_found(parent))?;
    let mut expected = strip_order(&tree);
    order_children_mut(&mut expected, parent)
        .filter(|k| index <= k.len())
        .ok_or_else(|| path_not_found(parent))?
        .insert(
            index,
            OrderNode::from_parts(Some(label.to_owned()), None, Vec::new()),
        );
    let folder = RawOrder::Array {
        id: None,
        items: vec![RawOrder::Item(Object::String(encode_text_string(label)))],
    };
    let follows_layer = place_order(core, &mut root, point, vec![folder])?;
    let changed = commit_order(host, catalog_id, &root, BTreeMap::new(), &expected)?;
    let mut path = parent.to_vec();
    path.push(index);
    Ok(outcome(changed, path, follows_layer))
}

/// Body of `LayersMut::rename_layer_folder`.
///
/// # Errors
///
/// As that verb.
pub fn rename_layer_folder<H: SessionHost + ?Sized>(
    host: &mut H,
    at: &[usize],
    label: &str,
) -> Result<LayerOrderOutcome, LayerEditError> {
    check_encryption(host.core(), PermissionBit::ModifyContents)?;
    if label.is_empty() {
        return Err(LayerEditError::EmptyLayerName);
    }
    let core = host.core();
    let (catalog_id, mut root) = load_order(core)?;
    let tree = pending_order(core, &BTreeMap::new());
    let node = order_label_node(&tree, at)?;
    let (&last, container) = node
        .position()
        .split_last()
        .ok_or_else(|| path_not_found(at))?;
    let text = RawOrder::Item(Object::String(encode_text_string(label)));
    let slot = root
        .items_at_mut(container)
        .and_then(|items| items.get_mut(last))
        .ok_or_else(moved_while_read)?;
    match slot {
        RawOrder::Array { items, .. } => match items.first_mut() {
            Some(first) => *first = text,
            None => items.push(text),
        },
        RawOrder::Item(_) => *slot = text,
    }
    let mut expected = strip_order(&tree);
    if let Some((&i, parent)) = at.split_last()
        && let Some(n) = order_children_mut(&mut expected, parent).and_then(|k| k.get_mut(i))
    {
        n.label = Some(label.to_owned());
    }
    let changed = commit_order(host, catalog_id, &root, BTreeMap::new(), &expected)?;
    Ok(outcome(changed, at.to_vec(), false))
}

/// Body of `LayersMut::delete_layer_folder`.
///
/// # Errors
///
/// As that verb.
pub fn delete_layer_folder<H: SessionHost + ?Sized>(
    host: &mut H,
    at: &[usize],
) -> Result<LayerOrderOutcome, LayerEditError> {
    check_encryption(host.core(), PermissionBit::ModifyContents)?;
    let core = host.core();
    let (catalog_id, mut root) = load_order(core)?;
    let tree = pending_order(core, &BTreeMap::new());
    let node = order_label_node(&tree, at)?;
    let (container, start, end) = order_extent(node).ok_or_else(moved_while_read)?;
    let drained: Vec<RawOrder> = root
        .items_at_mut(&container)
        .filter(|items| end < items.len())
        .ok_or_else(moved_while_read)?
        .drain(start..=end)
        .collect();
    let mut lifted = Vec::new();
    for (k, item) in drained.into_iter().enumerate() {
        match item {
            RawOrder::Array { items, .. } if k == 0 => lifted.extend(items.into_iter().skip(1)),
            RawOrder::Array { items, .. } => lifted.extend(items),
            RawOrder::Item(_) if k == 0 => {}
            other => lifted.push(other),
        }
    }
    let follows_layer = place_order(core, &mut root, (container.clone(), start, false), lifted)?;
    prune_empty_order(&mut root, &container);

    let mut expected = strip_order(&tree);
    if let Some((&i, parent)) = at.split_last()
        && let Some(kids) = order_children_mut(&mut expected, parent)
        && i < kids.len()
    {
        let removed = kids.remove(i);
        kids.splice(i..i, removed.children);
        drop_empty_groupings(&mut expected, parent);
    }
    let changed = commit_order(host, catalog_id, &root, BTreeMap::new(), &expected)?;
    Ok(outcome(changed, at.to_vec(), follows_layer))
}

/// Body of `LayersMut::move_layer_node`.
///
/// # Errors
///
/// As that verb.
pub fn move_layer_node<H: SessionHost + ?Sized>(
    host: &mut H,
    from: &[usize],
    parent: &[usize],
    index: usize,
) -> Result<LayerOrderOutcome, LayerEditError> {
    check_encryption(host.core(), PermissionBit::ModifyContents)?;
    let Some((&last, from_parent)) = from.split_last() else {
        return Err(path_not_found(from));
    };
    let core = host.core();
    let (catalog_id, mut root) = load_order(core)?;
    let tree = pending_order(core, &BTreeMap::new());
    let node = order_node(&tree, from).ok_or_else(|| path_not_found(from))?;
    let (container, start, end) = order_extent(node).ok_or_else(|| path_not_found(from))?;
    let seq: Vec<RawOrder> = root
        .items_at_mut(&container)
        .filter(|items| end < items.len())
        .ok_or_else(moved_while_read)?
        .drain(start..=end)
        .collect();
    prune_empty_order(&mut root, &container);

    let mut expected = strip_order(&tree);
    let moved = order_children_mut(&mut expected, from_parent)
        .filter(|k| last < k.len())
        .ok_or_else(|| path_not_found(from))?
        .remove(last);
    drop_empty_groupings(&mut expected, from_parent);
    let mut staged = Staged::new();
    stage_order(core, catalog_id, &root, &mut staged);
    let mid = pending_order(core, &staged);
    if strip_order(&mid) != expected {
        return Err(LayerEditError::LayerOrderInexpressible);
    }
    let point =
        order_insert_point(&mid, &root, parent, index).ok_or_else(|| path_not_found(parent))?;
    order_children_mut(&mut expected, parent)
        .filter(|k| index <= k.len())
        .ok_or_else(|| path_not_found(parent))?
        .insert(index, moved);
    let follows_layer = place_order(core, &mut root, point, seq)?;
    let changed = commit_order(host, catalog_id, &root, staged, &expected)?;
    let mut path = parent.to_vec();
    path.push(index);
    Ok(outcome(changed, path, follows_layer))
}
