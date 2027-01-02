//! Runs a program for a batch of inputs. Lanes are kept in groups that sit
//! at one block; a group runs a block's instructions lane-loop by lane-loop,
//! and where lanes part at a branch the smaller side waits at its block
//! until the lowest-numbered waiting block is run.

use std::collections::BTreeMap;

use crate::code::{Arg, Block, Inst, Term};
use crate::kernels::{self, Src};

/// Lanes a group holds at most: small enough that a block's registers stay
/// in the first-level cache.
const LANES: usize = 1024;

#[derive(Default, Debug, Clone)]
struct Parked {
    ids: Vec<u32>,
    cols: Vec<Vec<f64>>,
}

/// Working memory of [`Program::run`](crate::Program::run), reusable across
/// calls and programs.
#[derive(Default, Debug, Clone)]
pub struct Scratch {
    regs: Vec<Vec<f64>>,
    ids: Vec<u32>,
    flags: Vec<u8>,
    leaving: Vec<u32>,
    pending: BTreeMap<u32, Parked>,
    spare: Vec<Parked>,
    work: u64,
}

/// Move the items of `col` at the positions `leaving` (descending, all
/// below `n`) to `rest`, filling each hole with the last item still in use:
/// the first `n - leaving.len()` items are then the ones that stay. The
/// order of lanes carries no meaning, so nothing else is moved.
fn remove<T: Copy>(col: &mut [T], n: usize, leaving: &[u32], mut rest: Option<&mut Vec<T>>) {
    let mut last = n;
    for &i in leaving {
        last = last.saturating_sub(1);
        let i = usize::try_from(i).unwrap_or(usize::MAX);
        let (Some(&gone), Some(&filler)) = (col.get(i), col.get(last)) else {
            continue;
        };
        if let Some(rest) = rest.as_deref_mut() {
            rest.push(gone);
        }
        if let Some(slot) = col.get_mut(i) {
            *slot = filler;
        }
    }
}

fn block(blocks: &[Block], b: u32) -> Option<&Block> {
    usize::try_from(b).ok().and_then(|i| blocks.get(i))
}

impl Scratch {
    fn reset(&mut self, regs: usize) {
        if self.regs.len() < regs {
            self.regs.resize_with(regs, Vec::new);
        }
        for r in &mut self.regs {
            r.resize(LANES, 0.0);
        }
        self.flags.clear();
        self.flags.resize(LANES, 0);
        self.ids.clear();
        self.work = 0;
        let stale = std::mem::take(&mut self.pending);
        self.spare.extend(stale.into_values());
    }

    fn parked(&mut self, b: u32, depth: usize) -> &mut Parked {
        let spare = &mut self.spare;
        let p = self.pending.entry(b).or_insert_with(|| {
            let mut p = spare.pop().unwrap_or_default();
            p.ids.clear();
            p.cols.iter_mut().for_each(Vec::clear);
            p
        });
        if p.cols.len() < depth {
            p.cols.resize_with(depth, Vec::new);
        }
        p
    }

    /// Every input starts out waiting at the entry block.
    fn seed(&mut self, inputs: &[f64], m: usize, n: usize) {
        let p = self.parked(0, m);
        p.ids.extend((0u32..).take(n));
        for (k, col) in p.cols.iter_mut().enumerate().take(m) {
            col.extend(inputs.iter().skip(k).step_by(m.max(1)).take(n));
        }
    }

    /// Move the group in the registers to wait at block `b`.
    fn park(&mut self, b: u32, depth: usize) {
        let n = self.ids.len();
        let ids = std::mem::take(&mut self.ids);
        let regs = std::mem::take(&mut self.regs);
        let p = self.parked(b, depth);
        p.ids.extend(&ids);
        for (col, reg) in p.cols.iter_mut().zip(&regs).take(depth) {
            col.extend(reg.iter().take(n));
        }
        self.regs = regs;
        self.ids = ids;
        self.ids.clear();
    }

    /// Add lanes waiting at block `b` to the group until it is full.
    fn load(&mut self, b: u32, depth: usize) {
        let Some(mut p) = self.pending.remove(&b) else {
            return;
        };
        let n = self.ids.len();
        let take = LANES.saturating_sub(n).min(p.ids.len());
        let from = p.ids.len().saturating_sub(take);
        self.ids.extend(p.ids.drain(from..));
        for (col, reg) in p.cols.iter_mut().zip(&mut self.regs).take(depth) {
            for (slot, v) in reg.iter_mut().skip(n).zip(col.drain(from.min(col.len())..)) {
                *slot = v;
            }
        }
        if p.ids.is_empty() {
            self.spare.push(p);
        } else {
            self.pending.insert(b, p);
        }
    }

    /// The block to run next with its group in the registers. A thin group
    /// waits when an earlier block has lanes, so that it is joined by them
    /// on their way instead of paying every instruction for a few lanes.
    fn next(&mut self, blocks: &[Block], cur: Option<u32>) -> Option<u32> {
        let lowest = self.pending.keys().next().copied();
        let cur = cur.filter(|_| !self.ids.is_empty());
        let b = match (cur, lowest) {
            (Some(b), Some(low)) if low < b && self.ids.len() < LANES / 2 => {
                self.park(b, usize::from(block(blocks, b)?.depth));
                low
            }
            (Some(b), _) => b,
            (None, low) => low?,
        };
        self.load(b, usize::from(block(blocks, b)?.depth));
        Some(b)
    }

    fn exec(&mut self, inst: &Inst) -> Option<()> {
        let n = self.ids.len();
        let mut dst = std::mem::take(self.regs.get_mut(usize::from(inst.dst))?);
        let regs = &self.regs;
        let src = |a: Arg| match a {
            Arg::Imm(v) => Some(Src::Imm(v)),
            Arg::Reg(r) if r == inst.dst => Some(Src::Dst),
            Arg::Reg(r) => Some(Src::Lanes(regs.get(usize::from(r))?.get(..n)?)),
        };
        if let (Some(a), Some(b), Some(d), Some(fl)) = (
            src(inst.a),
            src(inst.b),
            dst.get_mut(..n),
            self.flags.get_mut(..n),
        ) {
            kernels::run(inst.op, d, fl, a, b);
        }
        *self.regs.get_mut(usize::from(inst.dst))? = dst;
        Some(())
    }

    /// Drop the lanes flagged while running a block.
    fn drop_flagged(&mut self, depth: usize) {
        let n = self.ids.len();
        if !self.flags.iter().take(n).any(|&f| f != 0) {
            return;
        }
        self.leaving.clear();
        let flagged = self.flags.iter().take(n).enumerate().rev();
        let gone = flagged.filter(|&(_, &f)| f != 0);
        self.leaving
            .extend(gone.filter_map(|(i, _)| u32::try_from(i).ok()));
        self.flags.fill(0);
        self.part(depth, None);
    }

    /// Take the lanes listed in `leaving` out of the group, to wait at
    /// `rest` or to be dropped.
    fn part(&mut self, depth: usize, rest: Option<u32>) {
        let n = self.ids.len();
        let leaving = std::mem::take(&mut self.leaving);
        let mut regs = std::mem::take(&mut self.regs);
        let mut ids = std::mem::take(&mut self.ids);
        let mut parked = rest.map(|b| self.parked(b, depth));
        remove(
            &mut ids,
            n,
            &leaving,
            parked.as_deref_mut().map(|p| &mut p.ids),
        );
        ids.truncate(n.saturating_sub(leaving.len()));
        for (j, reg) in regs.iter_mut().enumerate().take(depth) {
            let col = parked.as_deref_mut().and_then(|p| p.cols.get_mut(j));
            remove(reg, n, &leaving, col);
        }
        (self.leaving, self.regs, self.ids) = (leaving, regs, ids);
    }

    /// Part the group on register `cond`; the larger side stays.
    fn branch(&mut self, blocks: &[Block], cond: u16, then: u32, other: u32) -> Option<u32> {
        let n = self.ids.len();
        let lanes = self.regs.get(usize::from(cond))?.get(..n)?;
        let yes = lanes.iter().filter(|&&v| v != 0.0).count();
        if yes == n {
            return Some(then);
        }
        if yes == 0 {
            return Some(other);
        }
        let stay = yes.saturating_mul(2) >= n;
        let (kept, left) = if stay { (then, other) } else { (other, then) };
        self.leaving.clear();
        let gone = lanes
            .iter()
            .enumerate()
            .rev()
            .filter(|&(_, &v)| (v != 0.0) != stay);
        self.leaving
            .extend(gone.filter_map(|(i, _)| u32::try_from(i).ok()));
        let depth = usize::from(block(blocks, kept)?.depth.max(block(blocks, left)?.depth));
        self.part(depth, Some(left));
        Some(kept)
    }

    fn finish(&mut self, outputs: usize, out: &mut [f64], done: &mut [bool]) {
        for (lane, &id) in self.ids.iter().enumerate() {
            let id = usize::try_from(id).unwrap_or(usize::MAX);
            let Some(row) = out.chunks_exact_mut(outputs.max(1)).nth(id) else {
                continue;
            };
            for (slot, reg) in row.iter_mut().zip(&self.regs) {
                *slot = reg.get(lane).copied().unwrap_or(f64::NAN);
            }
            if let Some(d) = done.get_mut(id) {
                *d = true;
            }
        }
    }

    /// Run `blocks` for `n` inputs of `m` values each; see
    /// [`Program::run`](crate::Program::run).
    pub(crate) fn run(
        &mut self,
        blocks: &[Block],
        regs: usize,
        io: (usize, usize),
        inputs: &[f64],
        out: &mut [f64],
        done: &mut [bool],
    ) -> u64 {
        let (m, outputs) = io;
        let n = done.len();
        self.reset(regs);
        self.seed(inputs, m, n);
        let mut cur = None;
        while let Some(b) = self.next(blocks, cur) {
            let Some(bl) = block(blocks, b) else { break };
            for inst in &bl.insts {
                if self.exec(inst).is_none() {
                    self.ids.clear();
                }
            }
            let lanes = u64::try_from(self.ids.len()).unwrap_or(u64::MAX);
            self.work = self
                .work
                .saturating_add(lanes.saturating_mul(u64::from(bl.weight)));
            if bl.checked {
                // Every register: the branch condition is read after this.
                self.drop_flagged(regs);
            }
            cur = match bl.term {
                Term::Jump(t) => Some(t),
                Term::Branch { cond, then, other } => self.branch(blocks, cond, then, other),
                Term::Exit => {
                    self.finish(outputs, out, done);
                    None
                }
                Term::Bail => None,
            };
            if cur.is_none() {
                self.ids.clear();
            }
        }
        self.work
    }
}
