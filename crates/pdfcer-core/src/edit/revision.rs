//! The revision handles of an [`EditSession`]: `session.revision()` reads
//! where the session stands against its base revision (history kinds, the
//! dirty set, checkpoints, snapshots, page slots, Info fields) and
//! `session.revision_mut()` moves it (rollback, history import).
//!
//! The verbs sit beside the code they read, in `history.rs`, `save.rs`,
//! `checkpoint.rs`, `history_transfer.rs`, `snapshot.rs` and `read.rs`.

use super::*;

/// Read access to the revision state of an [`EditSession`]; a `Copy` borrow
/// from [`EditSession::revision`].
#[derive(Debug, Clone, Copy)]
pub struct Revision<'a> {
    pub(super) session: &'a EditSession,
}

/// Revision-moving verbs of an [`EditSession`]; from
/// [`EditSession::revision_mut`].
#[derive(Debug)]
pub struct RevisionMut<'a> {
    pub(super) session: &'a mut EditSession,
}

impl EditSession {
    /// The revision queries of this session.
    pub const fn revision(&self) -> Revision<'_> {
        Revision { session: self }
    }

    /// The revision-moving verbs of this session.
    pub const fn revision_mut(&mut self) -> RevisionMut<'_> {
        RevisionMut { session: self }
    }
}

