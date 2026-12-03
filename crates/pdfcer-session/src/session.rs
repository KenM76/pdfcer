//! The document-generic half of `pdfcer_core::edit::EditSession`: the base
//! document, the object overlay, deletions, the working trailer and the
//! command history. Nothing here knows about any feature
//! (decision 230).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;

use pdfcer_model::document::Document;
use pdfcer_model::object::{Dict, ObjId, Object};

use crate::history::{self, Entry};

#[derive(Debug)]
pub struct SessionCore {
    /// The opened document. Never mutated; every edit lands in `state`.
    pub base: Arc<Document>,
    /// Objects this session has written, shadowing `base`.
    pub state: BTreeMap<ObjId, Object>,
    /// Objects this session has deleted.
    pub deleted: BTreeSet<ObjId>,
    /// The working trailer.
    pub trailer: Dict,
    /// The next free object number, `None` once the space is exhausted.
    pub next_number: Option<u32>,
    pub undo: Vec<Entry>,
    pub redo: Vec<Entry>,
    /// Identity for checkpoints; a checkpoint from another session is refused.
    pub session_serial: u64,
    /// Commands dropped off the bottom of `undo` past the depth bound.
    pub evictions: u64,
    pub evicted_tail: VecDeque<Entry>,
    /// Authored stream bytes (R45). A stream this session created keeps the
    /// span model: its `data_span` is in the combined `base.len() + local`
    /// coordinate system and resolves here. Empty until something is
    /// authored, so a session that authors nothing saves exactly as before.
    pub staging: Vec<u8>,
}

impl SessionCore {
    /// A session over `doc` with an empty overlay and history.
    pub fn new(doc: Document) -> Self {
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
            session_serial: history::next_serial(),
            evictions: 0,
            evicted_tail: VecDeque::new(),
            staging: Vec::new(),
        }
    }

    /// The same document state with an empty history and a fresh identity.
    pub fn snapshot(&self) -> Self {
        Self {
            base: Arc::clone(&self.base),
            state: self.state.clone(),
            deleted: self.deleted.clone(),
            trailer: self.trailer.clone(),
            next_number: self.next_number,
            undo: Vec::new(),
            redo: Vec::new(),
            session_serial: history::next_serial(),
            evictions: 0,
            evicted_tail: VecDeque::new(),
            staging: self.staging.clone(),
        }
    }
}
