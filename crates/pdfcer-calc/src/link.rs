//! Joins the compiled versions into one program: skips blocks that do
//! nothing, drops what is then unreachable, and numbers the rest so every
//! jump goes to a higher number.

use crate::code::{Block, TEMP, Term, targets};
use crate::specialise::Spec;

fn at<T: Copy>(list: &[T], i: u32) -> Option<T> {
    usize::try_from(i).ok().and_then(|i| list.get(i)).copied()
}

/// Where each block's lanes end up after skipping blocks that only jump.
/// A jump always leads to a later source block, so going through the blocks
/// from the last source block back resolves every chain in one pass.
fn skips(blocks: &[Block], by_origin: &[u32]) -> Vec<u32> {
    let mut to: Vec<u32> = (0u32..).take(blocks.len()).collect();
    // The entry block keeps its place: evaluation starts at block 0.
    for &v in by_origin.iter().rev().filter(|&&v| v != 0) {
        let block = usize::try_from(v).ok().and_then(|i| blocks.get(i));
        if let Some(Block {
            insts,
            term: Term::Jump(t),
            ..
        }) = block
            && insts.is_empty()
            && let Some(end) = at(&to, *t)
            && let Some(slot) = usize::try_from(v).ok().and_then(|i| to.get_mut(i))
        {
            *slot = end;
        }
    }
    to
}

/// Which blocks the entry block leads to.
fn reachable(blocks: &[Block]) -> Vec<bool> {
    let mut reached = vec![false; blocks.len()];
    let mut todo = vec![0];
    while let Some(v) = todo.pop() {
        let Some(seen) = usize::try_from(v).ok().and_then(|i| reached.get_mut(i)) else {
            continue;
        };
        if !std::mem::replace(seen, true)
            && let Some(block) = usize::try_from(v).ok().and_then(|i| blocks.get(i))
        {
            todo.extend(targets(block.term).into_iter().flatten());
        }
    }
    reached
}

/// The linked blocks (entry first) and the number of registers they use.
pub(crate) fn link(spec: Spec<'_>, outputs: usize) -> (Vec<Block>, usize) {
    let Spec {
        mut blocks,
        origin,
        temps,
        ..
    } = spec;
    let mut by_origin: Vec<u32> = (0u32..).take(blocks.len()).collect();
    by_origin.sort_by_key(|&v| (at(&origin, v), v));
    let to = skips(&blocks, &by_origin);
    for block in &mut blocks {
        block.term = match block.term {
            Term::Jump(t) => Term::Jump(at(&to, t).unwrap_or(t)),
            Term::Branch { cond, then, other } => {
                let (then, other) = (
                    at(&to, then).unwrap_or(then),
                    at(&to, other).unwrap_or(other),
                );
                if then == other {
                    Term::Jump(then)
                } else {
                    Term::Branch { cond, then, other }
                }
            }
            t => t,
        };
    }
    let reached = reachable(&blocks);
    let mut number = vec![u32::MAX; blocks.len()];
    let mut out = Vec::new();
    for &v in &by_origin {
        let i = usize::try_from(v).unwrap_or(usize::MAX);
        if reached.get(i) == Some(&true)
            && let (Some(block), Some(slot)) = (blocks.get_mut(i), number.get_mut(i))
        {
            *slot = u32::try_from(out.len()).unwrap_or(u32::MAX);
            out.push(std::mem::replace(block, Block::bail()));
        }
    }
    // Temporaries go above every stack slot: the deepest a block is entered
    // at, and the deepest it writes, which can be deeper.
    let written = |b: &Block| {
        b.insts
            .iter()
            .filter(|i| i.dst < TEMP)
            .map(|i| usize::from(i.dst).saturating_add(1))
            .max()
    };
    let deepest = out
        .iter()
        .map(|b| usize::from(b.depth).max(written(b).unwrap_or(0)))
        .max();
    let depth = deepest.unwrap_or(0).max(outputs);
    let base = u16::try_from(depth).unwrap_or(u16::MAX);
    for block in &mut out {
        block.place_temps(base);
        block.term = match block.term {
            Term::Jump(t) => Term::Jump(at(&number, t).unwrap_or(t)),
            Term::Branch { cond, then, other } => {
                let (then, other) = (
                    at(&number, then).unwrap_or(then),
                    at(&number, other).unwrap_or(other),
                );
                Term::Branch { cond, then, other }
            }
            t => t,
        };
    }
    (out, depth.saturating_add(usize::from(temps)))
}
