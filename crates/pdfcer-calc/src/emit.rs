//! Turns one block's expressions into register instructions: drops what
//! nothing reads, reuses temporaries by liveness, and computes a value
//! straight into its stack register when that register is free.

use std::collections::{HashMap, HashSet};

use crate::code::{Arg, Inst, TEMP};
use crate::expr::{Expr, Exprs, Id};
use crate::kop::Kop;

const END: usize = usize::MAX;

/// What one block computes, in terms of its entry stack.
pub(crate) struct Shape<'a> {
    /// The value id of each entry stack slot.
    pub entry: &'a [Id],
    /// Computed expressions in evaluation order.
    pub order: &'a [Id],
    /// The value id of each stack slot at the end.
    pub post: &'a [Id],
    /// The branch condition, if the block ends in a branch.
    pub cond: Option<Id>,
}

pub(crate) struct Emitted {
    pub insts: Vec<Inst>,
    pub cond: u16,
    /// Temporaries used.
    pub temps: u16,
}

struct Emitter<'a> {
    exprs: &'a Exprs,
    shape: &'a Shape<'a>,
    /// Kept expressions in order.
    kept: Vec<Id>,
    /// Index of the last instruction reading each id; `END` for a value the
    /// block hands on.
    last: HashMap<Id, usize>,
    reg: HashMap<Id, u16>,
    home: HashMap<Id, u16>,
    free: Vec<u16>,
    temps: u16,
    insts: Vec<Inst>,
}

fn operands(e: Expr) -> [Option<Id>; 2] {
    match e {
        Expr::Un(_, a) => [Some(a), None],
        Expr::Bin(_, a, b) => [Some(a), Some(b)],
        _ => [None, None],
    }
}

impl<'a> Emitter<'a> {
    fn changed(&self) -> impl Iterator<Item = (u16, Id)> + '_ {
        let entry = self.shape.entry;
        let slots = self.shape.post.iter().enumerate();
        slots.filter_map(move |(j, &id)| {
            let same = entry.get(j) == Some(&id);
            let j = u16::try_from(j).ok()?;
            (!same).then_some((j, id))
        })
    }

    /// Keep what the end state or an error check needs.
    fn select(&mut self) {
        let mut live: HashSet<Id> = self.changed().map(|(_, id)| id).collect();
        live.extend(self.shape.cond);
        for &id in self.shape.order.iter().rev() {
            let e = self.exprs.get(id);
            let checked = matches!(e, Expr::Un(k, _) | Expr::Bin(k, _, _) if k.fallible());
            if checked || live.contains(&id) {
                self.kept.push(id);
                live.extend(operands(e).into_iter().flatten());
            }
        }
        self.kept.reverse();
        for (i, &id) in self.kept.iter().enumerate() {
            for o in operands(self.exprs.get(id)).into_iter().flatten() {
                self.last.insert(o, i);
            }
        }
        let roots: Vec<Id> = self.changed().map(|(_, id)| id).collect();
        for id in roots.into_iter().chain(self.shape.cond) {
            self.last.insert(id, END);
        }
    }

    /// Choose, for each computed value the block leaves in a stack slot, that
    /// slot's register as its destination when nothing reads the slot's old
    /// value afterwards.
    fn coalesce(&mut self) {
        let at: HashMap<Id, usize> = self
            .kept
            .iter()
            .enumerate()
            .map(|(i, &id)| (id, i))
            .collect();
        let targets: Vec<(u16, Id)> = self.changed().collect();
        for (j, id) in targets {
            let Some(&def) = at.get(&id) else { continue };
            if self.home.contains_key(&id) {
                continue;
            }
            let old = self.shape.entry.get(usize::from(j));
            let free = match old.map(|&o| (o, self.exprs.get(o))) {
                Some((o, Expr::Slot(..))) => self.last.get(&o).is_none_or(|&l| l <= def),
                _ => true,
            };
            if free {
                self.home.insert(id, j);
            }
        }
    }

    fn temp(&mut self) -> u16 {
        self.free.pop().unwrap_or_else(|| {
            let t = TEMP.saturating_add(self.temps);
            self.temps = self.temps.saturating_add(1);
            t
        })
    }

    fn arg(&self, id: Id) -> Arg {
        match self.exprs.get(id) {
            Expr::Const(bits, _) => Arg::Imm(f64::from_bits(bits)),
            Expr::Slot(j, _) => Arg::Reg(u16::from(j)),
            _ => Arg::Reg(self.reg.get(&id).copied().unwrap_or(0)),
        }
    }

    fn body(&mut self) {
        for i in 0..self.kept.len() {
            let Some(&id) = self.kept.get(i) else { break };
            let e = self.exprs.get(id);
            let ops = operands(e);
            let a = ops[0].map_or(Arg::Imm(0.0), |o| self.arg(o));
            let b = ops[1].map_or(Arg::Imm(0.0), |o| self.arg(o));
            for o in ops.into_iter().flatten() {
                self.release(o, i);
            }
            let dst = match self.home.get(&id) {
                Some(&j) => j,
                None => self.temp(),
            };
            self.reg.insert(id, dst);
            let op = match e {
                Expr::Un(k, _) | Expr::Bin(k, _, _) => k,
                _ => Kop::Copy,
            };
            self.insts.push(Inst { op, dst, a, b });
            if !self.last.contains_key(&id) {
                self.release(id, i);
            }
        }
    }

    /// Free the temporary of `id` if instruction `i` was its last reader.
    fn release(&mut self, id: Id, i: usize) {
        let done = self.last.get(&id).is_none_or(|&l| l == i);
        if done
            && let Some(&r) = self.reg.get(&id)
            && r >= TEMP
            && !self.free.contains(&r)
        {
            self.free.push(r);
        }
    }

    /// Store the end state. A slot's old value that another slot still needs
    /// is saved first, so the stores may run in any order.
    fn moves(&mut self) -> u16 {
        let moves: Vec<(u16, Id)> = self
            .changed()
            .filter(|(j, id)| self.home.get(id) != Some(j))
            .collect();
        let mut saved: HashMap<u16, u16> = HashMap::new();
        let sources = moves.iter().map(|&(_, id)| id).chain(self.shape.cond);
        for id in sources.collect::<Vec<_>>() {
            if let Expr::Slot(k, _) = self.exprs.get(id) {
                let k = u16::from(k);
                if moves.iter().any(|&(j, _)| j == k) && !saved.contains_key(&k) {
                    let t = self.temp();
                    self.copy(t, Arg::Reg(k));
                    saved.insert(k, t);
                }
            }
        }
        let resolve = |this: &Self, id: Id| match this.arg(id) {
            Arg::Reg(r) => Arg::Reg(saved.get(&r).copied().unwrap_or(r)),
            imm => imm,
        };
        for &(j, id) in &moves {
            let from = resolve(self, id);
            self.copy(j, from);
        }
        match self.shape.cond.map(|c| resolve(self, c)) {
            Some(Arg::Reg(r)) => r,
            _ => 0,
        }
    }

    fn copy(&mut self, dst: u16, a: Arg) {
        let (op, b) = (Kop::Copy, Arg::Imm(0.0));
        self.insts.push(Inst { op, dst, a, b });
    }
}

/// The instructions of one block.
pub(crate) fn emit(exprs: &Exprs, shape: &Shape<'_>) -> Emitted {
    let mut e = Emitter {
        exprs,
        shape,
        kept: Vec::new(),
        last: HashMap::new(),
        reg: HashMap::new(),
        home: HashMap::new(),
        free: Vec::new(),
        temps: 0,
        insts: Vec::new(),
    };
    e.select();
    e.coalesce();
    e.body();
    let cond = e.moves();
    Emitted {
        insts: e.insts,
        cond,
        temps: e.temps,
    }
}
