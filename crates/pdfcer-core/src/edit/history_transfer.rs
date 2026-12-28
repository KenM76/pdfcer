//! Moving an edit session, undo history included, to another process:
//! [`Revision::export_history`](crate::edit::Revision::export_history) and [`RevisionMut::import_history`](crate::edit::RevisionMut::import_history)
//! (pdfcer-gui request G184).
//!
//! The export is the session's overlay — every touched object's current
//! value, deletions, the working trailer, authored stream bytes — plus the
//! undo and redo stacks, keyed to the base revision by SHA-256. It does not
//! contain the base document: the receiver opens the same base bytes itself.
//! Stream values keep their byte spans, which index the base buffer and the
//! staging bytes the export carries, so the base must be byte-identical.
//!
//! Format: `PDFCERHIST` magic, a version, the base length and digest, then the
//! fields in [`Revision::export_history`](crate::edit::Revision::export_history)'s order (see `history_codec`).

use sha2::{Digest, Sha256};

use super::{Revision, RevisionMut};
pub use pdfcer_session::history_transfer::{HistoryError, HistoryImport};

impl Revision<'_> {
    /// **The session's unsaved edits and undo/redo history, as bytes** another
    /// process can restore with [`import_history`](RevisionMut::import_history) onto
    /// a session opened from the same base bytes.
    ///
    /// The bytes do not include the base document. They do include every
    /// value the history can restore, so content a later edit removed is
    /// still in them while it is undoable; treat them as you would the
    /// unsaved document. Commands the undo-depth bound already evicted are not
    /// history any more, but their effects are part of the exported state.
    /// Checkpoints do not travel.
    #[must_use]
    pub fn export_history(&self) -> Vec<u8> {
        pdfcer_session::history_transfer::export(
            &self.session.core,
            &Sha256::digest(self.session.core.base.bytes()),
            self.session.redacted,
            self.session.redaction_pending,
        )
    }
}

impl RevisionMut<'_> {
    /// **Restore a history from [`export_history`](Revision::export_history)**
    /// onto this session, which must be freshly opened from the same base
    /// bytes. Afterwards the session is the exporter's: same content, same
    /// unsaved state, same undo and redo steps, and the same
    /// [`has_pending_redaction`](crate::edit::EditSession::redaction) save guard.
    ///
    /// # Errors
    ///
    /// [`HistoryError`]: `SessionNotPristine` if this session has any edit or
    /// history; `BaseMismatch` if its base bytes differ from the exporter's;
    /// `UnknownCommand` across builds whose command sets differ;
    /// `NotAHistory`, `UnsupportedVersion` or `Malformed` for other bytes.
    /// Nothing changes on refusal.
    pub fn import_history(&mut self, bytes: &[u8]) -> Result<HistoryImport, HistoryError> {
        use pdfcer_session::history_transfer as ht;
        if !ht::is_pristine(
            &self.session.core,
            self.session.redacted,
            self.session.redaction_pending,
        ) {
            return Err(HistoryError::SessionNotPristine);
        }
        let digest = Sha256::digest(self.session.core.base.bytes());
        let decoded = ht::decode(&self.session.core, &digest, bytes)?;
        let (report, redacted, pending) = ht::install(&mut self.session.core, decoded);
        self.session.redacted = redacted;
        self.session.redaction_pending = pending;
        self.session.page_memo.clear();
        *self
            .session
            .text_walk_cache
            .get_mut()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        Ok(report)
    }
}
