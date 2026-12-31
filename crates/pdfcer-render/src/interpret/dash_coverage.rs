//! A dash pattern too fine to resolve, stroked by its ink coverage.
//!
//! A dash period (ISO 32000-1 §8.4.3.6) under half a device pixel cannot
//! be resolved: anti-aliased, its dashes average to a uniform grey of the
//! pattern's ink fraction. Dashing it exactly costs one segment per period
//! (a 0.001-unit dash is a million segments per unit of path), so such a
//! stroke is painted solid at its stroke alpha times that fraction.
//! The approximation is noted in the page's sample operators.

use std::cell::Cell;

use tiny_skia::{FillRule, PathStroker, Transform};

use super::Interpreter;
use crate::canvas::Canvas;
use crate::font::program::FontProgram;
use crate::gstate::{GraphicsState, LineCap};
use crate::text::LoadedFont;

/// Device-space dash period below which a pattern is painted by coverage.
const MIN_DASH_PERIOD_PX: f32 = 0.5;

thread_local! {
    /// The averaged dash being painted: its interpreter, ink coverage and
    /// the stroke alpha it replaced. Keyed by interpreter so a form or
    /// pattern run inside the paint does not inherit it.
    static SHAPE: Cell<Option<(usize, f32, f32)>> = const { Cell::new(None) };
}

fn owner(it: &Interpreter<'_>) -> usize {
    std::ptr::from_ref(it) as usize
}

/// While `it` paints an averaged dash: its coverage and the stroke alpha
/// it replaced, which §11.7.4.4's knockout pair takes as the stroke's
/// shape and opacity.
pub(super) fn averaged_shape(it: &Interpreter<'_>) -> Option<(f32, f32)> {
    SHAPE
        .get()
        .filter(|(o, _, _)| *o == owner(it))
        .map(|(_, coverage, alpha)| (coverage, alpha))
}

/// [`Interpreter::paint`], with an unresolvable dash pattern swapped for
/// its coverage for that one paint.
pub(super) fn paint_averaging_dash(
    it: &mut Interpreter<'_>,
    canvas: &mut Canvas<'_>,
    fill: bool,
    stroke: bool,
    fill_rule: Option<FillRule>,
) {
    let ctm = it.path_ctm.unwrap_or(it.gs.current.ctm);
    with_averaged_dash(it, stroke, ctm, |it| {
        it.paint(canvas, fill, stroke, fill_rule)
    });
}

/// Run `paint` with the current dash swapped for its coverage when
/// `stroke` is set and the dash is unresolvable under `ctm`. Shared by
/// path painting and stroked text (§9.3.6: text strokes take the graphics
/// state's dash like a path).
pub(super) fn with_averaged_dash(
    it: &mut Interpreter<'_>,
    stroke: bool,
    ctm: Transform,
    paint: impl FnOnce(&mut Interpreter<'_>),
) {
    let saved = if stroke {
        average(&mut it.gs.current, ctm)
    } else {
        None
    };
    if saved.is_some() {
        it.diag
            .note(b"d (dash period under half a device pixel - stroked at its ink coverage)");
    }
    let outer = SHAPE.get();
    if let Some((_, alpha, coverage)) = &saved {
        SHAPE.set(Some((owner(it), *coverage, *alpha)));
    }
    paint(it);
    SHAPE.set(outer);
    if let Some((dash, alpha, _)) = saved {
        it.gs.current.dash = dash;
        it.gs.current.stroke_alpha = alpha;
    }
}

/// One glyph through [`Interpreter::paint_glyph`], its stroke averaged
/// like a path's when the dash is unresolvable (§9.3.6: stroked text uses
/// the graphics state's dash).
pub(super) fn paint_glyph(
    it: &mut Interpreter<'_>,
    font: &LoadedFont,
    program: Option<&FontProgram<'_>>,
    gid: u32,
    canvas: &mut Canvas<'_>,
) {
    let (strokes, ctm) = (it.gs.current.text.strokes(), it.gs.current.ctm);
    it.glyph_stroke = true;
    with_averaged_dash(it, strokes, ctm, |it| {
        it.paint_glyph(font, program, gid, canvas);
    });
    it.glyph_stroke = false;
}

/// Replace `gs`'s dash with its coverage when its device period is under
/// [`MIN_DASH_PERIOD_PX`]; the replaced dash and stroke alpha, to restore,
/// and the coverage.
fn average(gs: &mut GraphicsState, ctm: Transform) -> Option<((Vec<f32>, f32), f32, f32)> {
    let coverage = coverage(&gs.dash.0, gs.line_cap, gs.line_width, ctm)?;
    let alpha = gs.stroke_alpha;
    gs.stroke_alpha = alpha * coverage;
    Some((std::mem::take(&mut gs.dash), alpha, coverage))
}

/// The ink fraction of `dashes` when its device period is under
/// [`MIN_DASH_PERIOD_PX`]. An odd-length array repeats to even
/// (§8.4.3.6). A round or square cap extends each dash by the line width.
fn coverage(dashes: &[f32], cap: LineCap, width: f32, ctm: Transform) -> Option<f32> {
    if dashes.is_empty() || dashes.iter().any(|d| !d.is_finite() || *d < 0.0) {
        return None;
    }
    let repeat = if dashes.len() % 2 == 1 { 2 } else { 1 };
    let period: f32 = dashes.iter().cycle().take(dashes.len() * repeat).sum();
    let res = PathStroker::compute_resolution_scale(&ctm);
    if !(period > 0.0 && period * res < MIN_DASH_PERIOD_PX) {
        return None;
    }
    let mut on = 0.0;
    let mut runs = 0.0;
    for (i, d) in dashes
        .iter()
        .cycle()
        .take(dashes.len() * repeat)
        .enumerate()
    {
        if i % 2 == 0 {
            on += d;
            runs += 1.0;
        }
    }
    if cap != LineCap::Butt {
        on += runs * width.max(0.0);
    }
    Some((on / period).clamp(0.0, 1.0))
}

#[cfg(test)]
// Test code: a failed expectation should panic with its message.
#[allow(clippy::unwrap_used, clippy::float_cmp)]
mod tests {
    use super::*;

    #[test]
    fn a_sub_pixel_dash_averages_to_its_ink_fraction() {
        let ctm = Transform::from_scale(2.0, 2.0);
        assert_eq!(coverage(&[0.01, 0.03], LineCap::Butt, 1.0, ctm), Some(0.25));
        // Odd arrays repeat: on 0.01, off 0.01, on 0.01, off 0.01.
        assert_eq!(coverage(&[0.01], LineCap::Butt, 1.0, ctm), Some(0.5));
        assert_eq!(coverage(&[0.01, 0.03], LineCap::Round, 1.0, ctm), Some(1.0));
    }

    #[test]
    fn a_resolvable_dash_is_left_alone() {
        let ctm = Transform::from_scale(2.0, 2.0);
        assert_eq!(coverage(&[3.0, 1.0], LineCap::Butt, 1.0, ctm), None);
        assert_eq!(coverage(&[], LineCap::Butt, 1.0, ctm), None);
        assert_eq!(coverage(&[0.0, 0.0], LineCap::Butt, 1.0, ctm), None);
    }
}
