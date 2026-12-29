//! The history handles of an [`EditSession`]: `session.history()` asks about
//! undo/redo and unsaved state, `session.history_mut()` undoes, redoes and
//! folds commands; plus the command-commit path.

use super::*;

/// History queries of an [`EditSession`] that leave it unchanged; from
/// [`EditSession::history`].
#[derive(Debug, Clone, Copy)]
pub struct History<'a> {
    pub(super) session: &'a EditSession,
}

/// History edits of an [`EditSession`]: undo, redo and command folding; from
/// [`EditSession::history_mut`].
#[derive(Debug)]
pub struct HistoryMut<'a> {
    pub(super) session: &'a mut EditSession,
}

impl EditSession {
    /// The history queries of this session.
    pub const fn history(&self) -> History<'_> {
        History { session: self }
    }

    /// Undo, redo and command folding on this session.
    pub const fn history_mut(&mut self) -> HistoryMut<'_> {
        HistoryMut { session: self }
    }
}

impl History<'_> {
    /// Whether anything currently differs from the base revision.
    ///
    /// Asks the same question [`Revision::dirty_set`](crate::edit::Revision::dirty_set) does, so a
    /// "unsaved changes" indicator can never disagree with what a save
    /// would actually write. In particular an edit-then-undo reports
    /// `false`.
    #[must_use]
    pub fn is_modified(&self) -> bool {
        !self.session.revision().dirty_set().is_empty()
    }

    /// Whether there is a command to undo.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.session.core.undo.is_empty()
    }

    /// Whether there is a command to redo.
    #[must_use]
    pub fn can_redo(&self) -> bool {
        !self.session.core.redo.is_empty()
    }

    /// How many commands are currently undoable (bounded by
    /// [`MAX_UNDO_DEPTH`](pdfcer_session::apply::MAX_UNDO_DEPTH)).
    #[must_use]
    pub fn undo_depth(&self) -> usize {
        self.session.core.undo.len()
    }

    /// Whether the unsaved edits include a **structural** change — a page
    /// added, removed, or moved.
    ///
    /// Computed from the page tree rather than from the command history,
    /// for the same reason [`Revision::dirty_set`](crate::edit::Revision::dirty_set) is: an edit that
    /// has been undone is not a change, and asking history would say it
    /// was.
    #[must_use]
    pub fn changes_structure(&self) -> bool {
        pdfcer_session::save::changes_structure(&self.session.core)
    }
}

impl HistoryMut<'_> {
    /// Undo the most recent command, returning what was undone.
    ///
    /// Restores each write's recorded `before` value; a `None` before
    /// means the entry is removed from the overlay, which either
    /// restores read-through to the base or — for a created object —
    /// makes it not exist again. The loop is [`pdfcer_session::apply::undo`].
    pub fn undo(&mut self) -> Option<CommandKind> {
        apply::undo(self.session)
    }

    /// Redo the most recently undone command, returning what was redone.
    pub fn redo(&mut self) -> Option<CommandKind> {
        apply::redo(self.session)
    }

    /// Fold the last `count` committed commands into **one undo entry**
    /// (`Pass 168.0`).
    ///
    /// # Why this exists, and why it is a primitive rather than a special case
    ///
    /// **One operator gesture is one undo entry** (`R179`/`R49`), and a verb
    /// offered on an N-target selection acts on the whole selection (`R168`).
    /// Those two together mean a multi-target verb must produce ONE command —
    /// which is easy when the verb builds its own writes, and hard when it
    /// has to delegate to a per-target verb that commits for itself.
    ///
    /// [`annotations_mut().delete_annotation`](crate::edit::EditSession::annotations_mut) is exactly that shape: it routes a ce
    /// dimension to [`crate::edit::DimensionsMut::delete_dimension`] and a redaction mark to
    /// `delete_redaction_mark`, each of which commits. Reimplementing all
    /// three cascades inside a multi-delete would be a second copy of the
    /// most intricate deletion logic in the crate — the kind of duplication
    /// that ends with one copy missing a guard and no test failing.
    ///
    /// So instead: call the per-target verb N times, then fold.
    ///
    /// # THE COLLAPSE IS NOT OPTIONAL, and it is why this is not a
    /// # three-line concatenation
    ///
    /// [`Self::undo`] walks a command's `objects` **forward**, applying each
    /// `before`. That is correct only while an object appears **at most once**
    /// in one command — which is the same fact recorded elsewhere in this file
    /// as *"two whole-dictionary writes to one object in one command do not
    /// compose"*.
    ///
    /// A naive concatenation of N commands breaks it immediately: two
    /// deletions on one page both rewrite that page's `/Annots`, so the page
    /// object appears twice. The second write's `before` is the first write's
    /// `after`, so undoing forward would restore the ORIGINAL and then
    /// re-apply the INTERMEDIATE — leaving the document with one annotation
    /// still missing and no further undo to reach it.
    ///
    /// So a repeated object is collapsed to a single write taking the
    /// **earliest `before`** and the **latest `after`**, which is exactly the
    /// state the whole group started and ended in. Removals collapse the same
    /// way (`was_deleted` from the first sighting, `is_deleted` from the
    /// last), and so does the trailer.
    ///
    /// # Order is preserved for everything else
    ///
    /// Objects keep their first-sighting order. Nothing in `undo`/`redo`
    /// depends on it — every write is independent once duplicates are gone —
    /// but a stable order makes a command diffable and a test reproducible.
    ///
    /// # Refuses to fold what is not there
    ///
    /// Returns `false` and folds **nothing** when the undo stack holds fewer
    /// than `count` commands. That is not defensive noise: `MAX_UNDO_DEPTH`
    /// trims the stack from the front, so a gesture with more targets than
    /// the whole history can hold would otherwise fold a *neighbour's*
    /// command into itself and make an unrelated earlier edit un-undoable.
    /// A caller that gets `false` has already applied every change; only the
    /// grouping failed, and the correct response is to say so rather than to
    /// retry.
    ///
    /// `count == 0` and `count == 1` are no-ops that return `true`: zero
    /// targets is a legitimate empty selection, and one target is already one
    /// entry.
    ///
    /// # What an EXTERNAL caller must know
    ///
    /// - `count` counts commands **this session** just pushed, most recent
    ///   first. Passing a number larger than the gesture folds an unrelated
    ///   earlier edit into it — the `false` return guards only the case where
    ///   the stack is *shorter* than `count`, not the case where the caller
    ///   miscounts its own calls.
    /// - **Check the return.** `false` means every change was applied and only
    ///   the grouping failed. The correct response is to disclose that the
    ///   gesture will take more than one undo, not to retry and not to ignore
    ///   it.
    /// - Fold **immediately** after the verbs, before anything else can push a
    ///   command. There is no handle identifying which commands are yours.
    pub fn coalesce_last(&mut self, count: usize, kind: CommandKind) -> bool {
        fold::coalesce(self.session, count, kind)
    }
}

/// [`HistoryMut::coalesce_last`](crate::edit::HistoryMut::coalesce_last) without the undo-group check.
pub(super) fn coalesce_top(session: &mut EditSession, count: usize, kind: CommandKind) -> bool {
    fold::coalesce_top(&mut session.core.undo, count, kind)
}

/// Apply a command, push it on the undo stack, and invalidate redo.
///
/// Clearing the redo stack on a new edit is standard editor
/// behaviour (§11.1 states it for completeness rather than because
/// it is subtle): the redone future no longer exists once history
/// diverges.
/// Move the last commit's structure-tree notes into `into`.
pub(super) fn take_structure_notes(session: &mut EditSession, into: &mut Vec<String>) {
    into.append(&mut session.structure_notes);
}

impl<'a> Revision<'a> {
    /// What [`HistoryMut::undo`](crate::edit::HistoryMut::undo) would undo, without doing it — for a
    /// front end that labels its Undo control with the operation name.
    #[must_use]
    pub fn undo_kind(&self) -> Option<CommandKind> {
        self.session.core.undo.last().map(|c| c.kind)
    }
    /// What [`HistoryMut::redo`](crate::edit::HistoryMut::redo) would redo, without doing it.
    #[must_use]
    pub fn redo_kind(&self) -> Option<CommandKind> {
        self.session.core.redo.last().map(|c| c.kind)
    }
    /// Every undoable command, newest first: the first item is what
    /// [`HistoryMut::undo`](crate::edit::HistoryMut::undo) undoes next, the `n`th is reached by `n` undos.
    /// Its length is [`History::undo_depth`](crate::edit::History::undo_depth).
    ///
    /// ```
    /// # use pdfcer_core::edit::{CommandKind, EditSession};
    /// # fn history(session: &EditSession) {
    /// let steps: Vec<CommandKind> = session.revision().undo_kinds().collect();
    /// assert_eq!(steps.first().copied(), session.revision().undo_kind());
    /// # }
    /// ```
    pub fn undo_kinds(self) -> impl ExactSizeIterator<Item = CommandKind> + 'a {
        self.session.core.undo.iter().rev().map(|c| c.kind)
    }
    /// Every redoable command, newest first, as [`Revision::undo_kinds`](crate::edit::Revision::undo_kinds)
    /// is for undo. Its length is [`Revision::redo_depth`](crate::edit::Revision::redo_depth); any new edit
    /// empties it.
    pub fn redo_kinds(self) -> impl ExactSizeIterator<Item = CommandKind> + 'a {
        self.session.core.redo.iter().rev().map(|c| c.kind)
    }
    /// How many undone commands can be redone.
    #[must_use]
    pub fn redo_depth(&self) -> usize {
        self.session.core.redo.len()
    }
}

impl RevisionMut<'_> {
    /// Record `command` on the undo stack and apply it to the overlay.
    pub(super) fn commit(&mut self, command: Command) {
        apply::commit(self.session, command);
    }
}
