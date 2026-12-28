//! A dash pattern too fine to resolve, stroked by its ink coverage.
//!
//! A dash period (ISO 32000-1 §8.4.3.6) under half a device pixel cannot
//! be resolved: anti-aliased, its dashes average to a uniform grey of the
//! pattern's ink fraction. Dashing it exactly costs one segment per period
//! (a 0.001-unit dash is a million segments per unit of path), so such a
//! stroke is painted solid at its stroke alpha times that fraction.
//! The approximation is noted in the page's sample operators.

use tiny_skia::{FillRule, PathStroker, Transform};

use super::Interpreter;
use crate::canvas::Canvas;
use crate::gstate::{GraphicsState, LineCap};

/// Device-space dash period below which a pattern is painted by coverage.
const MIN_DASH_PERIOD_PX: f32 = 0.5;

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
    let saved = if stroke {
        average(&mut it.gs.current, ctm)
    } else {
        None
    };
    if saved.is_some() {
        it.diag
            .note(b"d (dash period under half a device pixel - stroked at its ink coverage)");
    }
    it.paint(canvas, fill, stroke, fill_rule);
    if let Some((dash, alpha)) = saved {
        it.gs.current.dash = dash;
        it.gs.current.stroke_alpha = alpha;
    }
}

/// Replace `gs`'s dash with its coverage when its device period is under
/// [`MIN_DASH_PERIOD_PX`]; the replaced dash and stroke alpha, to restore.
fn average(gs: &mut GraphicsState, ctm: Transform) -> Option<((Vec<f32>, f32), f32)> {
    let coverage = coverage(&gs.dash.0, gs.line_cap, gs.line_width, ctm)?;
    let alpha = gs.stroke_alpha;
    gs.stroke_alpha = alpha * coverage;
    Some((std::mem::take(&mut gs.dash), alpha))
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
