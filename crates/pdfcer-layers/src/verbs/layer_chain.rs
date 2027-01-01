//! Reference chains and shared values under the layer-property verbs.
//!
//! A value slot (`/OCProperties`, `/D /ON`, a group's `/Usage`, …) may hold
//! a reference to a reference to the value. An edit writes at the object the
//! chain ends at and leaves the links as they are. A chain that ends at null,
//! a missing object (ISO 32000-1 §7.3.10: a reference to a missing object is
//! null) or a cycle is absent: an edit that needs a value replaces the slot
//! with a direct one and never writes through. A chain of [`MAX_HOPS`] or
//! more references is too long: the reader does not follow it, but a value
//! may be at its end, so the verbs refuse to write there
//! ([`super::layer_writable`]).
//!
//! A value reached by more than one reference in the document is shared
//! (one array that is both `/ON` and `/Locked`, one `/Usage` dictionary two
//! groups name). Editing it in place would edit every owner, so the edit is
//! made on a copy put directly in the slot being edited; everything under
//! that copy is copied too. Nothing is written when the edit changes nothing.

use std::cell::{Cell, OnceCell};
use std::collections::BTreeMap;

use pdfcer_model::object::{Dict, ObjId, Object};
use pdfcer_session::session::SessionCore;

/// A chain of this many references or more is too long. The same bound as
/// `ObjectGraph::resolve`, which follows at most `MAX_RESOLVE_DEPTH - 1`
/// references and is how the layer reader reaches every entry these verbs
/// write, so an edit reaches exactly the values a read shows.
pub(crate) const MAX_HOPS: usize = pdfcer_model::document::MAX_RESOLVE_DEPTH;

type Staged = BTreeMap<ObjId, Object>;

/// Where the value a slot leads to lives.
pub(crate) enum Chain {
    /// The slot holds the value itself.
    Direct,
    /// Every object id on the reference chain; the last holds the value.
    Indirect(Vec<ObjId>),
    /// Null, dangling or cyclic.
    Absent,
    /// [`MAX_HOPS`] references or more.
    TooLong,
}

/// Follow `slot`'s reference chain, reading `staged` before the document.
pub(crate) fn chain(
    load: &dyn Fn(ObjId) -> Option<Object>,
    staged: &Staged,
    slot: &Object,
) -> Chain {
    let Object::Reference(mut id) = *slot else {
        return Chain::Direct;
    };
    let mut ids: Vec<ObjId> = Vec::new();
    loop {
        if ids.contains(&id) {
            return Chain::Absent;
        }
        if ids.len().saturating_add(1) >= MAX_HOPS {
            return Chain::TooLong;
        }
        ids.push(id);
        let next = match staged.get(&id) {
            Some(o) => step(o),
            None => load(id).as_ref().map_or(Step::Absent, step),
        };
        match next {
            Step::Absent => return Chain::Absent,
            Step::Next(r) => id = r,
            Step::Value => return Chain::Indirect(ids),
        }
    }
}

enum Step {
    Absent,
    Next(ObjId),
    Value,
}

fn step(o: &Object) -> Step {
    match o {
        Object::Null => Step::Absent,
        Object::Reference(r) => Step::Next(*r),
        _ => Step::Value,
    }
}

/// The value `slot` leads to; `None` when absent.
pub(crate) fn resolved(
    load: &dyn Fn(ObjId) -> Option<Object>,
    staged: &Staged,
    slot: &Object,
) -> Option<Object> {
    match chain(load, staged, slot) {
        Chain::Direct => Some(slot.clone()),
        Chain::Indirect(ids) => ids
            .last()
            .and_then(|id| staged.get(id).cloned().or_else(|| load(*id))),
        Chain::Absent | Chain::TooLong => None,
    }
}

/// The session's objects, with a lazily counted reference census that says
/// which objects are shared.
pub(crate) struct Values<'a> {
    core: &'a SessionCore,
    refs: OnceCell<BTreeMap<ObjId, usize>>,
    copying: Cell<usize>,
}

impl<'a> Values<'a> {
    /// A view over `core` with no census taken yet.
    pub(crate) fn new(core: &'a SessionCore) -> Self {
        Self {
            core,
            refs: OnceCell::new(),
            copying: Cell::new(0),
        }
    }

    /// The session's value of `id`.
    pub(crate) fn load(&self, id: ObjId) -> Option<Object> {
        self.core.value(id).cloned()
    }

    /// [`resolved`] over this session.
    pub(crate) fn resolved(&self, staged: &Staged, slot: &Object) -> Option<Object> {
        resolved(&|id| self.load(id), staged, slot)
    }

    /// Whether editing through `ids` would edit a value another owner sees:
    /// any of them is referenced more than once, or the edit is already
    /// inside a copy.
    fn shared(&self, ids: &[ObjId]) -> bool {
        if self.copying.get() > 0 {
            return true;
        }
        let refs = self.refs.get_or_init(|| census(self.core));
        ids.iter()
            .any(|id| refs.get(id).copied().unwrap_or_default() > 1)
    }
}

/// How many references name each object, over every live object of the
/// session and the trailer. Iterative, so no input depth can overflow it.
fn census(core: &SessionCore) -> BTreeMap<ObjId, usize> {
    let mut refs: BTreeMap<ObjId, usize> = BTreeMap::new();
    let mut stack: Vec<&Object> = Vec::new();
    let base = core
        .base
        .objects()
        .filter(|io| !core.deleted.contains(&io.id) && !core.state.contains_key(&io.id))
        .map(|io| &io.value);
    for root in base.chain(core.state.values()) {
        stack.push(root);
        while let Some(o) = stack.pop() {
            match o {
                Object::Reference(id) => {
                    let n = refs.entry(*id).or_default();
                    *n = n.saturating_add(1);
                }
                Object::Array(items) => stack.extend(items.iter()),
                Object::Dict(d) => stack.extend(d.iter().map(|(_, v)| v)),
                Object::Stream(s) => stack.extend(s.dict.iter().map(|(_, v)| v)),
                _ => {}
            }
        }
    }
    for (_, v) in core.trailer.iter() {
        if let Object::Reference(id) = v {
            let n = refs.entry(*id).or_default();
            *n = n.saturating_add(1);
        }
    }
    refs
}

/// Edit the value `slot` leads to, as [`super::layer_order::layer_node`]
/// does, except that a shared value is copied into `slot` first and the copy
/// is put there only when `f` changed it.
pub(crate) fn value_node<T>(
    v: &Values<'_>,
    staged: &mut Staged,
    slot: &mut Object,
    f: impl FnOnce(&mut Staged, &mut Object) -> T,
) -> T {
    let load = |id: ObjId| v.load(id);
    match chain(&load, staged, slot) {
        Chain::Indirect(ids) if v.shared(&ids) => {
            let original = ids
                .last()
                .and_then(|id| staged.get(id).cloned().or_else(|| load(*id)))
                .unwrap_or(Object::Null);
            let mut copy = original.clone();
            v.copying.set(v.copying.get().saturating_add(1));
            let out = f(staged, &mut copy);
            v.copying.set(v.copying.get().saturating_sub(1));
            if copy != original {
                *slot = copy;
            }
            out
        }
        _ => super::layer_order::layer_node(&load, staged, slot, f),
    }
}

/// Add `me` to (`on`) or remove it from the array `slot` leads to. An array
/// already as asked is left untouched. Adding where `slot` leads to no array
/// replaces `slot` with `[me]`; removing from no array does nothing.
pub(crate) fn set_membership(
    v: &Values<'_>,
    staged: &mut Staged,
    slot: &mut Object,
    me: &Object,
    on: bool,
) {
    match v.resolved(staged, slot) {
        Some(Object::Array(a)) => {
            if a.contains(me) == on {
                return;
            }
            value_node(v, staged, slot, |_, a| {
                if let Object::Array(a) = a {
                    if on {
                        a.push(me.clone());
                    } else {
                        a.retain(|o| o != me);
                    }
                }
            });
        }
        _ if on => *slot = Object::Array(vec![me.clone()]),
        _ => {}
    }
}

/// `key` of `d` edited by `edit` on a working copy of its value (null when
/// absent); written back only when it changed, and never as null.
pub(crate) fn edit_entry(d: &mut Dict, key: &[u8], edit: impl FnOnce(&mut Object)) -> bool {
    let before = d.get(key).cloned().unwrap_or(Object::Null);
    let mut after = before.clone();
    edit(&mut after);
    if after == before {
        return false;
    }
    if matches!(after, Object::Null) {
        d.remove(key);
    } else {
        d.insert(pdfcer_model::object::Name(key.to_vec()), after);
    }
    true
}
