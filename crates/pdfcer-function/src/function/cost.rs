//! A bound on the work one evaluation does, for callers that meter it.

use super::{Kind, PdfFunction, PsOp};

impl PdfFunction {
    /// An upper bound on the work one [`Self::eval_into`] does, in units of
    /// one type 4 operator or one output component.
    ///
    /// A type 4 program has no loops (ISO 32000-2 §7.10.5.1: only `if` and
    /// `ifelse` branch), so its operator count bounds every run. A type 0
    /// interpolates between the 2^*m* corner samples of each output, a
    /// type 2 computes each output once, and a type 3 picks one
    /// sub-function after a search of its `/Bounds`. Deterministic, so a
    /// budget charged with it is the same on every machine.
    #[must_use]
    pub fn cost(&self) -> u64 {
        let outputs = self.outputs() as u64;
        match &self.kind {
            Kind::Sampled(s) => {
                let corners = 1u64 << s.size.len().min(16);
                corners.saturating_mul(outputs).max(1)
            }
            Kind::Exponential(_) => outputs.max(1),
            Kind::Stitching(s) => {
                let widest = s.functions.iter().map(Self::cost).max().unwrap_or(0);
                widest.saturating_add(s.bounds.len() as u64 + 1)
            }
            Kind::PostScript(p) => ops(&p.program).max(1),
        }
    }
}

/// Operators in `block`, counting both branches of every `ifelse`.
fn ops(block: &[PsOp]) -> u64 {
    block.iter().fold(0u64, |n, op| {
        let inner = match op {
            PsOp::Push(_) | PsOp::Op(_) => 0,
            PsOp::If(t) => ops(t),
            PsOp::IfElse(t, e) => ops(t).saturating_add(ops(e)),
        };
        n.saturating_add(1).saturating_add(inner)
    })
}
