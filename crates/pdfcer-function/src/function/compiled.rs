//! Batch evaluation: a type 4 program compiled by `pdfcer-calc`.

use std::sync::{Arc, OnceLock};

use pdfcer_calc::{Node, Operator, Program, Scratch, Value};

use super::{Kind, PdfFunction, PostScript, PsOp, PsOperator, PsValue, clip};

/// A type 4 function's compiled program, made on first use and shared by
/// clones. It is derived from the program, so it takes no part in equality.
#[derive(Debug, Clone, Default)]
pub(super) struct Cache(OnceLock<Option<Arc<Program>>>);

impl PartialEq for Cache {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// Working memory of [`PdfFunction::eval_batch`], reusable across calls and
/// functions.
#[derive(Debug, Clone, Default)]
pub struct BatchScratch {
    calc: Scratch,
    clipped: Vec<f64>,
}

fn operator(op: PsOperator) -> Operator {
    use Operator as O;
    use PsOperator as P;
    match op {
        P::Abs => O::Abs,
        P::Add => O::Add,
        P::Atan => O::Atan,
        P::Ceiling => O::Ceiling,
        P::Cos => O::Cos,
        P::Cvi => O::Cvi,
        P::Cvr => O::Cvr,
        P::Div => O::Div,
        P::Exp => O::Exp,
        P::Floor => O::Floor,
        P::Idiv => O::Idiv,
        P::Ln => O::Ln,
        P::Log => O::Log,
        P::Mod => O::Mod,
        P::Mul => O::Mul,
        P::Neg => O::Neg,
        P::Round => O::Round,
        P::Sin => O::Sin,
        P::Sqrt => O::Sqrt,
        P::Sub => O::Sub,
        P::Truncate => O::Truncate,
        P::And => O::And,
        P::Bitshift => O::Bitshift,
        P::Eq => O::Eq,
        P::Ge => O::Ge,
        P::Gt => O::Gt,
        P::Le => O::Le,
        P::Lt => O::Lt,
        P::Ne => O::Ne,
        P::Not => O::Not,
        P::Or => O::Or,
        P::Xor => O::Xor,
        P::Copy => O::Copy,
        P::Dup => O::Dup,
        P::Exch => O::Exch,
        P::Index => O::Index,
        P::Pop => O::Pop,
        P::Roll => O::Roll,
    }
}

// Recursion is bounded by `MAX_PS_NESTING`, checked when the program was
// parsed.
fn lower(block: &[PsOp]) -> Vec<Node> {
    block
        .iter()
        .map(|op| match op {
            PsOp::Push(PsValue::Int(i)) => Node::Push(Value::Int(*i)),
            PsOp::Push(PsValue::Real(r)) => Node::Push(Value::Real(*r)),
            PsOp::Push(PsValue::Bool(b)) => Node::Push(Value::Bool(*b)),
            PsOp::Op(o) => Node::Op(operator(*o)),
            PsOp::If(t) => Node::If(lower(t)),
            PsOp::IfElse(t, e) => Node::IfElse(lower(t), lower(e)),
        })
        .collect()
}

impl PostScript {
    fn compiled(&self, inputs: usize) -> Option<&Program> {
        self.compiled
            .0
            .get_or_init(|| {
                Program::compile(&lower(&self.program), inputs, self.outputs).map(Arc::new)
            })
            .as_deref()
    }
}

impl PdfFunction {
    /// The program [`Self::eval_batch`] runs, when this function has one.
    ///
    /// The step cap counts interpreted operators, which compiled code does
    /// not have, so a program is used only when no run of it can reach the
    /// cap: then [`FunctionError::StepLimit`](super::FunctionError::StepLimit)
    /// is never the answer.
    fn batch_program(&self) -> Option<&Program> {
        let Kind::PostScript(ps) = &self.kind else {
            return None;
        };
        let within = usize::try_from(self.cost()).is_ok_and(|c| c <= ps.max_steps);
        ps.compiled(self.domain.len()).filter(|_| within)
    }

    /// Whether [`Self::eval_batch`] can finish any input of this function:
    /// it is a type 4 (PostScript calculator) function, ISO 32000-1 §7.10.5,
    /// that compiles. The first call compiles it, in time proportional to the
    /// size of the program.
    #[must_use]
    pub fn batches(&self) -> bool {
        self.batch_program().is_some()
    }

    /// Evaluate `done.len()` inputs at once.
    ///
    /// `inputs` holds [`Self::inputs`] values per evaluation and `out`
    /// receives [`Self::outputs`] values per evaluation, both one evaluation
    /// after another. Where `done[i]` is set, the outputs of evaluation `i`
    /// are exactly those [`Self::eval_into`] gives for its inputs. Where it
    /// is left `false` the outputs are unspecified and the caller evaluates
    /// that input with [`Self::eval_into`], which also reports the error, if
    /// there is one. Every `done` is `false` when [`Self::batches`] is, or
    /// when a slice length does not match.
    ///
    /// Returns the work done, in units of about one arithmetic operation on
    /// one input, for budgeting; it is far below [`Self::cost`] per input
    /// for a program most of which a given input does not reach.
    pub fn eval_batch(
        &self,
        scratch: &mut BatchScratch,
        inputs: &[f64],
        out: &mut [f64],
        done: &mut [bool],
    ) -> u64 {
        done.fill(false);
        let m = self.domain.len();
        let Some(program) = self.batch_program() else {
            return 0;
        };
        if done.len().checked_mul(m) != Some(inputs.len()) {
            return 0;
        }
        scratch.clipped.clear();
        let pairs = self.domain.iter().cycle();
        scratch.clipped.extend(
            inputs
                .iter()
                .zip(pairs)
                .map(|(&x, pair)| clip(x, pair[0], pair[1])),
        );
        let work = program.run(&mut scratch.calc, &scratch.clipped, out, done);
        let n = self.outputs().max(1);
        let rows = inputs.chunks_exact(m.max(1)).zip(out.chunks_exact_mut(n));
        for ((row, values), done) in rows.zip(done.iter_mut()) {
            *done &= row.iter().all(|x| x.is_finite()) && self.clip_outputs(values);
        }
        work
    }

    /// Clip `values` to `/Range`; `false` when one is not a finite number and
    /// there is no `/Range` to clip it to.
    fn clip_outputs(&self, values: &mut [f64]) -> bool {
        match self.range.as_deref() {
            Some(range) => {
                for (value, pair) in values.iter_mut().zip(range) {
                    *value = clip(*value, pair[0], pair[1]);
                }
                true
            }
            None => values.iter().all(|v| v.is_finite()),
        }
    }
}

#[cfg(test)]
mod tests;
