//! The document-generic half of [`EditSession`](super::EditSession): the base
//! document, the object overlay, deletions, the working trailer and the
//! command history. Nothing here knows about any feature; it is the part
//! that moves to the `pdfcer-session` base crate (decision 230).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;

use super::checkpoint::{self, Entry};
use crate::document::Document;
use crate::object::{Dict, ObjId, Object};

#[derive(Debug)]
pub(crate) struct SessionCore {
    /// The opened document. Never mutated; every edit lands in `state`.
    pub(crate) base: Arc<Document>,
    /// Objects this session has written, shadowing `base`.
    pub(crate) state: BTreeMap<ObjId, Object>,
    /// Objects this session has deleted.
    pub(crate) deleted: BTreeSet<ObjId>,
    /// The working trailer.
    pub(crate) trailer: Dict,
    /// The next free object number, `None` once the space is exhausted.
    pub(crate) next_number: Option<u32>,
    pub(crate) undo: Vec<Entry>,
    pub(crate) redo: Vec<Entry>,
    /// Identity for checkpoints; a checkpoint from another session is refused.
    pub(crate) session_serial: u64,
    /// Commands dropped off the bottom of `undo` past the depth bound.
    pub(crate) evictions: u64,
    pub(crate) evicted_tail: VecDeque<Entry>,
}

impl SessionCore {
    /// A session over `doc` with an empty overlay and history.
    pub(crate) fn new(doc: Document) -> Self {
        let trailer = doc.trailer().clone();
        let next_number = doc.next_object_number();
        Self {
            base: Arc::new(doc),
            state: BTreeMap::new(),
            deleted: BTreeSet::new(),
            trailer,
            next_number,
            undo: Vec::new(),
            redo: Vec::new(),
            session_serial: checkpoint::next_serial(),
            evictions: 0,
            evicted_tail: VecDeque::new(),
        }
    }

    /// The same document state with an empty history and a fresh identity.
    pub(crate) fn snapshot(&self) -> Self {
        Self {
            base: Arc::clone(&self.base),
            state: self.state.clone(),
            deleted: self.deleted.clone(),
            trailer: self.trailer.clone(),
            next_number: self.next_number,
            undo: Vec::new(),
            redo: Vec::new(),
            session_serial: checkpoint::next_serial(),
            evictions: 0,
            evicted_tail: VecDeque::new(),
        }
    }
}
