//! The navigation clean-up of an optimize run: planning over the session
//! and committing through the existing delete verbs, folded into the run's
//! one undo entry. Definitions are in [`crate::optimize::cleanup`].

use super::{CommandKind, EditError, EditSession};
use crate::graph::ObjectGraph;
use crate::object::ObjId;
use crate::optimize::OptimizeError;
use crate::optimize::cleanup::{CleanupOptions, CleanupPlan};
use crate::optimize::verbs::cleanup_session::{self, NamedDestError};

impl EditSession {
    /// What `options` would remove, with disclosures for what was not
    /// checked appended to `notes`.
    pub(super) fn plan_cleanup(
        &self,
        options: &CleanupOptions,
        notes: &mut Vec<String>,
    ) -> CleanupPlan {
        cleanup_session::plan_cleanup(&self.core, options, notes)
    }


    /// Commit `plan`'s removals, folding each verb's entry into one undo
    /// entry. Returns the objects removed or rewritten. On a failure every
    /// clean-up already committed is undone.
    pub(super) fn apply_cleanup(
        &mut self,
        plan: &CleanupPlan,
        fold: &mut Fold,
    ) -> Result<usize, OptimizeError> {
        let mut count = 0;
        for link in &plan.links {
            let done = self.annotations_mut().delete_annotation(link.id).map(|_| 1);
            count += fold.after(self, link.id, done)?;
        }
        for bookmark in &plan.bookmarks {
            let done = self.outline_mut().delete_outline_item(bookmark.id);
            count += fold.after(self, bookmark.id, done)?;
        }
        if !plan.destinations.is_empty() {
            let catalog = self.graph().catalog_id().unwrap_or(ObjId::new(0, 0));
            let done = self.remove_named_destinations(&plan.destinations);
            count += fold.after(self, catalog, done)?;
        }
        Ok(count)
    }

    /// Delete `names` from both §12.3.2.3 namespaces as one command.
    fn remove_named_destinations(&mut self, names: &[Vec<u8>]) -> Result<usize, EditError> {
        cleanup_session::remove_named_destinations(self, names).map_err(|e| match e {
            NamedDestError::NotADictionary { id, key } => EditError::NotADictionary { id, key },
            NamedDestError::NameTreeUnsupported => EditError::NameTreeUnsupported,
        })
    }
}

/// Folds each committed clean-up or optimize command into the run's first,
/// counting only commands that actually committed.
pub(super) struct Fold {
    kind: CommandKind,
    started: bool,
    /// The top undo serial last seen; a different one is a new commit.
    mark: Option<u64>,
}

impl Fold {
    /// Start folding: remembers the undo entry on top now, so `finish`
    /// folds only what this run committed.
    pub(super) fn new(session: &EditSession, kind: CommandKind) -> Self {
        Self {
            kind,
            started: false,
            mark: session.core.undo.last().map(|e| e.serial),
        }
    }

    /// Fold what the verb that returned `result` committed; on its failure,
    /// undo the run so far and report `id`.
    fn after<T>(
        &mut self,
        session: &mut EditSession,
        id: ObjId,
        result: Result<T, EditError>,
    ) -> Result<T, OptimizeError> {
        match result {
            Ok(value) => {
                self.absorb(session);
                Ok(value)
            }
            Err(error) => {
                self.roll_back(session);
                Err(OptimizeError::CleanupFailed {
                    id,
                    reason: error.to_string(),
                })
            }
        }
    }

    /// Fold the newest undo entry into the run's, if it is new.
    pub(super) fn absorb(&mut self, session: &mut EditSession) {
        let top = session.core.undo.last().map(|e| e.serial);
        if top.is_none() || top == self.mark {
            return;
        }
        let folded = if self.started {
            session.coalesce_last(2, self.kind)
        } else {
            session.coalesce_last(1, self.kind)
        };
        self.started |= folded;
        self.mark = session.core.undo.last().map(|e| e.serial);
    }

    /// Fold the last commit and label the run's entry with `count`.
    pub(super) fn finish(&mut self, session: &mut EditSession, count: usize) {
        self.absorb(session);
        if self.started
            && let Some(last) = session.core.undo.last_mut()
        {
            last.command.kind = CommandKind::Optimize { count };
        }
    }

    /// Undo the run's entry, if one was committed.
    pub(super) fn roll_back(&mut self, session: &mut EditSession) {
        self.absorb(session);
        if self.started {
            session.undo();
            self.started = false;
        }
    }
}
