//! Abandoning a gesture of several verbs: [`Revision::checkpoint`](crate::edit::Revision::checkpoint) and
//! [`RevisionMut::rollback`], delegating to [`pdfcer_session::checkpoint`].

use super::{Revision, RevisionMut};
use pdfcer_session::checkpoint as cp;
pub use pdfcer_session::checkpoint::{Checkpoint, CheckpointError, Rollback};
pub(super) use pdfcer_session::history::Entry;

impl Revision<'_> {
    /// Record the history as it is now, so a gesture of several verbs that
    /// fails part-way can be abandoned with [`RevisionMut::rollback`].
    ///
    /// ```
    /// # use pdfcer_core::edit::EditSession;
    /// # fn gesture(session: &mut EditSession, step: impl Fn(&mut EditSession) -> Result<(), String>) {
    /// let before = session.revision().checkpoint();
    /// if step(session).and_then(|()| step(session)).is_err() {
    ///     session.revision_mut().rollback(before).expect("nothing else touched the history");
    /// }
    /// # }
    /// ```
    pub fn checkpoint(&self) -> Checkpoint {
        cp::checkpoint(&self.session.core)
    }
}

impl RevisionMut<'_> {
    /// Return the document, the undo stack and the redo stack to exactly
    /// what they were at `checkpoint`.
    ///
    /// The commands pushed since are undone **without** going onto the redo
    /// stack, so Redo cannot re-apply part of an abandoned gesture, and the
    /// redo stack the first of those commands cleared comes back. Commands
    /// the gesture folded with [`HistoryMut::coalesce_last`](crate::edit::HistoryMut::coalesce_last) are undone as one.
    ///
    /// # Errors
    ///
    /// Refused, with nothing changed, when the checkpoint belongs to another
    /// session ([`CheckpointError::ForeignSession`]), when history from
    /// before it was undone or folded ([`CheckpointError::HistoryChanged`]),
    /// or when the gesture pushed more commands than the undo-depth bound
    /// keeps ([`CheckpointError::GestureEvicted`]).
    pub fn rollback(&mut self, checkpoint: Checkpoint) -> Result<Rollback, CheckpointError> {
        cp::rollback(self.session, checkpoint)
    }
}
