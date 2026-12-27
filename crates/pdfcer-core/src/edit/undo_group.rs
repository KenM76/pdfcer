//! Running several verbs as one undo entry, folded as each command commits.
//!
//! Folding after the fact (`coalesce_last`) counts entries off the stack, so
//! it cannot tell this gesture's commands from the oldest history once the
//! depth bound starts evicting. Folding inside `commit`, before the bound is
//! applied, keeps the gesture at one entry throughout: a gesture of any
//! length evicts at most one old entry, the same as a single verb.

use super::checkpoint::Entry;
use super::{CommandKind, EditSession};

/// The gesture in progress: commands with a serial above `mark` are its own.
#[derive(Debug, Clone, Copy)]
pub(super) struct Group {
    mark: u64,
    kind: CommandKind,
}

/// Run `f`, folding every command it commits into ONE undo entry labelled
/// `kind`. Nothing committed leaves the stack unchanged. A nested call
/// joins the outer group.
pub(crate) fn grouped<R>(
    session: &mut EditSession,
    kind: CommandKind,
    f: impl FnOnce(&mut EditSession) -> R,
) -> R {
    if session.undo_group.is_some() {
        return f(session);
    }
    let mark = session.core.undo.last().map_or(0, |e: &Entry| e.serial);
    session.undo_group = Some(Group { mark, kind });
    let out = f(session);
    session.undo_group = None;
    out
}

/// The serial of the newest undo entry, 0 when there is none. Serials
/// only grow, so a change across a call means it committed something.
pub(crate) fn undo_top_serial(session: &EditSession) -> u64 {
    session.core.undo.last().map_or(0, |e: &Entry| e.serial)
}

/// Called by `commit` right after a push: merge the new top entry into
/// the group's entry beneath it, or relabel it when it is the first.
pub(super) fn fold_into_group(session: &mut EditSession) {
    let Some(Group { mark, kind }) = session.undo_group else {
        return;
    };
    let own = session
        .core
        .undo
        .iter()
        .rev()
        .take_while(|e| e.serial > mark)
        .count();
    let _ = crate::edit::history::coalesce_top(session, own, kind);
}

/// Inside a group every command is already folded into one entry, so a
/// verb's own fold must not run: it counts entries off the stack and
/// would merge older history into the group.
pub(super) fn in_undo_group(session: &EditSession) -> bool {
    session.undo_group.is_some()
}
