//! A session read as it will stand once a pending write commits.

use std::collections::{BTreeMap, HashSet};

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{ObjId, Object, Stream};

use crate::session::SessionCore;

/// A session plus pending, uncommitted writes: what is reachable *after* a
/// structural splice is a question asked before that splice commits.
#[derive(Debug)]
pub struct PendingGraph<'a> {
    /// The session under the pending writes.
    pub core: &'a SessionCore,
    /// Pending object values, shadowing the session.
    pub scratch: &'a BTreeMap<ObjId, Object>,
    /// Objects the pending command deletes; they read as absent.
    pub removed: &'a HashSet<ObjId>,
}

impl ObjectGraph for PendingGraph<'_> {
    fn value(&self, id: ObjId) -> Option<&Object> {
        if self.removed.contains(&id) {
            return None;
        }
        self.scratch.get(&id).or_else(|| self.core.value(id))
    }

    fn trailer_entry(&self, key: &[u8]) -> Option<&Object> {
        self.core.trailer.get(key)
    }

    fn stream_raw(&self, stream: &Stream) -> Option<&[u8]> {
        ObjectGraph::stream_raw(self.core, stream)
    }
}
