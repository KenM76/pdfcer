//! Runs one block symbolically: stack operations move expression ids, typed
//! operators build expressions, and anything the interpreter would reject
//! for every input stops the block.

use std::collections::{HashMap, HashSet};

use crate::expr::{Expr, Exprs, Fact, Id, NONE, flip};
use crate::kop::{ALL, EQ, GT, Kop, LT, Ty};
use crate::lower::Step;
use crate::{Operator, Value};

/// The operand stack limit of the interpreter this crate mirrors.
pub(crate) const STACK_LIMIT: usize = 100;

/// The block cannot be compiled past this point: every lane reaching it is
/// handed back to the interpreter.
pub(crate) struct Stop;

pub(crate) struct Body<'e> {
    pub exprs: &'e mut Exprs,
    pub stack: Vec<Id>,
    /// Computed expressions, in the order first computed.
    pub order: Vec<Id>,
    known: HashMap<(Id, Id), u8>,
    seen: HashSet<Id>,
}

impl<'e> Body<'e> {
    /// A block body entered with `entry` on the stack and `facts` known.
    pub(crate) fn new(exprs: &'e mut Exprs, entry: &[Id], facts: &[Fact]) -> Self {
        let mut known: HashMap<(Id, Id), u8> = HashMap::new();
        for &(a, b, mask) in facts {
            let entry = known
                .entry((a, b))
                .or_insert(if b == NONE { mask } else { ALL });
            *entry &= mask;
        }
        Self {
            exprs,
            stack: entry.to_vec(),
            order: Vec::new(),
            known,
            seen: HashSet::new(),
        }
    }

    /// The top of the operand stack; an empty stack stops compilation, as
    /// the interpreter fails there with a stack underflow.
    pub(crate) fn pop(&mut self) -> Result<Id, Stop> {
        self.stack.pop().ok_or(Stop)
    }

    fn push(&mut self, id: Id) -> Result<(), Stop> {
        if self.stack.len() >= STACK_LIMIT {
            return Err(Stop);
        }
        self.stack.push(id);
        Ok(())
    }

    /// Record a freshly built expression, or replace it by what is known.
    fn note(&mut self, id: Id) -> Id {
        if let Some(&truth) = self.known.get(&(id, NONE)) {
            return self.exprs.konst(f64::from(truth.min(1)), Ty::Bool);
        }
        if matches!(self.exprs.get(id), Expr::Un(..) | Expr::Bin(..)) && self.seen.insert(id) {
            self.order.push(id);
        }
        id
    }

    fn un(&mut self, k: Kop, a: Id) -> Result<(), Stop> {
        let id = self.exprs.un(k, a);
        let id = self.note(id);
        self.push(id)
    }

    fn bin(&mut self, k: Kop, a: Id, b: Id) -> Result<(), Stop> {
        let id = self.exprs.bin(k, a, b);
        let id = self.note(id);
        self.push(id)
    }

    fn compare(&mut self, mask: u8, a: Id, b: Id) -> Result<(), Stop> {
        let (lo, hi, m) = if a > b {
            (b, a, flip(mask))
        } else {
            (a, b, mask)
        };
        if let Some(&possible) = self.known.get(&(lo, hi)) {
            let decided = if possible & m == 0 {
                Some(0.0)
            } else if possible & !m & ALL == 0 {
                Some(1.0)
            } else {
                None
            };
            if let Some(v) = decided {
                let id = self.exprs.konst(v, Ty::Bool);
                return self.push(id);
            }
        }
        self.bin(Kop::Cmp(mask), a, b)
    }

    fn pop2(&mut self) -> Result<(Id, Ty, Id, Ty), Stop> {
        let b = self.pop()?;
        let a = self.pop()?;
        Ok((a, self.exprs.ty(a), b, self.exprs.ty(b)))
    }

    fn arith(&mut self, int: Kop, real: Kop) -> Result<(), Stop> {
        match self.pop2()? {
            (_, Ty::Bool, ..) | (.., Ty::Bool) => Err(Stop),
            (a, Ty::Int, b, Ty::Int) => self.bin(int, a, b),
            (a, _, b, _) => self.bin(real, a, b),
        }
    }

    fn real2(&mut self, k: Kop) -> Result<(), Stop> {
        match self.pop2()? {
            (_, Ty::Bool, ..) | (.., Ty::Bool) => Err(Stop),
            (a, _, b, _) => self.bin(k, a, b),
        }
    }

    fn int2(&mut self, k: Kop) -> Result<(), Stop> {
        match self.pop2()? {
            (a, Ty::Int, b, Ty::Int) => self.bin(k, a, b),
            _ => Err(Stop),
        }
    }

    fn logic(&mut self, boolean: Kop, int: Kop) -> Result<(), Stop> {
        match self.pop2()? {
            (a, Ty::Bool, b, Ty::Bool) => self.bin(boolean, a, b),
            (a, Ty::Int, b, Ty::Int) => self.bin(int, a, b),
            _ => Err(Stop),
        }
    }

    /// `int` of `None` leaves an integer operand as it is.
    fn num1(&mut self, int: Option<Kop>, real: Kop) -> Result<(), Stop> {
        let a = self.pop()?;
        match (self.exprs.ty(a), int) {
            (Ty::Bool, _) => Err(Stop),
            (Ty::Int, None) => self.push(a),
            (Ty::Int, Some(k)) => self.un(k, a),
            (Ty::Real, _) => self.un(real, a),
        }
    }

    fn equal(&mut self, mask: u8) -> Result<(), Stop> {
        let (a, ta, b, tb) = self.pop2()?;
        if (ta == Ty::Bool) != (tb == Ty::Bool) {
            let id = self
                .exprs
                .konst(f64::from(u8::from(mask & EQ == 0)), Ty::Bool);
            return self.push(id);
        }
        self.compare(mask, a, b)
    }

    fn ordered(&mut self, mask: u8) -> Result<(), Stop> {
        match self.pop2()? {
            (_, Ty::Bool, ..) | (.., Ty::Bool) => Err(Stop),
            (a, _, b, _) => self.compare(mask, a, b),
        }
    }

    fn not(&mut self) -> Result<(), Stop> {
        let a = self.pop()?;
        match (self.exprs.ty(a), self.exprs.get(a)) {
            (Ty::Real, _) => Err(Stop),
            (Ty::Int, _) => self.un(Kop::NotI, a),
            (Ty::Bool, Expr::Bin(Kop::Cmp(m), x, y)) => self.compare(!m & ALL, x, y),
            (Ty::Bool, _) => self.un(Kop::NotB, a),
        }
    }

    /// A popped integer operand that must be known at compile time.
    fn constant(&mut self) -> Result<i32, Stop> {
        let id = self.pop()?;
        match (self.exprs.ty(id), self.exprs.value(id)) {
            // The constant came from an `i32`, so the cast is exact.
            (Ty::Int, Some(v)) => Ok(v as i32),
            _ => Err(Stop),
        }
    }

    fn window(&mut self) -> Result<(usize, usize), Stop> {
        let n = usize::try_from(self.constant()?).map_err(|_| Stop)?;
        let start = self.stack.len().checked_sub(n).ok_or(Stop)?;
        Ok((n, start))
    }

    fn stack_op(&mut self, op: Operator) -> Result<(), Stop> {
        match op {
            Operator::Pop => self.pop().map(drop),
            Operator::Exch => {
                let b = self.pop()?;
                let a = self.pop()?;
                self.push(b)?;
                self.push(a)
            }
            Operator::Dup => {
                let top = *self.stack.last().ok_or(Stop)?;
                self.push(top)
            }
            Operator::Copy => {
                let (_, start) = self.window()?;
                let copied = self.stack.get(start..).ok_or(Stop)?.to_vec();
                copied.into_iter().try_for_each(|id| self.push(id))
            }
            Operator::Index => {
                let (_, start) = self.window()?;
                let at = start.checked_sub(1).ok_or(Stop)?;
                let id = *self.stack.get(at).ok_or(Stop)?;
                self.push(id)
            }
            _ => {
                let j = self.constant()?;
                let (n, start) = self.window()?;
                if let Ok(width) = i64::try_from(n)
                    && width > 0
                {
                    let by = usize::try_from(i64::from(j).rem_euclid(width)).unwrap_or(0);
                    self.stack.get_mut(start..).ok_or(Stop)?.rotate_right(by);
                }
                Ok(())
            }
        }
    }

    /// Apply one straight-line item.
    pub(crate) fn step(&mut self, step: Step) -> Result<(), Stop> {
        use Operator as O;
        let op = match step {
            Step::Push(Value::Int(i)) => return self.literal(f64::from(i), Ty::Int),
            Step::Push(Value::Real(r)) => return self.literal(r, Ty::Real),
            Step::Push(Value::Bool(b)) => return self.literal(f64::from(u8::from(b)), Ty::Bool),
            Step::Op(op) => op,
        };
        match op {
            O::Add => self.arith(Kop::AddI, Kop::AddR),
            O::Sub => self.arith(Kop::SubI, Kop::SubR),
            O::Mul => self.arith(Kop::MulI, Kop::MulR),
            O::Div => self.real2(Kop::Div),
            O::Atan => self.real2(Kop::Atan),
            O::Exp => self.real2(Kop::Exp),
            O::Idiv => self.int2(Kop::Idiv),
            O::Mod => self.int2(Kop::Mod),
            O::Bitshift => self.int2(Kop::Shift),
            O::Neg => self.num1(Some(Kop::NegI), Kop::NegR),
            O::Abs => self.num1(Some(Kop::AbsI), Kop::AbsR),
            O::Ceiling => self.num1(None, Kop::Ceil),
            O::Floor => self.num1(None, Kop::Floor),
            O::Round => self.num1(None, Kop::Round),
            O::Truncate => self.num1(None, Kop::Trunc),
            O::Cvi => self.num1(None, Kop::Cvi),
            O::Cvr => self.num1(Some(Kop::Copy), Kop::Copy),
            O::Sqrt => self.num1(Some(Kop::Sqrt), Kop::Sqrt),
            O::Sin => self.num1(Some(Kop::Sin), Kop::Sin),
            O::Cos => self.num1(Some(Kop::Cos), Kop::Cos),
            O::Ln => self.num1(Some(Kop::Ln), Kop::Ln),
            O::Log => self.num1(Some(Kop::Log), Kop::Log),
            O::Eq => self.equal(EQ),
            O::Ne => self.equal(ALL & !EQ),
            O::Gt => self.ordered(GT),
            O::Ge => self.ordered(GT | EQ),
            O::Lt => self.ordered(LT),
            O::Le => self.ordered(LT | EQ),
            O::And => self.logic(Kop::AndB, Kop::AndI),
            O::Or => self.logic(Kop::OrB, Kop::OrI),
            O::Xor => self.logic(Kop::XorB, Kop::XorI),
            O::Not => self.not(),
            O::Pop | O::Exch | O::Dup | O::Copy | O::Index | O::Roll => self.stack_op(op),
        }
    }

    fn literal(&mut self, v: f64, ty: Ty) -> Result<(), Stop> {
        let id = self.exprs.konst(v, ty);
        self.push(id)
    }
}
