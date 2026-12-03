//! The command log's records: one [`Command`] per committed edit, the
//! object writes and existence changes it made, and the serial-stamped
//! [`Entry`] the undo and redo stacks hold. Feature crates build commands
//! from these; the session applies and reverts them.

use std::ops::{Deref, DerefMut};
use std::sync::atomic::{AtomicU64, Ordering};

use pdfcer_model::object::{Dict, ObjId, Object};

use crate::kind::CommandKind;

/// One entry on the undo stack: the set of writes it performed, each
/// paired with the value that was there before.
///
/// `before`/`after` are `Option<Object>` because "absent from the
/// session state" is a real, distinct value: it means *fall through to
/// the base document*, and for a created object it means *this object
/// does not exist at all*. Collapsing the two into a sentinel `Object`
/// would make undoing a creation impossible to express.
#[derive(Debug, Clone)]
pub struct Command {
    pub kind: CommandKind,
    pub objects: Vec<ObjectWrite>,
    /// Objects whose *existence* this command changed, each with the
    /// before/after flag.
    ///
    /// A separate axis from `objects` because deletion is a separate
    /// axis: an object can be edited without being deleted, deleted
    /// without being edited, or — when a page is removed and its parent
    /// node rewritten in the same command — both, on different objects.
    /// Folding "deleted" into `ObjectWrite`'s `Option<Object>` would
    /// collide with the meaning that option already carries ("absent
    /// from the overlay, read through to the base").
    pub removals: Vec<Removal>,
    /// The whole working trailer before/after, when the command changed
    /// it. Whole rather than per-key because the only Pass 3.1 command
    /// that touches the trailer adds exactly one key to it, so a whole
    /// copy of a handful of entries is cheaper than the bookkeeping to
    /// track which — and it cannot get the restore subtly wrong.
    pub trailer: Option<(Dict, Dict)>,
}

/// One object-level write inside a [`Command`].
#[derive(Debug, Clone)]
pub struct ObjectWrite {
    pub id: ObjId,
    pub before: Option<Object>,
    pub after: Option<Object>,
}

/// One object-existence change inside a [`Command`].
#[derive(Debug, Clone, Copy)]
pub struct Removal {
    pub id: ObjId,
    pub was_deleted: bool,
    pub is_deleted: bool,
}

/// How many commands the depth bound evicted most recently are kept, so a
/// rollback can put them back. A gesture longer than this, run at full
/// depth, loses the excess from the bottom of the history (reported in
/// `Rollback::history_lost`); the document itself is always restored.
pub const EVICTED_TAIL: usize = 16;

static SERIAL: AtomicU64 = AtomicU64::new(0);

/// A fresh serial, greater than every serial issued before it.
pub fn next_serial() -> u64 {
    SERIAL.fetch_add(1, Ordering::Relaxed).wrapping_add(1)
}

/// The newest serial issued so far.
pub fn current_serial() -> u64 {
    SERIAL.load(Ordering::Relaxed)
}

/// A command on the undo or redo stack.
#[derive(Debug, Clone)]
pub struct Entry {
    pub serial: u64,
    pub command: Command,
}

impl Entry {
    /// Wrap `command` with a fresh serial, as it goes onto the undo stack.
    pub fn new(command: Command) -> Self {
        Self {
            serial: next_serial(),
            command,
        }
    }
}

impl Deref for Entry {
    type Target = Command;
    fn deref(&self) -> &Command {
        &self.command
    }
}

impl DerefMut for Entry {
    fn deref_mut(&mut self) -> &mut Command {
        &mut self.command
    }
}
