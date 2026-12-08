//! Flattening a §7.9.6 name tree (ISO 32000-2) into a key -> value map,
//! bounded by depth, a node budget and a visited set.

use std::collections::{HashMap, HashSet};

use crate::graph::ObjectGraph;
use crate::limits::{MAX_NAME_TREE_DEPTH, MAX_NAME_TREE_NODES};
use crate::object::{Dict, ObjId, Object};

/// Every entry of the §7.9.6 name tree rooted at `root`, and whether the walk
/// finished: `false` when a depth or node guard cut it short. `names_ok`
/// also accepts name keys, which §7.9.6 forbids but malformed files use.
pub fn collect_name_tree<G: ObjectGraph + ?Sized>(
    graph: &G,
    root: &Dict,
    names_ok: bool,
) -> (HashMap<Vec<u8>, Object>, bool) {
    let mut budget = MAX_NAME_TREE_NODES;
    let mut out = HashMap::new();
    let complete = flatten_name_tree(
        graph,
        root,
        0,
        &mut budget,
        &mut HashSet::new(),
        &mut out,
        names_ok,
    );
    (out, complete)
}

/// Flatten a §7.9.6 name tree into `out`; `false` when a depth or node
/// guard cut the walk short.
///
/// The `/Names` array alternates key, value, key, value — *"shall be an
/// array of the form `[key₁ value₁ key₂ value₂ … keyₙ valueₙ]`"* — and
/// `/Kids` holds intermediate nodes. Both may appear at a leaf/root in
/// malformed files, so both are read wherever present rather than
/// dispatched on.
fn flatten_name_tree<G: ObjectGraph + ?Sized>(
    graph: &G,
    node: &Dict,
    depth: usize,
    budget: &mut usize,
    visited: &mut HashSet<ObjId>,
    out: &mut HashMap<Vec<u8>, Object>,
    names_ok: bool,
) -> bool {
    if depth > MAX_NAME_TREE_DEPTH || *budget == 0 {
        return false;
    }
    *budget -= 1;
    let mut complete = true;

    if let Some(pairs) = node
        .get(b"Names")
        .map(|o| graph.resolve(o))
        .and_then(Object::as_array)
    {
        for pair in pairs.as_chunks::<2>().0 {
            let (Some(key), Some(value)) = (pair.first(), pair.get(1)) else {
                continue;
            };
            // §7.9.6: keys "shall be strings". A file using names is
            // malformed but readable, and both are accepted here for the
            // same reason `resolve_destination` accepts both.
            let key_bytes = match graph.resolve(key) {
                Object::String(bytes) => bytes.clone(),
                Object::Name(name) if names_ok => name.as_bytes().to_vec(),
                _ => continue,
            };
            out.insert(key_bytes, value.clone());
        }
    }

    if let Some(kids) = node
        .get(b"Kids")
        .map(|o| graph.resolve(o))
        .and_then(Object::as_array)
    {
        for kid in kids {
            // Cycle guard: a `/Kids` array pointing back at an ancestor
            // is trivial to author and would otherwise recurse until the
            // depth guard fires on every branch — quadratic, not just
            // bounded.
            if let Some(id) = kid.as_reference()
                && !visited.insert(id)
            {
                continue;
            }
            if let Some(dict) = graph.resolve(kid).as_dict() {
                complete &=
                    flatten_name_tree(graph, dict, depth + 1, budget, visited, out, names_ok);
            }
        }
    }
    complete
}

/// Every entry of the §7.9.6 name tree rooted at `root`, or `None` when a
/// depth or node guard stopped the walk, so the map may be missing entries.
/// A `/Kids` cycle does not make it incomplete: it revisits nothing new.
pub fn name_tree_entries<G: ObjectGraph + ?Sized>(
    graph: &G,
    root: &Dict,
) -> Option<HashMap<Vec<u8>, Object>> {
    let mut budget = MAX_NAME_TREE_NODES;
    let mut out = HashMap::new();
    flatten_name_tree(
        graph,
        root,
        0,
        &mut budget,
        &mut HashSet::new(),
        &mut out,
        true,
    )
    .then_some(out)
}

/// [`name_tree_entries`] keeping only the string keys §7.9.6 requires: a
/// name key is skipped rather than read as the string it spells.
pub fn name_tree_string_entries<G: ObjectGraph + ?Sized>(
    graph: &G,
    root: &Dict,
) -> Option<HashMap<Vec<u8>, Object>> {
    let mut budget = MAX_NAME_TREE_NODES;
    let mut out = HashMap::new();
    flatten_name_tree(
        graph,
        root,
        0,
        &mut budget,
        &mut HashSet::new(),
        &mut out,
        false,
    )
    .then_some(out)
}
