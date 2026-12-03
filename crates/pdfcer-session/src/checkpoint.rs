//! Abandoning a gesture of several verbs: [`checkpoint`] and [`rollback`].
//!
//! Every command on the undo and redo stacks carries a serial drawn from one
//! process-wide counter, so a checkpoint finds its place in the history by
//! identity rather than by depth. Depth alone cannot tell a command pushed
//! after the checkpoint from one the depth bound evicted, nor notice a fold
//! or an undo that crossed it.

use std::collections::VecDeque;

use crate::apply::{self, SessionHost};
use crate::history::{EVICTED_TAIL, Entry, current_serial};
use crate::session::SessionCore;

/// The session's history at one moment, for [`rollback`].
///
/// Holds a copy of the redo stack, so it costs what that stack costs. It
/// belongs to the session that took it.
#[derive(Debug, Clone)]
#[must_use = "a checkpoint does nothing until it is passed to rollback"]
pub struct Checkpoint {
    session: u64,
    top: Option<u64>,
    mark: u64,
    depth: usize,
    evictions: u64,
    redo: Vec<Entry>,
}

/// What [`rollback`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct Rollback {
    /// Commands undone: those pushed since the checkpoint, after any folding.
    pub undone: usize,
    /// Commands from before the checkpoint that the undo-depth bound
    /// evicted during the gesture and could not be put back. The document
    /// is restored regardless; only that much of the oldest undo history is
    /// gone. Zero unless the gesture ran at full depth for more than
    /// sixteen commands.
    pub history_lost: usize,
}

/// Why [`rollback`] refused. A refusal changes nothing.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum CheckpointError {
    /// The checkpoint was taken on another session.
    #[error("the checkpoint was taken on another edit session")]
    ForeignSession,
    /// The history below the checkpoint changed after it was taken: a
    /// command from before it was undone, redone over, or folded together
    /// with a later one.
    #[error(
        "the edit history before the checkpoint changed after it was taken \
         (an undo, redo or fold crossed it), so it cannot be restored"
    )]
    HistoryChanged,
    /// More commands were pushed after the checkpoint than the undo-depth
    /// bound holds, so the oldest of them can no longer be undone.
    #[error(
        "{evicted} command(s) pushed after the checkpoint were evicted by the \
         undo-depth bound and can no longer be undone"
    )]
    GestureEvicted {
        /// How many post-checkpoint commands were evicted.
        evicted: usize,
    },
}

/// Record the history as it is now, so a gesture of several verbs that
/// fails part-way can be abandoned with [`rollback`].
pub fn checkpoint(core: &SessionCore) -> Checkpoint {
    Checkpoint {
        session: core.session_serial,
        top: core.undo.last().map(|e| e.serial),
        mark: current_serial(),
        depth: core.undo.len(),
        evictions: core.evictions,
        redo: core.redo.clone(),
    }
}

/// Return the document, the undo stack and the redo stack to exactly what
/// they were at `checkpoint`.
///
/// The commands pushed since are undone **without** going onto the redo
/// stack, so Redo cannot re-apply part of an abandoned gesture, and the redo
/// stack the first of those commands cleared comes back. A folded group is
/// undone as one.
///
/// # Errors
///
/// Refused, with nothing changed, when the checkpoint belongs to another
/// session ([`CheckpointError::ForeignSession`]), when history from before
/// it was undone or folded ([`CheckpointError::HistoryChanged`]), or when
/// the gesture pushed more commands than the undo-depth bound keeps
/// ([`CheckpointError::GestureEvicted`]).
pub fn rollback<H: SessionHost + ?Sized>(
    host: &mut H,
    checkpoint: Checkpoint,
) -> Result<Rollback, CheckpointError> {
    let core = host.core();
    if checkpoint.session != core.session_serial {
        return Err(CheckpointError::ForeignSession);
    }
    let evicted =
        usize::try_from(core.evictions.saturating_sub(checkpoint.evictions)).unwrap_or(usize::MAX);
    if evicted > checkpoint.depth {
        return Err(CheckpointError::GestureEvicted {
            evicted: evicted.saturating_sub(checkpoint.depth),
        });
    }
    let newer = pushed_since(core, &checkpoint);
    let below = core.undo.len().saturating_sub(newer);
    let top_now = below
        .checked_sub(1)
        .and_then(|i| core.undo.get(i))
        .map(|e| e.serial);
    let expected = if evicted >= checkpoint.depth {
        None
    } else {
        checkpoint.top
    };
    if top_now != expected {
        return Err(CheckpointError::HistoryChanged);
    }
    for _ in 0..newer {
        apply::revert_last(host);
    }
    let core = host.core_mut();
    core.redo = checkpoint.redo;
    let restored = restore_evicted(core, evicted);
    Ok(Rollback {
        undone: newer,
        history_lost: evicted.saturating_sub(restored),
    })
}

/// How many commands on the undo stack were pushed after `checkpoint`.
#[must_use]
pub fn pushed_since(core: &SessionCore, checkpoint: &Checkpoint) -> usize {
    core.undo
        .iter()
        .rev()
        .take_while(|e| e.serial > checkpoint.mark)
        .count()
}

/// Undo a verb's own partial work after it failed. When [`rollback`]
/// refuses (a gesture of more than [`apply::MAX_UNDO_DEPTH`] commands),
/// everything still undoable from the gesture is reverted instead.
pub fn abandon<H: SessionHost + ?Sized>(host: &mut H, checkpoint: Checkpoint) {
    if let Err(err) = rollback(host, checkpoint.clone()) {
        debug_assert!(
            matches!(err, CheckpointError::GestureEvicted { .. }),
            "a verb's own rollback refused: {err}"
        );
        for _ in 0..pushed_since(host.core(), &checkpoint) {
            apply::revert_last(host);
        }
        host.core_mut().redo = checkpoint.redo;
    }
}

/// Record a command the depth bound dropped from the bottom of the undo
/// stack, keeping the newest [`EVICTED_TAIL`] for [`rollback`].
pub fn note_eviction(core: &mut SessionCore, entry: Entry) {
    core.evictions = core.evictions.saturating_add(1);
    core.evicted_tail.push_back(entry);
    if core.evicted_tail.len() > EVICTED_TAIL {
        core.evicted_tail.pop_front();
    }
}

/// Put back up to `count` of the most recently evicted commands at the
/// bottom of the undo stack, oldest first; returns how many.
fn restore_evicted(core: &mut SessionCore, count: usize) -> usize {
    let k = count.min(core.evicted_tail.len());
    let back: VecDeque<Entry> = core
        .evicted_tail
        .split_off(core.evicted_tail.len().saturating_sub(k));
    core.evictions = core
        .evictions
        .saturating_sub(u64::try_from(k).unwrap_or(u64::MAX));
    let rest = std::mem::take(&mut core.undo);
    core.undo = back.into_iter().chain(rest).collect();
    k
}
