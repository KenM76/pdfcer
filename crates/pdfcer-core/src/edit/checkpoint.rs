//! Abandoning a gesture of several verbs: [`EditSession::checkpoint`] and
//! [`EditSession::rollback`], delegating to [`pdfcer_session::checkpoint`].

use super::EditSession;
use pdfcer_session::checkpoint as cp;
pub use pdfcer_session::checkpoint::{Checkpoint, CheckpointError, Rollback};
pub(super) use pdfcer_session::history::Entry;

impl EditSession {
    /// Record the history as it is now, so a gesture of several verbs that
    /// fails part-way can be abandoned with [`Self::rollback`].
    ///
    /// ```
    /// # use pdfcer_core::edit::EditSession;
    /// # fn gesture(session: &mut EditSession, step: impl Fn(&mut EditSession) -> Result<(), String>) {
    /// let before = session.checkpoint();
    /// if step(session).and_then(|()| step(session)).is_err() {
    ///     session.rollback(before).expect("nothing else touched the history");
    /// }
    /// # }
    /// ```
    pub fn checkpoint(&self) -> Checkpoint {
        cp::checkpoint(&self.core)
    }

    /// Return the document, the undo stack and the redo stack to exactly
    /// what they were at `checkpoint`.
    ///
    /// The commands pushed since are undone **without** going onto the redo
    /// stack, so Redo cannot re-apply part of an abandoned gesture, and the
    /// redo stack the first of those commands cleared comes back. Commands
    /// the gesture folded with [`Self::coalesce_last`] are undone as one.
    ///
    /// # Errors
    ///
    /// Refused, with nothing changed, when the checkpoint belongs to another
    /// session ([`CheckpointError::ForeignSession`]), when history from
    /// before it was undone or folded ([`CheckpointError::HistoryChanged`]),
    /// or when the gesture pushed more commands than the undo-depth bound
    /// keeps ([`CheckpointError::GestureEvicted`]).
    pub fn rollback(&mut self, checkpoint: Checkpoint) -> Result<Rollback, CheckpointError> {
        cp::rollback(self, checkpoint)
    }

    /// How many commands were pushed after `checkpoint`; see
    /// [`cp::pushed_since`].
    pub(super) fn pushed_since(&self, checkpoint: &Checkpoint) -> usize {
        cp::pushed_since(&self.core, checkpoint)
    }

    /// Undo a failed verb's partial work; see [`cp::abandon`].
    pub(super) fn abandon(&mut self, checkpoint: Checkpoint) {
        cp::abandon(self, checkpoint);
    }
}
