//! The session-free half of the bookmark and named-destination carry an
//! in-session insert performs (ISO 32000-1 §12.3.3, §12.3.2.3): reading the
//! source outline, pruning it to the inserted pages, building the heading
//! dictionary and re-keying links on the new pages.
//!
//! Workspace-internal: `pdfcer_core::edit` supplies the object-number
//! allocation and the value import, which need the session.

use std::collections::{BTreeMap, HashSet};

use crate::assemble::DocumentView;
use crate::references::{DestinationResolver, MAX_OUTLINE_ITEMS};
use pdfcer_fonts::textstring::encode_text_string;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};

/// Deepest source outline level read (`ARCHITECTURE.md` §10).
const MAX_DEPTH: usize = 32;

/// One source bookmark: its title, style, the destination value it used and
/// the source page that resolves to.
pub struct Entry {
    /// The source `/Title`, verbatim.
    pub title: Object,
    /// The source's `/C` and `/F`.
    pub style: Vec<(Name, Object)>,
    /// The destination value (`/Dest`, or a `/GoTo` action's `/D`).
    pub dest: Option<Object>,
    /// The source page the destination resolves to.
    pub page: Option<ObjId>,
    /// Nested bookmarks.
    pub children: Vec<Entry>,
}

/// The source pages that were inserted, the final key of every carried named
/// destination, and the source's destination resolver.
pub struct SourceDests<'a, 'b> {
    /// Source pages that were copied.
    pub inserted: HashSet<ObjId>,
    /// Source destination key to the key it carries under.
    pub keys: BTreeMap<Vec<u8>, Vec<u8>>,
    /// The source's named-destination resolver.
    pub resolver: DestinationResolver,
    /// The source document.
    pub source: &'a DocumentView<'b>,
}

/// `/First`, `/Last` and a closed `/Count` (§12.3.3, Table 153) for `kids`.
pub fn link_children(d: &mut Dict, kids: &[ObjId]) {
    if let (Some(first), Some(last)) = (kids.first(), kids.last()) {
        d.insert(Name::from(b"First"), Object::Reference(*first));
        d.insert(Name::from(b"Last"), Object::Reference(*last));
        d.insert(
            Name::from(b"Count"),
            Object::Integer(-i64::try_from(kids.len()).unwrap_or(i64::MAX)),
        );
    }
}

/// Write the `UnderParent` heading as object `id` into `scratch`: `title`,
/// aimed at `first_page` with `/Fit`, closed over `kids`, which are
/// re-parented to it.
pub fn write_heading(
    id: ObjId,
    title: &str,
    first_page: ObjId,
    kids: &[ObjId],
    scratch: &mut BTreeMap<ObjId, Object>,
) {
    let mut d = Dict::new();
    d.insert(
        Name::from(b"Title"),
        Object::String(encode_text_string(title)),
    );
    d.insert(
        Name::from(b"Dest"),
        Object::Array(vec![
            Object::Reference(first_page),
            Object::Name(Name::from(b"Fit")),
        ]),
    );
    link_children(&mut d, kids);
    for kid in kids {
        if let Some(Object::Dict(k)) = scratch.get_mut(kid) {
            k.insert(Name::from(b"Parent"), Object::Reference(id));
        }
    }
    scratch.insert(id, Object::Dict(d));
}

/// The key a destination value names (§12.3.2.3): a name or a string.
pub fn dest_key(dest: &Object) -> Option<&[u8]> {
    match dest {
        Object::Name(n) => Some(n.as_bytes()),
        Object::String(s) => Some(s),
        _ => None,
    }
}

/// The explicit destination array `dest` stands for, through a named
/// destination and a `/D` dictionary when it is one.
pub fn explicit_array(carry: &SourceDests<'_, '_>, dest: &Object) -> Option<Vec<Object>> {
    let graph = carry.source.graph();
    let mut current = graph.resolve(dest).clone();
    for _ in 0..8 {
        current = match current {
            Object::Array(items) => return Some(items),
            Object::Dict(d) => graph.resolve(d.get(b"D")?).clone(),
            other => graph
                .resolve(carry.resolver.lookup(dest_key(&other)?)?)
                .clone(),
        };
    }
    None
}

/// The source's outline, depth- and size-capped.
pub fn read_outline(carry: &SourceDests<'_, '_>) -> Vec<Entry> {
    let graph = carry.source.graph();
    let first = graph
        .catalog_dict()
        .and_then(|c| c.get(b"Outlines"))
        .map(|o| graph.resolve(o))
        .and_then(Object::as_dict)
        .and_then(|r| r.get(b"First"))
        .and_then(Object::as_reference);
    let mut budget = MAX_OUTLINE_ITEMS;
    read_siblings(carry, first, 0, &mut budget, &mut HashSet::new())
}

/// One sibling chain and everything under it: iterative across siblings so a
/// long flat outline cannot exhaust the stack.
fn read_siblings(
    carry: &SourceDests<'_, '_>,
    first: Option<ObjId>,
    depth: usize,
    budget: &mut usize,
    visited: &mut HashSet<ObjId>,
) -> Vec<Entry> {
    let graph = carry.source.graph();
    let mut out = Vec::new();
    let mut current = first.filter(|_| depth <= MAX_DEPTH);
    while let Some(id) = current {
        if *budget == 0 || !visited.insert(id) {
            break;
        }
        *budget -= 1;
        let Some(d) = graph.resolved(id).as_dict() else {
            break;
        };
        out.push(Entry {
            title: d
                .get(b"Title")
                .map_or_else(|| Object::String(Vec::new()), |o| graph.resolve(o).clone()),
            style: [&b"C"[..], b"F"]
                .iter()
                .filter_map(|k| Some((Name::from(*k), graph.resolve(d.get(k)?).clone())))
                .collect(),
            dest: goto_dest(graph, d),
            page: carry.resolver.resolve_target(graph, d),
            children: read_siblings(
                carry,
                d.get(b"First").and_then(Object::as_reference),
                depth + 1,
                budget,
                visited,
            ),
        });
        current = d.get(b"Next").and_then(Object::as_reference);
    }
    out
}

/// An item's destination value: `/Dest`, or a `/GoTo` action's `/D`
/// (§12.6.4.2).
fn goto_dest<G: ObjectGraph + ?Sized>(graph: &G, d: &Dict) -> Option<Object> {
    if let Some(dest) = d.get(b"Dest") {
        return Some(graph.resolve(dest).clone());
    }
    let action = graph.resolve(d.get(b"A")?).as_dict()?;
    let goto = action
        .get(b"S")
        .and_then(Object::as_name)
        .is_some_and(|s| s.as_bytes() == b"GoTo");
    if !goto {
        return None;
    }
    action.get(b"D").map(|o| graph.resolve(o).clone())
}

/// The entries aimed at an inserted page, plus the containers holding one; a
/// kept container whose own page was not inserted loses its destination.
pub fn prune(entries: Vec<Entry>, inserted: &HashSet<ObjId>) -> Vec<Entry> {
    entries
        .into_iter()
        .filter_map(|mut e| {
            e.children = prune(std::mem::take(&mut e.children), inserted);
            let aimed = e.page.is_some_and(|p| inserted.contains(&p));
            if !aimed {
                e.page = None;
            }
            (aimed || !e.children.is_empty()).then_some(e)
        })
        .collect()
}

/// Items in a pruned tree.
pub fn count(entries: &[Entry]) -> usize {
    entries.iter().map(|e| 1 + count(&e.children)).sum()
}

/// Point every annotation on the new pages that named a carried destination
/// at its final key, as a `/Names`-tree string (§12.3.2.3).
pub fn rewrite_links(
    new_page_ids: &[ObjId],
    keys: &BTreeMap<Vec<u8>, Vec<u8>>,
    scratch: &mut BTreeMap<ObjId, Object>,
) {
    if keys.is_empty() {
        return;
    }
    let mut annots: Vec<ObjId> = Vec::new();
    for page in new_page_ids {
        let list = match scratch
            .get(page)
            .and_then(Object::as_dict)
            .and_then(|d| d.get(b"Annots"))
        {
            Some(Object::Array(a)) => a.clone(),
            Some(Object::Reference(r)) => scratch
                .get(r)
                .and_then(Object::as_array)
                .map(<[Object]>::to_vec)
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        annots.extend(list.iter().filter_map(Object::as_reference));
    }
    for id in annots {
        let Some(Object::Dict(mut d)) = scratch.get(&id).cloned() else {
            continue;
        };
        rekey(&mut d, b"Dest", keys);
        match d.get(b"A").cloned() {
            Some(Object::Dict(mut a)) => {
                rekey(&mut a, b"D", keys);
                d.insert(Name::from(b"A"), Object::Dict(a));
            }
            Some(Object::Reference(r)) => {
                if let Some(Object::Dict(mut a)) = scratch.get(&r).cloned() {
                    rekey(&mut a, b"D", keys);
                    scratch.insert(r, Object::Dict(a));
                }
            }
            _ => {}
        }
        scratch.insert(id, Object::Dict(d));
    }
}

/// Replace `d[key]` with its carried key when it names a carried
/// destination.
fn rekey(d: &mut Dict, key: &[u8], keys: &BTreeMap<Vec<u8>, Vec<u8>>) {
    let new = d
        .get(key)
        .and_then(dest_key)
        .and_then(|k| keys.get(k))
        .cloned();
    if let Some(new) = new {
        d.insert(Name::from(key), Object::String(new));
    }
}
