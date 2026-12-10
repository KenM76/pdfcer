//! Applying, undoing and redoing a [`Command`] against a [`SessionCore`].
//!
//! The order of every step is the contract the editor relies on; features
//! observe it through [`SessionHost`]'s hooks, which default to nothing, so a
//! session with no features is just `struct H(SessionCore)` plus `core`/`core_mut`.

use pdfcer_model::object::{ObjId, Object};

use crate::history::{Command, Entry};
use crate::kind::CommandKind;
use crate::session::SessionCore;

/// The undo depth bound (ARCHITECTURE §11.1). Dropping the oldest command is
/// safe only because the dirty set is a diff against the base, never a replay.
pub const MAX_UNDO_DEPTH: usize = 256;

/// Something that owns a [`SessionCore`] and wants to observe edits to it.
///
/// Hook order inside [`commit`]: `before_apply`, the object writes (each
/// calling `on_write` first), `after_writes` (may append writes to the command
/// and apply them itself), existence changes and trailer (each calling
/// `on_structure_change`), redo cleared, the entry pushed, `after_push`, the
/// oldest entry evicted past [`MAX_UNDO_DEPTH`] through `on_evict`, then
/// `postcondition`.
pub trait SessionHost {
    fn core(&self) -> &SessionCore;
    fn core_mut(&mut self) -> &mut SessionCore;
    /// Before any commit, undo or redo touches the core.
    fn before_apply(&mut self) {}
    /// Before one overlay slot is written.
    fn on_write(&mut self, _id: ObjId) {}
    /// Before an existence flag or the trailer changes.
    fn on_structure_change(&mut self) {}
    /// After a commit's object writes, before its existence changes.
    fn after_writes(&mut self, _command: &mut Command) {}
    /// After a commit's entry is on the undo stack.
    fn after_push(&mut self) {}
    /// The oldest entry, dropped by the depth bound. The default keeps it
    /// in the evicted tail so [`crate::checkpoint::rollback`] can restore it.
    fn on_evict(&mut self, entry: Entry) {
        crate::checkpoint::note_eviction(self.core_mut(), entry);
    }
    /// Whether the host folds every commit into an open undo group itself,
    /// so [`crate::fold::coalesce`] has nothing left to fold.
    fn in_undo_group(&self) -> bool {
        false
    }
    /// Checked last on every commit.
    fn postcondition(&self) {}
}

/// Write one overlay slot; `None` removes the entry (read through to the base,
/// or for a created object, not existing at all).
pub fn put_state<H: SessionHost + ?Sized>(host: &mut H, id: ObjId, value: Option<Object>) {
    host.on_write(id);
    let state = &mut host.core_mut().state;
    match value {
        Some(v) => {
            state.insert(id, v);
        }
        None => {
            state.remove(&id);
        }
    }
}

/// Set or clear one object's deleted flag.
pub fn put_deleted<H: SessionHost + ?Sized>(host: &mut H, id: ObjId, is_deleted: bool) {
    host.on_structure_change();
    let deleted = &mut host.core_mut().deleted;
    if is_deleted {
        deleted.insert(id);
    } else {
        deleted.remove(&id);
    }
}

/// Apply `command`, push it on the undo stack and clear redo.
pub fn commit<H: SessionHost + ?Sized>(host: &mut H, mut command: Command) {
    host.before_apply();
    for write in &command.objects {
        put_state(host, write.id, write.after.clone());
    }
    host.after_writes(&mut command);
    for removal in &command.removals {
        put_deleted(host, removal.id, removal.is_deleted);
    }
    if let Some((_, after)) = &command.trailer {
        host.core_mut().trailer = after.clone();
        host.on_structure_change();
    }
    let core = host.core_mut();
    core.redo.clear();
    core.undo.push(Entry::new(command));
    host.after_push();
    if host.core().undo.len() > MAX_UNDO_DEPTH {
        let oldest = host.core_mut().undo.remove(0);
        host.on_evict(oldest);
    }
    host.postcondition();
}

/// Pop the newest undo entry and restore its `before` state, without
/// offering it to redo.
pub fn revert_last<H: SessionHost + ?Sized>(host: &mut H) -> Option<Entry> {
    let command = host.core_mut().undo.pop()?;
    for write in &command.objects {
        put_state(host, write.id, write.before.clone());
    }
    for removal in &command.removals {
        put_deleted(host, removal.id, removal.was_deleted);
    }
    if let Some((before, _)) = &command.trailer {
        host.core_mut().trailer = before.clone();
        host.on_structure_change();
    }
    Some(command)
}

/// Undo the newest command, returning its kind.
pub fn undo<H: SessionHost + ?Sized>(host: &mut H) -> Option<CommandKind> {
    host.before_apply();
    let entry = revert_last(host)?;
    let kind = entry.kind;
    host.core_mut().redo.push(entry);
    Some(kind)
}

/// Redo the newest undone command, returning its kind.
pub fn redo<H: SessionHost + ?Sized>(host: &mut H) -> Option<CommandKind> {
    host.before_apply();
    let command = host.core_mut().redo.pop()?;
    for write in &command.objects {
        put_state(host, write.id, write.after.clone());
    }
    for removal in &command.removals {
        put_deleted(host, removal.id, removal.is_deleted);
    }
    if let Some((_, after)) = &command.trailer {
        host.core_mut().trailer = after.clone();
        host.on_structure_change();
    }
    let kind = command.kind;
    host.core_mut().undo.push(command);
    Some(kind)
}
