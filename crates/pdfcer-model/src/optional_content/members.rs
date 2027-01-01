//! Which groups an optional-content entry names, and group identity through
//! a reference chain (ISO 32000-1 §8.11.2, §7.3.10).

use std::collections::BTreeSet;

use super::{MAX_VE_DEPTH, is_ocmd, oc_refs};
use crate::document::MAX_RESOLVE_DEPTH;
use crate::graph::ObjectGraph;
use crate::object::{Dict, ObjId, Object};

/// The object a reference chain starting at `id` ends at: `id` itself unless
/// the object's value is another reference (§7.3.10: "any object value may be
/// a direct or an indirect reference; the semantics are equivalent").
///
/// A group is keyed by object identity, so `7 0 obj 8 0 R endobj` and object
/// 8 must name the same group. A chain longer than [`MAX_RESOLVE_DEPTH`]
/// stops where the bound is reached.
#[must_use]
pub fn group_id<G: ObjectGraph + ?Sized>(graph: &G, id: ObjId) -> ObjId {
    let mut current = id;
    for _ in 0..MAX_RESOLVE_DEPTH {
        match graph.value(current) {
            Some(Object::Reference(next)) => current = *next,
            _ => break,
        }
    }
    current
}

/// Whether group `id` is in `off`, as written or as the object its reference
/// chain ends at ([`group_id`]).
pub(super) fn group_off<G: ObjectGraph + ?Sized>(
    graph: &G,
    off: &BTreeSet<ObjId>,
    id: ObjId,
) -> bool {
    off.contains(&id) || off.contains(&group_id(graph, id))
}

/// Every group an `/OC` value names: the value itself when it is a reference
/// to a group, or the groups in a membership dictionary's `/OCGs` and `/VE`
/// (§8.11.2.2), whether the dictionary is referenced or written in place.
///
/// For discovery ("is this group still used?"), not evaluation: a `/VE`
/// this does not evaluate still names its groups, and a membership
/// dictionary used as a `/VE` operand (not allowed, §8.11.2.2) has its
/// `/OCGs` listed rather than dropped. `/VE` nesting is bounded by
/// [`MAX_VE_DEPTH`] and guarded against reference cycles. A group written
/// in place has no identity and is not listed.
#[must_use]
pub fn oc_value_groups<G: ObjectGraph + ?Sized>(graph: &G, oc: &Object) -> Vec<ObjId> {
    let mut out = Vec::new();
    match graph.resolve(oc).as_dict() {
        Some(d) if is_ocmd(graph, d) => membership_groups(graph, d, &mut out),
        Some(_) => out.extend(oc.as_reference()),
        None => {}
    }
    out
}

/// The groups membership dictionary `d` names in `/OCGs` and `/VE`, appended
/// to `out` in file order.
fn membership_groups<G: ObjectGraph + ?Sized>(graph: &G, d: &Dict, out: &mut Vec<ObjId>) {
    out.extend(oc_refs(graph, d.get(b"OCGs")));
    ve_groups(graph, d.get(b"VE"), 0, &mut Vec::new(), out);
}

fn ve_groups<G: ObjectGraph + ?Sized>(
    graph: &G,
    obj: Option<&Object>,
    depth: usize,
    visited: &mut Vec<ObjId>,
    out: &mut Vec<ObjId>,
) {
    let Some(obj) = obj else {
        return;
    };
    if depth > MAX_VE_DEPTH {
        return;
    }
    let id = obj.as_reference();
    if let Some(id) = id {
        if visited.contains(&id) {
            return;
        }
        visited.push(id);
    }
    match graph.resolve(obj) {
        Object::Array(items) => {
            for item in items {
                ve_groups(graph, Some(item), depth.saturating_add(1), visited, out);
            }
        }
        Object::Dict(d) => match id {
            Some(_) if is_ocmd(graph, d) => out.extend(oc_refs(graph, d.get(b"OCGs"))),
            Some(id) => out.push(id),
            None => {}
        },
        _ => {}
    }
    if id.is_some() {
        visited.pop();
    }
}
