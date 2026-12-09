//! The document-generic half of `pdfcer_core::edit::EditSession`: the base
//! document, the object overlay, deletions, the working trailer and the
//! command history. Nothing here knows about any feature
//! (decision 230).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;

use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::document::Document;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, IndirectObject, ObjId, Object, Stream};
use pdfcer_model::span::ByteSpan;
use pdfcer_model::view::StreamSource;

use crate::history::{self, Entry, ObjectWrite};

/// The message every encrypted-document edit refusal carries (re-exported
/// as `pdfcer_core::edit::ENCRYPTED_EDIT_REFUSED`). It names no shell
/// control; a shell words the remedy itself.
pub const ENCRYPTED_EDIT_REFUSED: &str = "the document is encrypted, and either the password that opened it does not permit this edit (open it with the owner password) or it uses RC4, which is kept only when edits under RC4 are allowed";

/// Whether an edit governed by any of `bits` is refused on `doc` — the one
/// test every editing verb applies to an encrypted document.
///
/// A plain document is never refused. An encrypted one is refused when its
/// save could not be appended (RC4, which pdfcer never writes) or when the
/// password that opened it grants none of `bits` (ISO 32000-2 Table 22; the
/// owner password grants every bit).
#[must_use]
pub fn encryption_forbids(doc: &Document, bits: &[PermissionBit]) -> bool {
    doc.encryption()
        .is_some_and(|e| e.edit_refusal(bits).is_some())
}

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

    /// The current value of `id`: the overlay if an edit touched it,
    /// otherwise the base document's. A deleted object reads as absent,
    /// as its freed cross-reference entry will after the save (§7.5.4).
    #[must_use]
    pub fn value(&self, id: ObjId) -> Option<&Object> {
        if self.deleted.contains(&id) {
            return None;
        }
        self.state
            .get(&id)
            .or_else(|| self.base.get(id).map(|io: &IndirectObject| &io.value))
    }

    /// An [`ObjectWrite`] replacing `id` with the dictionary `updated`, with
    /// the overlay's value as `before` so undo restores exactly what was
    /// there (possibly nothing).
    #[must_use]
    pub fn dict_write(&self, id: ObjId, updated: Dict) -> ObjectWrite {
        ObjectWrite {
            id,
            before: self.state.get(&id).cloned(),
            after: Some(Object::Dict(updated)),
        }
    }

    /// Allocate the next object number for a created object, or `None`
    /// when the number space is exhausted. Never rewound on undo: §7.5.4
    /// never reuses a number, and rewinding could collide with a redo.
    pub fn alloc_number(&mut self) -> Option<u32> {
        let n = self.next_number?;
        self.next_number = n.checked_add(1);
        Some(n)
    }

    /// Append `content` to the staging buffer (R45) and return its span in
    /// the combined `base.len() + staging` coordinate system, so a created
    /// stream keeps the span model rather than owning bytes.
    pub fn stage_bytes(&mut self, content: &[u8]) -> ByteSpan {
        let start = self.base.bytes().len().saturating_add(self.staging.len());
        self.staging.extend_from_slice(content);
        ByteSpan::new(start, content.len())
    }
}

/// The session's working document: overlay over base, its working trailer,
/// and stream bytes from the base file or the staging buffer.
impl ObjectGraph for SessionCore {
    fn value(&self, id: ObjId) -> Option<&Object> {
        Self::value(self, id)
    }

    fn trailer_entry(&self, key: &[u8]) -> Option<&Object> {
        self.trailer.get(key)
    }

    fn stream_raw(&self, stream: &Stream) -> Option<&[u8]> {
        StreamSource::Split {
            base: self.base.bytes(),
            staged: &self.staging,
        }
        .slice(stream.data_span)
    }
}
