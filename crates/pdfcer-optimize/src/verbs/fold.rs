//! Folds the commands an optimize run commits into one undo entry.

use pdfcer_model::object::ObjId;
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::fold::coalesce;
use pdfcer_session::kind::CommandKind;

use crate::OptimizeError;

/// Folds each committed clean-up or optimize command into the run's first,
/// counting only commands that actually committed.
pub struct Fold {
    kind: CommandKind,
    started: bool,
    /// The top undo serial last seen; a different one is a new commit.
    mark: Option<u64>,
}

impl Fold {
    /// Start folding: remembers the undo entry on top now, so `finish`
    /// folds only what this run committed.
    pub fn new<H: SessionHost + ?Sized>(host: &H, kind: CommandKind) -> Self {
        Self {
            kind,
            started: false,
            mark: host.core().undo.last().map(|e| e.serial),
        }
    }

    /// Fold what the verb that returned `result` committed; on its failure,
    /// undo the run so far and report `id`.
    pub fn after<H: SessionHost + ?Sized, T, E: std::fmt::Display>(
        &mut self,
        host: &mut H,
        id: ObjId,
        result: Result<T, E>,
    ) -> Result<T, OptimizeError> {
        match result {
            Ok(value) => {
                self.absorb(host);
                Ok(value)
            }
            Err(error) => {
                self.roll_back(host);
                Err(OptimizeError::CleanupFailed {
                    id,
                    reason: error.to_string(),
                })
            }
        }
    }

    /// Fold the newest undo entry into the run's, if it is new.
    pub fn absorb<H: SessionHost + ?Sized>(&mut self, host: &mut H) {
        let top = host.core().undo.last().map(|e| e.serial);
        if top.is_none() || top == self.mark {
            return;
        }
        let folded = if self.started {
            coalesce(host, 2, self.kind)
        } else {
            coalesce(host, 1, self.kind)
        };
        self.started |= folded;
        self.mark = host.core().undo.last().map(|e| e.serial);
    }

    /// Fold the last commit and label the run's entry with `count`.
    pub fn finish<H: SessionHost + ?Sized>(&mut self, host: &mut H, count: usize) {
        self.absorb(host);
        if self.started
            && let Some(last) = host.core_mut().undo.last_mut()
        {
            last.command.kind = CommandKind::Optimize { count };
        }
    }

    /// Undo the run's entry, if one was committed.
    pub fn roll_back<H: SessionHost + ?Sized>(&mut self, host: &mut H) {
        self.absorb(host);
        if self.started {
            apply::undo(host);
            self.started = false;
        }
    }
}
