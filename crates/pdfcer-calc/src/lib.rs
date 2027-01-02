//! Compiler and batch evaluator for PDF type 4 (PostScript calculator)
//! functions, ISO 32000-1 §7.10.5.
//!
//! [`Program::compile`] turns a parsed program into typed register code:
//! stack operators disappear, constants are folded, a repeated
//! sub-expression is computed once, unread results are dropped, and a block
//! is specialised on what earlier tests already decided. [`Program::run`]
//! evaluates many inputs at a time.
//!
//! The contract is equality with interpreting the program one input at a
//! time. Where that cannot be had without looking at the operands (an
//! operation the interpreter rejects, or an integer result it promotes to a
//! real), the input is reported as not done and the caller interprets it.

#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    clippy::arithmetic_side_effects
)]
#![cfg_attr(
    test,
    allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects
    )
)]

mod code;
mod emit;
mod exec;
mod expr;
mod kernels;
mod kop;
mod link;
mod lower;
mod program;
mod specialise;
mod typing;

pub use exec::Scratch;
pub use program::Program;

/// An operand a program pushes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value {
    /// An integer.
    Int(i32),
    /// A real number.
    Real(f64),
    /// A boolean.
    Bool(bool),
}

/// The operators of ISO 32000-1 Table 42, other than `if` and `ifelse`
/// (see [`Node`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[allow(missing_docs)] // Each variant is the operator of the same name.
pub enum Operator {
    Abs,
    Add,
    Atan,
    Ceiling,
    Cos,
    Cvi,
    Cvr,
    Div,
    Exp,
    Floor,
    Idiv,
    Ln,
    Log,
    Mod,
    Mul,
    Neg,
    Round,
    Sin,
    Sqrt,
    Sub,
    Truncate,
    And,
    Bitshift,
    Eq,
    Ge,
    Gt,
    Le,
    Lt,
    Ne,
    Not,
    Or,
    Xor,
    Copy,
    Dup,
    Exch,
    Index,
    Pop,
    Roll,
}

/// One item of a program.
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    /// Push an operand.
    Push(Value),
    /// Apply an operator.
    Op(Operator),
    /// `{...} if`: pop a boolean and run the body when it is true.
    If(Vec<Node>),
    /// `{...} {...} ifelse`: pop a boolean and run the first body when it is
    /// true, the second otherwise.
    IfElse(Vec<Node>, Vec<Node>),
}
