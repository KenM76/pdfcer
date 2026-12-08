//! Reachability over an object graph: which objects a set of roots keeps
//! alive. Iterative and budgeted, because it runs on untrusted input.

use std::collections::HashSet;

use crate::graph::ObjectGraph;
use crate::limits::{MAX_COPY_DEPTH, MAX_REACHABLE_OBJECTS};
use crate::object::{ObjId, Object};

/// Every object reachable from `roots`, over `graph`.
///
/// `skip_parent_of` names objects whose `/Parent` entry must **not** be
/// followed. That single exception is what keeps a page's reachability
/// closure from being "the entire document": §7.7.3.2 gives every page a
/// `/Parent` pointing at its `Pages` node, which points at every sibling.
///
/// Iterative and budgeted ([`MAX_REACHABLE_OBJECTS`]): this runs on
/// untrusted input, and a recursive walk over an object *graph* — as
/// opposed to over one object's small value tree — is a stack overflow
/// waiting for a deep enough file.
#[doc(hidden)] // workspace-internal: called by pdfcer-core and its feature crates, not API
pub fn reachable<G: ObjectGraph + ?Sized>(
    graph: &G,
    roots: &[ObjId],
    skip_parent_of: &HashSet<ObjId>,
) -> HashSet<ObjId> {
    let mut seen: HashSet<ObjId> = HashSet::new();
    let mut stack: Vec<ObjId> = roots.to_vec();
    let mut budget = MAX_REACHABLE_OBJECTS;

    while let Some(id) = stack.pop() {
        if budget == 0 || !seen.insert(id) {
            continue;
        }
        budget = budget.saturating_sub(1);
        let Some(value) = graph.value(id) else {
            continue;
        };
        collect_references(value, skip_parent_of.contains(&id), 0, &mut stack);
    }
    seen
}

/// Push every reference in one value tree onto `out`.
///
/// `skip_parent` drops a top-level `/Parent` entry only — a nested
/// `/Parent` (an annotation's field parent, say) is a genuine ownership
/// edge and is followed.
#[doc(hidden)] // workspace-internal: called by pdfcer-core and its feature crates, not API
pub fn collect_references(value: &Object, skip_parent: bool, depth: usize, out: &mut Vec<ObjId>) {
    if depth > MAX_COPY_DEPTH {
        return;
    }
    match value {
        Object::Reference(id) => out.push(*id),
        Object::Array(items) => {
            for item in items {
                collect_references(item, false, depth.saturating_add(1), out);
            }
        }
        Object::Dict(dict) => {
            for (key, entry) in dict.iter() {
                if skip_parent && key.as_bytes() == b"Parent" {
                    continue;
                }
                collect_references(entry, false, depth.saturating_add(1), out);
            }
        }
        Object::Stream(stream) => {
            for (key, entry) in stream.dict.iter() {
                if skip_parent && key.as_bytes() == b"Parent" {
                    continue;
                }
                collect_references(entry, false, depth.saturating_add(1), out);
            }
        }
        _ => {}
    }
}
