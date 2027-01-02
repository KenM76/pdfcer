//! The compiled form: blocks of register instructions over lanes.

use crate::kop::Kop;

/// An operand: a register of lanes, or one value for every lane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Arg {
    Reg(u16),
    Imm(f64),
}

/// Temporaries are numbered from here until the program's deepest stack is
/// known; [`Block::place_temps`] then moves them behind the stack registers.
pub(crate) const TEMP: u16 = 0x8000;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Inst {
    pub op: Kop,
    pub dst: u16,
    pub a: Arg,
    /// Unused by a unary operation.
    pub b: Arg,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Term {
    /// The outputs are in registers `0..outputs`.
    Exit,
    /// Every lane here is handed back to the interpreter.
    Bail,
    Jump(u32),
    Branch {
        cond: u16,
        then: u32,
        other: u32,
    },
}

/// Register `j < depth` holds stack slot `j` on entry; nothing else is live
/// between blocks.
#[derive(Clone, Debug)]
pub(crate) struct Block {
    pub insts: Vec<Inst>,
    pub term: Term,
    pub depth: u16,
    /// Cost of one lane, for work accounting.
    pub weight: u32,
    /// Whether any instruction can flag a lane.
    pub checked: bool,
}

impl Block {
    /// A block that leaves every lane to the interpreter.
    pub(crate) fn bail() -> Self {
        Self {
            insts: Vec::new(),
            term: Term::Bail,
            depth: 0,
            weight: 1,
            checked: false,
        }
    }

    /// Give the block's temporaries their registers, starting at `base`.
    pub(crate) fn place_temps(&mut self, base: u16) {
        let fix = |r: &mut u16| {
            if *r >= TEMP {
                *r = r.wrapping_sub(TEMP).saturating_add(base);
            }
        };
        let fix_arg = |a: &mut Arg| {
            if let Arg::Reg(r) = a {
                fix(r);
            }
        };
        for inst in &mut self.insts {
            fix(&mut inst.dst);
            fix_arg(&mut inst.a);
            fix_arg(&mut inst.b);
        }
        if let Term::Branch { cond, .. } = &mut self.term {
            fix(cond);
        }
    }
}

/// The blocks a terminator can lead to.
pub(crate) fn targets(term: Term) -> [Option<u32>; 2] {
    match term {
        Term::Jump(t) => [Some(t), None],
        Term::Branch { then, other, .. } => [Some(then), Some(other)],
        _ => [None, None],
    }
}
