//! The public program type.

use crate::Node;
use crate::code::{Block, Term};
use crate::exec::Scratch;
use crate::link::link;
use crate::lower::lower;
use crate::specialise::Spec;
use crate::typing::STACK_LIMIT;

/// A compiled type 4 function program.
#[derive(Clone, Debug)]
pub struct Program {
    blocks: Vec<Block>,
    regs: usize,
    inputs: usize,
    outputs: usize,
}

impl Program {
    /// Compile `code` for `inputs` real operands and `outputs` results.
    ///
    /// Compile time and the size of the result are proportional to the size
    /// of `code`. Returns `None` when compiled evaluation could never finish
    /// an input: the program is rejected by the interpreter whatever the
    /// operands, or `inputs` exceeds the operand stack.
    ///
    /// ```
    /// use pdfcer_calc::{Node, Operator, Program, Scratch, Value};
    /// // { dup mul 1 add }
    /// let code = [
    ///     Node::Op(Operator::Dup),
    ///     Node::Op(Operator::Mul),
    ///     Node::Push(Value::Int(1)),
    ///     Node::Op(Operator::Add),
    /// ];
    /// let program = Program::compile(&code, 1, 1).ok_or("not compilable")?;
    /// let (mut out, mut done) = ([0.0; 2], [false; 2]);
    /// program.run(&mut Scratch::default(), &[2.0, 3.0], &mut out, &mut done);
    /// assert_eq!((out, done), ([5.0, 10.0], [true, true]));
    /// # Ok::<(), &str>(())
    /// ```
    #[must_use]
    pub fn compile(code: &[Node], inputs: usize, outputs: usize) -> Option<Self> {
        if inputs > STACK_LIMIT || outputs > STACK_LIMIT {
            return None;
        }
        let src = lower(code);
        let mut spec = Spec::new(&src, outputs);
        spec.run(inputs);
        let (blocks, regs) = link(spec, outputs);
        let dead = matches!(blocks.first().map(|b| b.term), None | Some(Term::Bail));
        (!dead).then_some(Self {
            blocks,
            regs,
            inputs,
            outputs,
        })
    }

    /// The number of operands one evaluation takes.
    #[must_use]
    pub fn inputs(&self) -> usize {
        self.inputs
    }

    /// The number of results one evaluation gives.
    #[must_use]
    pub fn outputs(&self) -> usize {
        self.outputs
    }

    /// The number of register instructions in the program.
    #[must_use]
    pub fn len(&self) -> usize {
        self.blocks
            .iter()
            .fold(0, |n, b| n.saturating_add(b.insts.len()))
    }

    /// Whether the program has no instruction.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Evaluate `done.len()` inputs.
    ///
    /// `inputs` holds [`inputs`](Self::inputs) operands per evaluation and
    /// `out` receives [`outputs`](Self::outputs) results per evaluation, both
    /// one evaluation after another. `done[i]` is set when evaluation `i`
    /// finished here; its results then equal what interpreting the program
    /// for those operands gives, before any clipping to a `Range`. Where it
    /// is left `false` the results are unspecified and the caller must
    /// interpret the program for that input; this includes every input the
    /// interpreter rejects. Nothing is evaluated, and every `done` is
    /// `false`, when a slice length does not match.
    ///
    /// Returns the work done, in units of about one simple operation on one
    /// input, for budgeting.
    pub fn run(
        &self,
        scratch: &mut Scratch,
        inputs: &[f64],
        out: &mut [f64],
        done: &mut [bool],
    ) -> u64 {
        done.fill(false);
        let n = done.len();
        let sized = n.checked_mul(self.inputs) == Some(inputs.len())
            && n.checked_mul(self.outputs) == Some(out.len())
            && u32::try_from(n).is_ok();
        if !sized {
            return 0;
        }
        scratch.run(
            &self.blocks,
            self.regs,
            (self.inputs, self.outputs),
            inputs,
            out,
            done,
        )
    }
}
