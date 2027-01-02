//! Hash-consed expressions: one id per distinct value, so a repeated
//! sub-expression is recognised wherever it occurs.

use std::collections::HashMap;

use crate::kernels;
use crate::kop::{ALL, EQ, GT, Kop, LT, Ty};

/// The id of an interned expression.
pub(crate) type Id = u32;

/// Marks the second operand of a fact about a single boolean.
pub(crate) const NONE: Id = Id::MAX;

/// A value in terms of the stack slots at the entry of whichever block is
/// being compiled.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Expr {
    /// The value in stack slot `.0` at block entry.
    Slot(u8, Ty),
    /// A constant, by its `f64` bit pattern.
    Const(u64, Ty),
    Un(Kop, Id),
    Bin(Kop, Id, Id),
}

/// What is known to hold on the way into a block: the relation of `a` to `b`
/// is within `mask`; or, with `b == NONE`, boolean `a` equals `mask != 0`.
pub(crate) type Fact = (Id, Id, u8);

/// The expression table.
#[derive(Default)]
pub(crate) struct Exprs {
    nodes: Vec<Expr>,
    ids: HashMap<Expr, Id>,
}

/// Exchange the sides of a relation mask.
pub(crate) fn flip(mask: u8) -> u8 {
    let swapped = (if mask & LT != 0 { GT } else { 0 }) | (if mask & GT != 0 { LT } else { 0 });
    (mask & !(LT | GT)) | swapped
}

impl Exprs {
    /// The id of `e`, shared with every equal expression.
    pub(crate) fn intern(&mut self, e: Expr) -> Id {
        if let Some(&id) = self.ids.get(&e) {
            return id;
        }
        let id = Id::try_from(self.nodes.len()).unwrap_or(NONE);
        self.nodes.push(e);
        self.ids.insert(e, id);
        id
    }

    /// The expression `id` names.
    pub(crate) fn get(&self, id: Id) -> Expr {
        let found = usize::try_from(id).ok().and_then(|i| self.nodes.get(i));
        found.copied().unwrap_or(Expr::Const(0, Ty::Int))
    }

    /// The operand type of `id`.
    pub(crate) fn ty(&self, id: Id) -> Ty {
        match self.get(id) {
            Expr::Slot(_, ty) | Expr::Const(_, ty) => ty,
            Expr::Un(k, _) | Expr::Bin(k, _, _) => k.ty(),
        }
    }

    /// The id of the constant `v` of type `ty`.
    pub(crate) fn konst(&mut self, v: f64, ty: Ty) -> Id {
        self.intern(Expr::Const(v.to_bits(), ty))
    }

    /// The value of `id` when it is a constant.
    pub(crate) fn value(&self, id: Id) -> Option<f64> {
        match self.get(id) {
            Expr::Const(bits, _) => Some(f64::from_bits(bits)),
            _ => None,
        }
    }

    /// A unary operation, folded when its operand is constant and the
    /// operation succeeds on it.
    pub(crate) fn un(&mut self, k: Kop, a: Id) -> Id {
        if let Some(x) = self.value(a) {
            let (r, bad) = kernels::fold1(k, x);
            if !bad {
                return self.konst(r, k.ty());
            }
        }
        self.intern(Expr::Un(k, a))
    }

    /// A binary operation, folded when both operands are constant and the
    /// operation succeeds on them. Operands of a commutative operation and of
    /// a comparison are put in id order so both spellings share one id.
    pub(crate) fn bin(&mut self, k: Kop, a: Id, b: Id) -> Id {
        if let (Some(x), Some(y)) = (self.value(a), self.value(b)) {
            let (r, bad) = kernels::fold2(k, x, y);
            if !bad {
                return self.konst(r, k.ty());
            }
        }
        let (k, a, b) = match k {
            Kop::Cmp(m) if a > b => (Kop::Cmp(flip(m)), b, a),
            _ if k.commutes() && a > b => (k, b, a),
            _ => (k, a, b),
        };
        if let Kop::Cmp(m) = k
            && a == b
            && self.ty(a) != Ty::Real
        {
            return self.konst(f64::from(u8::from(m & EQ != 0)), Ty::Bool);
        }
        self.intern(Expr::Bin(k, a, b))
    }

    /// The facts that follow from boolean `cond` being `truth`. A comparison
    /// yields only its relation, which decides every later comparison of the
    /// same pair.
    pub(crate) fn learn(&self, cond: Id, truth: bool, out: &mut Vec<Fact>) {
        let mut todo = vec![(cond, truth)];
        while let Some((c, t)) = todo.pop() {
            match self.get(c) {
                Expr::Bin(Kop::Cmp(m), a, b) => out.push((a, b, if t { m } else { !m & ALL })),
                Expr::Un(Kop::NotB, x) => todo.push((x, !t)),
                Expr::Bin(Kop::AndB, x, y) if t => todo.extend([(x, true), (y, true)]),
                Expr::Bin(Kop::OrB, x, y) if !t => todo.extend([(x, false), (y, false)]),
                _ => out.push((c, NONE, u8::from(t))),
            }
        }
    }

    /// `id` rewritten for a successor block, where `slot_of` gives the slot
    /// each surviving value lands in. `None` when it mentions a value that
    /// does not survive, or is larger than `budget` nodes.
    pub(crate) fn rebase(
        &mut self,
        id: Id,
        slot_of: &HashMap<Id, u8>,
        budget: &mut u32,
    ) -> Option<Id> {
        *budget = budget.checked_sub(1)?;
        if let Some(&slot) = slot_of.get(&id) {
            let ty = self.ty(id);
            return Some(self.intern(Expr::Slot(slot, ty)));
        }
        match self.get(id) {
            Expr::Const(..) => Some(id),
            Expr::Slot(..) => None,
            Expr::Un(k, a) => {
                let a = self.rebase(a, slot_of, budget)?;
                Some(self.un(k, a))
            }
            Expr::Bin(k, a, b) => {
                let a = self.rebase(a, slot_of, budget)?;
                let b = self.rebase(b, slot_of, budget)?;
                Some(self.bin(k, a, b))
            }
        }
    }
}
