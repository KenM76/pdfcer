//! The pure reading half of an optimize clean-up: which links, bookmarks and
//! named destinations are broken or unreferenced, and the name-tree
//! rewrites that remove destinations. The session verbs stay in
//! `pdfcer-core`.

use std::collections::{HashMap, HashSet};

use crate::cleanup::{BrokenBookmark, BrokenLink, BrokenTarget};
use pdfcer_annot::outline::{Destination, DestinationReader, OutlineItem};
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, Object};

/// The catalog's `/Names /Dests` name tree root, if it is a dictionary.
pub fn dests_tree<G: ObjectGraph + ?Sized>(graph: &G) -> Option<&Dict> {
    graph
        .catalog_dict()?
        .get(b"Names")
        .map(|o| graph.resolve(o))
        .and_then(Object::as_dict)?
        .get(b"Dests")
        .map(|o| graph.resolve(o))
        .and_then(Object::as_dict)
}

/// `dict` without the keys in `gone`.
pub fn prune_dict(dict: &Dict, gone: &HashSet<&[u8]>) -> Dict {
    let mut out = Dict::new();
    for (k, v) in dict.iter() {
        if !gone.contains(k.as_bytes()) {
            out.insert(k.clone(), v.clone());
        }
    }
    out
}

/// One flat `/Names` leaf holding `entries` minus `gone`, sorted by key.
pub fn flat_leaf(entries: HashMap<Vec<u8>, Object>, gone: &HashSet<&[u8]>) -> Dict {
    let mut kept: Vec<(Vec<u8>, Object)> = entries
        .into_iter()
        .filter(|(k, _)| !gone.contains(k.as_slice()))
        .collect();
    kept.sort_by(|a, b| a.0.cmp(&b.0));
    let mut array = Vec::with_capacity(kept.len() * 2);
    for (k, v) in kept {
        array.push(Object::String(k));
        array.push(v);
    }
    let mut leaf = Dict::new();
    leaf.insert(Name::from(&b"Names"[..]), Object::Array(array));
    leaf
}

/// The bytes of a name or string, or `None` for any other object.
pub fn name_bytes(value: &Object) -> Option<Vec<u8>> {
    match value {
        Object::String(s) => Some(s.clone()),
        Object::Name(n) => Some(n.as_bytes().to_vec()),
        _ => None,
    }
}

/// Collect every name or string under a `/Dest` or `/D` key in `value`, and
/// note whether any dictionary carries `/JS` or is a JavaScript action.
pub fn scan_names(value: &Object, named: &mut HashSet<Vec<u8>>, javascript: &mut bool) {
    let mut stack = vec![value];
    while let Some(obj) = stack.pop() {
        let dict = match obj {
            Object::Array(items) => {
                stack.extend(items.iter());
                continue;
            }
            Object::Dict(d) => d,
            Object::Stream(s) => &s.dict,
            _ => continue,
        };
        for (k, v) in dict.iter() {
            match k.as_bytes() {
                b"Dest" | b"D" => {
                    if let Some(name) = name_bytes(v) {
                        named.insert(name);
                    }
                }
                b"JS" => *javascript = true,
                b"S" if v.as_name().is_some_and(|n| n.as_bytes() == b"JavaScript") => {
                    *javascript = true;
                }
                _ => {}
            }
            stack.push(v);
        }
    }
}

fn broken(dest: Option<&Destination>) -> Option<BrokenTarget> {
    match dest? {
        Destination::UnmappedPage { page: Some(id), .. } => Some(BrokenTarget::MissingPage(*id)),
        Destination::Named { name, .. } => Some(BrokenTarget::UndefinedName(name.clone())),
        _ => None,
    }
}

/// Every link annotation whose destination is missing or undefined.
pub fn broken_links<G: ObjectGraph + ?Sized>(
    graph: &G,
    reader: &DestinationReader,
) -> Vec<BrokenLink> {
    let Ok(slots) = pdfcer_model::page_tree::page_slots(graph) else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (page_index, slot) in slots.iter().enumerate() {
        let annots = graph
            .value(slot.id)
            .and_then(Object::as_dict)
            .and_then(|p| p.get(b"Annots"))
            .map(|o| graph.resolve(o))
            .and_then(Object::as_array);
        for id in annots
            .into_iter()
            .flatten()
            .filter_map(Object::as_reference)
        {
            let Some(dict) = graph.value(id).and_then(Object::as_dict) else {
                continue;
            };
            let is_link = dict
                .get(b"Subtype")
                .map(|o| graph.resolve(o))
                .and_then(Object::as_name)
                .is_some_and(|n| n.as_bytes() == b"Link");
            if is_link
                && seen.insert(id)
                && let Some(target) = broken(reader.destination(graph, dict).as_ref())
            {
                out.push(BrokenLink::new(page_index, id, target));
            }
        }
    }
    out
}

/// What happens to one outline item.
enum Verdict {
    /// Deleted with its subtree.
    Whole(BrokenBookmark),
    /// Kept; these items under it are deleted.
    Partial(Vec<BrokenBookmark>),
}

/// The outline items cleanup deletes, each with its subtree counted once.
pub fn broken_bookmarks(items: &[OutlineItem]) -> Vec<BrokenBookmark> {
    let mut out = Vec::new();
    for item in items {
        match verdict(item) {
            Verdict::Whole(b) => out.push(b),
            Verdict::Partial(v) => out.extend(v),
        }
    }
    out
}

/// An item is deleted when its own destination is broken, or it has none
/// and only groups children, and every child is deleted. Recursion is
/// bounded by [`pdfcer_annot::outline::MAX_OUTLINE_DEPTH`].
fn verdict(item: &OutlineItem) -> Verdict {
    let mut under = Vec::new();
    let mut descendants = 0;
    let mut all_whole = true;
    for child in &item.children {
        match verdict(child) {
            Verdict::Whole(b) => {
                descendants += b.descendants + 1;
                under.push(b);
            }
            Verdict::Partial(v) => {
                all_whole = false;
                under.extend(v);
            }
        }
    }
    let target = broken(item.destination.as_ref());
    let grouping = item.destination.is_none() && !item.children.is_empty();
    if all_whole && (target.is_some() || grouping) {
        Verdict::Whole(BrokenBookmark::new(
            item.id,
            item.title.clone(),
            target,
            descendants,
        ))
    } else {
        Verdict::Partial(under)
    }
}
