//! The guard every nested content stream passes before it runs: room on the
//! thread's stack ([`crate::stack_room`]) and room in the render's memory
//! budget for the rasters it pins while it runs.

use super::Interpreter;
use crate::page_budget::NestedHold;

/// Admit one nested content stream that pins `bytes` of rasters until the
/// returned hold drops. `None` when the stack or the memory budget has no
/// room for it; the refusal is counted in
/// [`super::Diagnostics::xobject_depth_overflows`] and noted as
/// `"{what} nested past …)"`.
pub(super) fn enter_nested<'a>(
    it: &mut Interpreter<'a>,
    bytes: u64,
    what: &str,
) -> Option<NestedHold<'a>> {
    let budget = it.budget;
    let past = if budget.nesting_room() {
        let memory = it.policy.decode_limits.memory_budget;
        match budget.hold_nested(bytes, memory) {
            Some(hold) => return Some(hold),
            None => "the memory budget",
        }
    } else {
        "the thread's stack"
    };
    it.diag.xobject_depth_overflows += 1;
    it.diag
        .note(format!("{what} nested past {past})").as_bytes());
    None
}

type Clip = std::sync::Arc<tiny_skia::Mask>;

/// Hold the canvas-sized mask a form's `/BBox` clip built, if it built one
/// (`after` is not `before`), for as long as the form runs: each level of
/// a chain of shrinking boxes pins one, so a deep chain is bounded by
/// memory rather than by a count. `Err` when the budget has no room.
pub(super) fn hold_box_mask<'a>(
    it: &mut Interpreter<'a>,
    before: Option<&Clip>,
    after: Option<&Clip>,
    canvas: &crate::canvas::Canvas<'_>,
) -> Result<Option<NestedHold<'a>>, ()> {
    let Some(after) = after else { return Ok(None) };
    if before.is_some_and(|b| std::sync::Arc::ptr_eq(b, after)) {
        return Ok(None);
    }
    let bytes = u64::from(canvas.width()) * u64::from(canvas.height());
    enter_nested(it, bytes, "Do(form /BBox clip")
        .map(Some)
        .ok_or(())
}
