//! The type 4 interpreter's block loop.

use super::{FunctionError, PsOp, PsStack, apply};

/// Steps taken by one evaluation against its cap.
pub(super) struct Steps {
    pub(super) taken: usize,
    pub(super) limit: usize,
}

/// Execute a block of operations against `stack`.
///
/// `steps` is threaded through rather than held per-block so the
/// [`MAX_PS_STEPS`](super::MAX_PS_STEPS) cap covers the whole evaluation, not each branch
/// separately. Recursion depth is bounded by [`MAX_PS_NESTING`](super::MAX_PS_NESTING) at parse time,
/// so this cannot overflow the native stack.
///
/// # Errors
///
/// As `PostScript::eval`.
pub(super) fn exec_block(
    ops: &[PsOp],
    stack: &mut PsStack,
    steps: &mut Steps,
) -> Result<(), FunctionError> {
    for op in ops {
        steps.taken += 1;
        if steps.taken > steps.limit {
            return Err(FunctionError::StepLimit { limit: steps.limit });
        }
        match op {
            PsOp::Push(v) => stack.push(*v)?,
            PsOp::Op(o) => apply(*o, stack)?,
            PsOp::If(then_block) => {
                let cond = stack.pop("if")?;
                let Some(b) = cond.as_bool() else {
                    return Err(FunctionError::PostScriptType {
                        op: "if",
                        detail: "the condition operand is not a boolean",
                    });
                };
                if b {
                    exec_block(then_block, stack, steps)?;
                }
            }
            PsOp::IfElse(then_block, else_block) => {
                let cond = stack.pop("ifelse")?;
                let Some(b) = cond.as_bool() else {
                    return Err(FunctionError::PostScriptType {
                        op: "ifelse",
                        detail: "the condition operand is not a boolean",
                    });
                };
                if b {
                    exec_block(then_block, stack, steps)?;
                } else {
                    exec_block(else_block, stack, steps)?;
                }
            }
        }
    }
    Ok(())
}
