//! The document-generic half of `pdfcer_core::edit::EditSession`: the base
//! document, the object overlay, deletions, the working trailer and the
//! command history. Nothing here knows about any feature
//! (decision 230).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;

use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::document::Document;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, IndirectObject, Name, ObjId, Object, Stream};
use pdfcer_model::page_tree::{self, PageTreeError};
use pdfcer_model::span::ByteSpan;
use pdfcer_model::view::{DocumentView, StreamSource};

use crate::history::{self, Entry, ObjectWrite};

/// The message every encrypted-document edit refusal carries (re-exported
/// as `pdfcer_session::session::ENCRYPTED_EDIT_REFUSED`). It names no shell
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
        self.object_write(id, Object::Dict(updated))
    }

    /// As [`Self::dict_write`], for a value of any type.
    #[must_use]
    pub fn object_write(&self, id: ObjId, updated: Object) -> ObjectWrite {
        ObjectWrite {
            id,
            before: self.state.get(&id).cloned(),
            after: Some(updated),
        }
    }

    /// An [`Self::object_write`] per entry of `values`, in id order.
    #[must_use]
    pub fn object_writes(&self, values: BTreeMap<ObjId, Object>) -> Vec<ObjectWrite> {
        values
            .into_iter()
            .map(|(id, value)| self.object_write(id, value))
            .collect()
    }

    /// The dictionary `id` holds with the pending `scratch` values layered
    /// over the session.
    #[must_use]
    pub fn staged_dict(&self, id: ObjId, scratch: &BTreeMap<ObjId, Object>) -> Option<Dict> {
        scratch
            .get(&id)
            .or_else(|| self.value(id))
            .and_then(Object::as_dict)
            .cloned()
    }

    /// `obj`, following one indirect reference.
    #[must_use]
    pub fn deref<'a>(&'a self, obj: Option<&'a Object>) -> Option<&'a Object> {
        match obj? {
            Object::Reference(id) => self.value(*id),
            direct => Some(direct),
        }
    }

    /// The dictionary `obj` is or refers to; a stream's dictionary counts.
    #[must_use]
    pub fn deref_dict(&self, obj: Option<&Object>) -> Option<Dict> {
        match self.deref(obj)? {
            Object::Dict(dict) => Some(dict.clone()),
            Object::Stream(stream) => Some(stream.dict.clone()),
            _ => None,
        }
    }

    /// Whether `id` reads as a stream now: the test before freeing an object
    /// found under a key the standard defines as holding a stream.
    #[must_use]
    pub fn resolves_to_stream(&self, id: ObjId) -> bool {
        matches!(self.value(id), Some(Object::Stream(_)))
    }

    /// The first of `ids` the page tree needs: a page, a node above one, or
    /// the catalog. Removing it would cost the document its pages.
    ///
    /// # Errors
    ///
    /// [`PageTreeError`] when the page tree cannot be walked.
    pub fn first_in_page_tree(&self, ids: &[ObjId]) -> Result<Option<ObjId>, PageTreeError> {
        let mut tree: BTreeSet<ObjId> = BTreeSet::new();
        for slot in page_tree::page_slots(self)? {
            tree.insert(slot.id);
            tree.extend(slot.ancestors.iter().copied());
        }
        tree.extend(self.catalog_id());
        Ok(ids.iter().copied().find(|id| tree.contains(id)))
    }

    /// Every object id readable now, ascending. Not a reachability walk: an
    /// object no carrier reaches is listed too.
    #[must_use]
    pub fn live_object_ids(&self) -> Vec<ObjId> {
        let mut ids: Vec<ObjId> = self.base.objects().map(|io| io.id).collect();
        ids.extend(self.state.keys().copied());
        ids.sort_unstable();
        ids.dedup();
        ids.retain(|id| !self.deleted.contains(id));
        ids
    }

    /// Create a stream object from `dict` and `content`, pushing its write.
    /// `None` when object numbers are exhausted.
    pub fn new_stream(
        &mut self,
        mut dict: Dict,
        content: &[u8],
        objects: &mut Vec<ObjectWrite>,
    ) -> Option<ObjId> {
        let id = ObjId::new(self.alloc_number()?, 0);
        dict.insert(
            Name::from(b"Length"),
            Object::Integer(i64::try_from(content.len()).unwrap_or(i64::MAX)),
        );
        let data_span = self.stage_bytes(content);
        objects.push(ObjectWrite {
            id,
            before: None,
            after: Some(Object::Stream(Stream { dict, data_span })),
        });
        Some(id)
    }

    /// The `/Contents` value `plan` yields with `overlay_id` appended,
    /// allocating the command's wrapper pair into `wrap` and `objects` when
    /// the plan needs one and none exists yet. `None` when object numbers are
    /// exhausted.
    pub fn finish_overlay(
        &mut self,
        plan: &page_tree::OverlayAppend,
        overlay_id: ObjId,
        wrap: &mut Option<page_tree::WrapStreams>,
        objects: &mut Vec<ObjectWrite>,
    ) -> Option<Object> {
        let pair = match (plan.needs_wrap(), *wrap) {
            (false, _) => None,
            (true, Some(pair)) => Some(pair),
            (true, None) => {
                let save = self.new_stream(Dict::new(), page_tree::WRAP_SAVE, objects)?;
                let restore = self.new_stream(Dict::new(), page_tree::WRAP_RESTORE, objects)?;
                let pair = page_tree::WrapStreams { save, restore };
                *wrap = Some(pair);
                Some(pair)
            }
        };
        plan.finish(overlay_id, pair)
    }

    /// A read-only [`DocumentView`] of the working document: overlay,
    /// deletions, base, and stream bytes from the base file or staging.
    #[must_use]
    pub fn view(&self) -> DocumentView<'_> {
        DocumentView::with_source(
            self,
            StreamSource::Split {
                base: self.base.bytes(),
                staged: &self.staging,
            },
            self.effective_version(),
        )
    }

    /// The document's PDF version as the working catalog states it:
    /// `/Version` there, when higher than the header's, else the header's
    /// (ISO 32000-1 7.5.2).
    #[must_use]
    pub fn effective_version(&self) -> pdfcer_model::PdfVersion {
        let base = self.base.version();
        let written = self
            .catalog_id()
            .and_then(|id| self.value(id))
            .and_then(Object::as_dict)
            .and_then(|d| d.get(b"Version"))
            .and_then(Object::as_name)
            .and_then(|n| parse_version(n.as_bytes()));
        written.map_or(base, |v| v.max(base))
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

fn parse_version(name: &[u8]) -> Option<pdfcer_model::PdfVersion> {
    let (major, minor) = std::str::from_utf8(name).ok()?.split_once('.')?;
    Some(pdfcer_model::PdfVersion {
        major: major.parse().ok()?,
        minor: minor.parse().ok()?,
    })
}
