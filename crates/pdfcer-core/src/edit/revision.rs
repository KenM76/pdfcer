//! The revision handles of an [`EditSession`]: `session.revision()` reads
//! where the session stands against its base revision (history kinds, the
//! dirty set, checkpoints, snapshots, page slots, Info fields) and
//! `session.revision_mut()` moves it (rollback, history import).
//!
//! The verbs sit beside the code they read, in `history.rs`, `save.rs`,
//! `checkpoint.rs`, `history_transfer.rs`, `snapshot.rs` and `read.rs`.

#[allow(clippy::wildcard_imports)] // the forwarders repeat the session verbs' signatures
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

impl EditSession {
    /// Deprecated: use `session.revision().undo_kind(..)`.
    #[must_use]
    #[deprecated(
        since = "0.202.0",
        note = "use session.revision().undo_kind(..); forwarder: gui"
    )]
    pub fn undo_kind(&self) -> Option<CommandKind> {
        self.revision().undo_kind()
    }

    /// Deprecated: use `session.revision().redo_kind(..)`.
    #[must_use]
    #[deprecated(
        since = "0.202.0",
        note = "use session.revision().redo_kind(..); forwarder: gui"
    )]
    pub fn redo_kind(&self) -> Option<CommandKind> {
        self.revision().redo_kind()
    }

    /// Deprecated: use `session.revision().undo_kinds(..)`.
    #[deprecated(
        since = "0.202.0",
        note = "use session.revision().undo_kinds(..); forwarder: gui"
    )]
    pub fn undo_kinds(&self) -> impl ExactSizeIterator<Item = CommandKind> + '_ {
        self.revision().undo_kinds()
    }

    /// Deprecated: use `session.revision().redo_kinds(..)`.
    #[deprecated(
        since = "0.202.0",
        note = "use session.revision().redo_kinds(..); forwarder: gui"
    )]
    pub fn redo_kinds(&self) -> impl ExactSizeIterator<Item = CommandKind> + '_ {
        self.revision().redo_kinds()
    }

    /// Deprecated: use `session.revision().redo_depth(..)`.
    #[must_use]
    #[deprecated(
        since = "0.202.0",
        note = "use session.revision().redo_depth(..); forwarder: gui"
    )]
    pub fn redo_depth(&self) -> usize {
        self.revision().redo_depth()
    }

    /// Deprecated: use `session.revision().dirty_set(..)`.
    #[must_use]
    #[deprecated(
        since = "0.202.0",
        note = "use session.revision().dirty_set(..); forwarder: engine"
    )]
    pub fn dirty_set(&self) -> DirtySet {
        self.revision().dirty_set()
    }

    /// Deprecated: use `session.revision().to_full_bytes_decomposing_containers(..)`.
    #[deprecated(
        since = "0.202.0",
        note = "use session.revision().to_full_bytes_decomposing_containers(..); forwarder: gui"
    )]
    pub fn to_full_bytes_decomposing_containers(
        &self,
        options: &SaveOptions,
    ) -> Result<(Vec<u8>, SaveReport, ContainerDecomposition), WriteError> {
        self.revision()
            .to_full_bytes_decomposing_containers(options)
    }

    /// Deprecated: use `session.revision().checkpoint(..)`.
    #[deprecated(
        since = "0.202.0",
        note = "use session.revision().checkpoint(..); forwarder: engine"
    )]
    pub fn checkpoint(&self) -> Checkpoint {
        self.revision().checkpoint()
    }

    /// Deprecated: use `session.revision().export_history(..)`.
    #[must_use]
    #[deprecated(
        since = "0.202.0",
        note = "use session.revision().export_history(..); forwarder: gui"
    )]
    pub fn export_history(&self) -> Vec<u8> {
        self.revision().export_history()
    }

    /// Deprecated: use `session.revision().snapshot(..)`.
    #[must_use]
    #[deprecated(
        since = "0.202.0",
        note = "use session.revision().snapshot(..); forwarder: engine"
    )]
    pub fn snapshot(&self) -> EditSession {
        self.revision().snapshot()
    }

    /// Deprecated: use `session.revision().info_bytes(..)`.
    #[must_use]
    #[deprecated(
        since = "0.202.0",
        note = "use session.revision().info_bytes(..); forwarder: engine"
    )]
    pub fn info_bytes(&self, field: InfoField) -> Option<Vec<u8>> {
        self.revision().info_bytes(field)
    }

    /// Deprecated: use `session.revision().info_text(..)`.
    #[must_use]
    #[deprecated(
        since = "0.202.0",
        note = "use session.revision().info_text(..); forwarder: gui"
    )]
    pub fn info_text(&self, field: InfoField) -> Option<InfoText> {
        self.revision().info_text(field)
    }

    /// Deprecated: use `session.revision().page_slots(..)`.
    #[deprecated(
        since = "0.202.0",
        note = "use session.revision().page_slots(..); forwarder: gui"
    )]
    pub fn page_slots(&self) -> Result<Vec<page_tree::PageSlot>, PageTreeError> {
        self.revision().page_slots()
    }

    /// Deprecated: use `session.revision_mut().rollback(..)`.
    #[deprecated(
        since = "0.202.0",
        note = "use session.revision_mut().rollback(..); forwarder: engine"
    )]
    pub fn rollback(&mut self, checkpoint: Checkpoint) -> Result<Rollback, CheckpointError> {
        self.revision_mut().rollback(checkpoint)
    }

    /// Deprecated: use `session.revision_mut().import_history(..)`.
    #[deprecated(
        since = "0.202.0",
        note = "use session.revision_mut().import_history(..); forwarder: gui"
    )]
    pub fn import_history(&mut self, bytes: &[u8]) -> Result<HistoryImport, HistoryError> {
        self.revision_mut().import_history(bytes)
    }
}
