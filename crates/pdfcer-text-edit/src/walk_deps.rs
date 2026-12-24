//! The object dependencies of a page's text-edit record walk.

use std::collections::BTreeSet;

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, ObjId, Object};
use pdfcer_session::session::SessionCore;

/// The objects a page's text-edit records depend on beyond its content and
/// resource dictionary: everything reachable from `/Font` and `/Properties`
/// of `resources`, with the session's current value of each.
///
/// A memoised record walk compares this list to decide whether it is still
/// current. The traversal is bounded in depth and in distinct ids, so a
/// hostile reference graph cannot make it unbounded.
#[must_use]
pub fn text_walk_deps(core: &SessionCore, resources: &Dict) -> Vec<(ObjId, Option<Object>)> {
    // Font → Type0 → DescendantFonts → CIDFont → FontDescriptor →
    // FontFile is six levels; the id cap bounds a hostile graph.
    const MAX_DEPTH: u8 = 6;
    const MAX_IDS: usize = 4096;
    let view = core.view();
    let mut ids = BTreeSet::new();
    let mut stack: Vec<(&Object, u8)> = [b"Font".as_slice(), b"Properties"]
        .iter()
        .filter_map(|k| resources.get(k).map(|o| (o, 0)))
        .collect();
    while let Some((o, depth)) = stack.pop() {
        match o {
            Object::Reference(id) => {
                if depth < MAX_DEPTH && ids.len() < MAX_IDS && ids.insert(*id) {
                    stack.push((view.resolve(o), depth + 1));
                }
            }
            Object::Dict(d) => stack.extend(d.iter().map(|(_, v)| (v, depth))),
            Object::Stream(st) => stack.extend(st.dict.iter().map(|(_, v)| (v, depth))),
            Object::Array(a) => stack.extend(a.iter().map(|v| (v, depth))),
            _ => {}
        }
    }
    ids.into_iter()
        .map(|id| (id, core.state.get(&id).cloned()))
        .collect()
}
