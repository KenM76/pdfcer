//! A batch verb: one step per target, folded into a single undo entry or
//! abandoned whole.

use crate::apply::{MAX_UNDO_DEPTH, SessionHost};
use crate::checkpoint::{abandon, checkpoint, pushed_since};
use crate::fold;
use crate::kind::CommandKind;

/// Why [`all_or_nothing`] stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BatchRefusal<E> {
    /// More targets than one undo entry can fold ([`MAX_UNDO_DEPTH`]);
    /// refused before any step ran.
    TooLarge {
        /// How many targets were given.
        targets: usize,
        /// The most one batch may hold.
        limit: usize,
    },
    /// A step refused; everything the earlier steps did is undone.
    Step(E),
}

/// Run `step` once per target as one undo entry labelled `kind`, or not at
/// all: on the first refusal everything the steps did is undone and that
/// refusal returned. A step returning `Ok(None)` contributes no result.
///
/// # Errors
///
/// [`BatchRefusal::TooLarge`] before anything runs, else the first step's
/// refusal.
pub fn all_or_nothing<H, T, R, E>(
    host: &mut H,
    targets: &[T],
    kind: CommandKind,
    mut step: impl FnMut(&mut H, &T) -> Result<Option<R>, E>,
) -> Result<Vec<R>, BatchRefusal<E>>
where
    H: SessionHost + ?Sized,
{
    if targets.len() > MAX_UNDO_DEPTH {
        return Err(BatchRefusal::TooLarge {
            targets: targets.len(),
            limit: MAX_UNDO_DEPTH,
        });
    }
    let before = checkpoint(host.core());
    let mut done = Vec::with_capacity(targets.len());
    for target in targets {
        match step(host, target) {
            Ok(Some(r)) => done.push(r),
            Ok(None) => {}
            Err(e) => {
                abandon(host, before);
                return Err(BatchRefusal::Step(e));
            }
        }
    }
    let pushed = pushed_since(host.core(), &before);
    let _ = fold::coalesce(host, pushed, kind);
    Ok(done)
}
