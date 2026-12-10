//! A scratch copy of the dictionaries one outline edit touches, so a splice
//! reads the links as the edit has already left them.

use std::collections::BTreeMap;

use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::session::SessionCore;

use super::tree::{adjust_count, dict_of, link};

/// The dictionaries loaded so far, each as the edit has left it.
pub(super) struct Scratch<'a> {
    core: &'a SessionCore,
    dicts: BTreeMap<ObjId, Dict>,
}

/// Where an item sits among its siblings.
#[derive(Clone, Copy)]
pub(super) struct Slot {
    pub parent: ObjId,
    pub prev: Option<ObjId>,
    pub next: Option<ObjId>,
}

impl<'a> Scratch<'a> {
    /// An empty overlay: nothing staged, so every read comes from `core`.
    pub fn new(core: &'a SessionCore) -> Self {
        Self {
            core,
            dicts: BTreeMap::new(),
        }
    }

    /// Stage `dict` as `id`'s value.
    pub fn put(&mut self, id: ObjId, dict: Dict) {
        self.dicts.insert(id, dict);
    }

    /// `id`'s dictionary for editing, or `None` when it is not one.
    fn edit(&mut self, id: ObjId) -> Option<&mut Dict> {
        if !self.dicts.contains_key(&id) {
            self.dicts.insert(id, dict_of(self.core, id)?.clone());
        }
        self.dicts.get_mut(&id)
    }

    /// The object `id`'s `key` refers to, as edited so far.
    pub fn link(&mut self, id: ObjId, key: &[u8]) -> Option<ObjId> {
        link(self.edit(id)?, key)
    }

    /// Point `id`'s `key` at `to`, or remove it.
    fn set(&mut self, id: ObjId, key: &[u8], to: Option<ObjId>) {
        let Some(d) = self.edit(id) else { return };
        if let Some(to) = to {
            d.insert(Name::from(key), Object::Reference(to));
        } else {
            d.remove(key);
        }
    }

    /// Point what precedes `slot` at `next` and what follows it at `prev`:
    /// the siblings there, or the parent's own ends.
    fn join(&mut self, slot: Slot, next: Option<ObjId>, prev: Option<ObjId>) {
        match slot.prev {
            Some(p) => self.set(p, b"Next", next),
            None => self.set(slot.parent, b"First", next),
        }
        match slot.next {
            Some(n) => self.set(n, b"Prev", prev),
            None => self.set(slot.parent, b"Last", prev),
        }
    }

    /// Close the hole an item at `slot` leaves.
    pub fn unlink(&mut self, slot: Slot) {
        self.join(slot, slot.next, slot.prev);
    }

    /// Put `item` at `slot`.
    pub fn splice(&mut self, item: ObjId, slot: Slot) {
        self.set(item, b"Parent", Some(slot.parent));
        self.set(item, b"Prev", slot.prev);
        self.set(item, b"Next", slot.next);
        self.join(slot, Some(item), Some(item));
    }

    /// Adjust each node's `/Count` by `delta` visible items.
    pub fn adjust_counts(&mut self, ids: impl IntoIterator<Item = ObjId>, delta: i64) {
        for id in ids {
            if let Some(d) = self.edit(id) {
                adjust_count(d, delta);
            }
        }
    }

    /// The writes for what actually changed.
    pub fn into_writes(self) -> Vec<ObjectWrite> {
        let core = self.core;
        self.dicts
            .into_iter()
            .map(|(id, d)| (id, Object::Dict(d)))
            .filter(|(id, after)| core.value(*id) != Some(after))
            .map(|(id, after)| core.object_write(id, after))
            .collect()
    }
}
