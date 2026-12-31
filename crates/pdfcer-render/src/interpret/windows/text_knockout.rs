//! Text knockout: a text object painted as one knockout group (ISO 32000-2
//! §9.3.8).
//!
//! With `/TK true`, the initial value, "all glyphs in the text object shall
//! be treated together as a single elementary object; when glyphs overlap,
//! later glyphs shall overwrite ("knock out") earlier ones", which is "equivalent
//! to treating the entire text object as if it were a non-isolated knockout
//! transparency group" (§11.4.6). The glyphs keep their own alpha and blend
//! mode, and the graphics state is neither reset nor restored around the
//! group, so the operators run on the same interpreter, only onto the
//! group's canvas.
//!
//! The group is only built when it can change the picture: an element at
//! full opacity with `Normal` blending knocks out and composites alike
//! (§11.4.6), so opaque text, the common case, pays nothing. A text object
//! that crosses a content-window seam is grouped up to the seam only.

use pdfcer_model::content::{ContentStream, Operation};
use tiny_skia::BlendMode;

use crate::canvas::{Canvas, LayerPaint};

use super::super::Interpreter;
use crate::cancel::RenderCancel;

/// Whether `op` is the `BT` that opens a text object.
pub(super) fn opens_text(op: &Operation<'_>, window: &ContentStream) -> bool {
    op.operator_name(&window.buf) == Some(b"BT")
}

/// The operations after a `BT`, up to and including its `ET` (or the end of
/// the window).
pub(super) fn body<'w>(
    ops: &mut impl Iterator<Item = Operation<'w>>,
    window: &'w ContentStream,
) -> Vec<Operation<'w>> {
    let mut out = Vec::new();
    for op in ops.by_ref() {
        let end = op.operator_name(&window.buf) == Some(b"ET");
        out.push(op);
        if end {
            break;
        }
    }
    out
}

/// Run `bt` and `body`, as one knockout group when §9.3.8 can make a
/// difference. `false` once the render is cancelled.
pub(super) fn run(
    interp: &mut Interpreter<'_>,
    bt: &Operation<'_>,
    body: &[Operation<'_>],
    window: &ContentStream,
    canvas: &mut Canvas<'_>,
) -> bool {
    if wants_group(interp, body, window, canvas) {
        let neutral = LayerPaint {
            opacity: 1.0,
            blend: BlendMode::SourceOver,
            nonseparable: None,
        };
        let grouped = canvas.group(neutral, false, true, None, None, |c| {
            (run_ops(interp, bt, body, window, c), false)
        });
        if let Some(outcome) = grouped {
            interp.diag.transparency_groups_knockout_approximated += outcome.knockout_approximated;
            return outcome.result;
        }
    }
    run_ops(interp, bt, body, window, canvas)
}

fn run_ops(
    interp: &mut Interpreter<'_>,
    bt: &Operation<'_>,
    body: &[Operation<'_>],
    window: &ContentStream,
    canvas: &mut Canvas<'_>,
) -> bool {
    interp.execute(bt, window, canvas);
    for op in body {
        if interp.cancel.is_some_and(RenderCancel::is_cancelled) {
            return false;
        }
        interp.execute(op, window, canvas);
    }
    true
}

/// `/TK` is on, the text can be translucent, and nothing in the object
/// needs the canvas the group would hide: a clipping render mode (its clip
/// is applied at `ET`) or an export that keeps text as text.
fn wants_group(
    interp: &Interpreter<'_>,
    body: &[Operation<'_>],
    window: &ContentStream,
    canvas: &Canvas<'_>,
) -> bool {
    let gs = &interp.gs.current;
    if !gs.text.knockout || gs.text.render_mode >= 4 || canvas.keeps_text() {
        return false;
    }
    let translucent = gs.fill_alpha < 1.0
        || gs.stroke_alpha < 1.0
        || gs.soft_mask.is_some()
        || gs.blend_mode != BlendMode::SourceOver
        || gs.nonseparable.is_some();
    let mut sets_state = false;
    for op in body {
        match op.operator_name(&window.buf) {
            Some(b"gs") => sets_state = true,
            Some(b"Tr") if !op.operands.iter().all(|t| is_fill_stroke_mode(t)) => return false,
            _ => {}
        }
    }
    translucent || sets_state
}

fn is_fill_stroke_mode(t: &pdfcer_model::content::ContentToken) -> bool {
    match &t.kind {
        pdfcer_model::content::ContentTokenKind::Operand(o) => {
            o.as_number().is_some_and(|v| (0.0..4.0).contains(&v))
        }
        _ => false,
    }
}
