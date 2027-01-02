//! Which objects the document still uses once a pending edit commits.

use std::collections::{BTreeMap, HashSet};

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{ObjId, Object};
use pdfcer_session::pending::PendingGraph;
use pdfcer_session::session::SessionCore;

/// The objects in use, by reachability from the trailer.
pub(super) struct InUse {
    reached: HashSet<ObjId>,
    /// A reached object could not be read, so what it refers to is unknown.
    unreadable: bool,
}

impl InUse {
    /// Walk everything the trailer reaches with the `pending` values laid
    /// over the session. The walk has no depth or object limit: a limit
    /// would report an object it never got to as unused.
    pub(super) fn after(core: &SessionCore, pending: &BTreeMap<ObjId, Object>) -> Self {
        let removed = HashSet::new();
        let graph = PendingGraph {
            core,
            scratch: pending,
            removed: &removed,
        };
        let mut found = Self {
            reached: HashSet::new(),
            unreadable: false,
        };
        let mut stack: Vec<&Object> = core.trailer.iter().map(|(_, value)| value).collect();
        while let Some(object) = stack.pop() {
            match object {
                Object::Reference(id) => {
                    if !found.reached.insert(*id) {
                        continue;
                    }
                    match graph.value(*id) {
                        Some(value) => stack.push(value),
                        None => found.unreadable |= unreadable(core, *id),
                    }
                }
                Object::Array(items) => stack.extend(items),
                Object::Dict(dict) => stack.extend(dict.iter().map(|(_, value)| value)),
                Object::Stream(stream) => {
                    stack.extend(stream.dict.iter().map(|(_, value)| value));
                }
                Object::Null
                | Object::Boolean(_)
                | Object::Integer(_)
                | Object::Real(_)
                | Object::String(_)
                | Object::Name(_) => {}
            }
        }
        found
    }

    /// Whether `id` is in use, or may be: an object that could not be read
    /// may refer to anything.
    pub(super) fn holds(&self, id: ObjId) -> bool {
        self.unreadable || self.reached.contains(&id)
    }
}

/// Whether the file defines `id` without it being readable. A reference to an
/// object the file does not define is null (ISO 32000-1 §7.3.10).
fn unreadable(core: &SessionCore, id: ObjId) -> bool {
    !core.deleted.contains(&id) && core.base.unreadable_object(id)
}
