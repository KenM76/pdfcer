//! A dashed stroke too long to dash whole, dashed where it can show.
//!
//! Dashing emits one segment per period (ISO 32000-1 §8.4.3.6) and the
//! rasterizer refuses a path needing over a million, painting nothing. A
//! line running far past the page under a fine dash is that case. Its parts
//! beyond the device window, widened by the stroke's reach, cannot paint,
//! so they are dropped. Each kept run starts a whole number of periods from
//! its subpath's start, so its dashes fall where the whole path's would.
//! A subpath with a curve, or with every point inside the window, is kept
//! whole.

use tiny_skia::{Path, PathBuilder, PathSegment, PathStroker, Point, Transform};

use super::Interpreter;
use crate::canvas::Canvas;

/// `tiny_skia::Path::dash`'s ceiling on emitted dashes.
const MAX_DASHES: f64 = 1_000_000.0;

/// [`super::degenerate::strokable`], then the stroke trimmed to the device
/// window when its dash would exceed [`MAX_DASHES`]. `keep_whole` (a fill
/// or clip of the same path) and a recording canvas, whose window is not
/// the replay's, leave the path as it is.
pub(super) fn strokable(
    it: &Interpreter<'_>,
    path: Path,
    (stroke, keep_whole): (bool, bool),
    ctm: Transform,
    canvas: &Canvas<'_>,
) -> (Path, bool) {
    let gs = &it.gs.current;
    let (path, stroke) = super::degenerate::strokable(path, stroke, gs.line_cap);
    if !stroke || keep_whole || matches!(canvas, Canvas::Record(_)) {
        return (path, stroke);
    }
    let Some((period, pairs)) = period(&gs.dash.0) else {
        return (path, stroke);
    };
    if chord_length(&path) * pairs / period <= MAX_DASHES {
        return (path, stroke);
    }
    let res = f64::from(PathStroker::compute_resolution_scale(&ctm));
    let width = f64::from(gs.line_width.max(0.0));
    let reach = width * res * f64::from(gs.miter_limit.max(1.0)) + 2.0;
    let top = f64::from(crate::device_clip::row_origin());
    let window = Window {
        x0: -reach,
        y0: top - reach,
        x1: f64::from(canvas.width()) + reach,
        y1: top + f64::from(canvas.height()) + reach,
    };
    match visible(&path, ctm, period, window) {
        Some(kept) => (kept, true),
        None => (path, false),
    }
}

/// The repeat length of a dash array and its on/off pair count, the odd
/// array repeated to even (§8.4.3.6). `None` for no dash or no length.
fn period(dashes: &[f32]) -> Option<(f64, f64)> {
    if dashes.is_empty() || dashes.iter().any(|d| !d.is_finite() || *d < 0.0) {
        return None;
    }
    let repeat: u32 = if dashes.len() % 2 == 1 { 2 } else { 1 };
    let period: f64 = dashes.iter().map(|d| f64::from(*d)).sum::<f64>() * f64::from(repeat);
    #[allow(clippy::cast_precision_loss)] // a dash array is short
    let pairs = (dashes.len() * repeat as usize / 2) as f64;
    (period > 0.0 && period.is_finite()).then_some((period, pairs))
}

/// The path's length with every curve taken as its chord: never more than
/// the length the dasher measures, so trimming starts only past its limit.
fn chord_length(path: &Path) -> f64 {
    let (mut total, mut start, mut last) = (0.0, Point::zero(), Point::zero());
    for seg in path.segments() {
        let to = match seg {
            PathSegment::MoveTo(p) => {
                (start, last) = (p, p);
                continue;
            }
            PathSegment::LineTo(p) | PathSegment::QuadTo(_, p) | PathSegment::CubicTo(_, _, p) => p,
            PathSegment::Close => start,
        };
        total += distance(last, to);
        last = to;
    }
    total
}

fn distance(a: Point, b: Point) -> f64 {
    f64::from(b.x - a.x).hypot(f64::from(b.y - a.y))
}

/// A device-space rectangle.
#[derive(Clone, Copy)]
struct Window {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
}

impl Window {
    fn holds(self, p: (f64, f64)) -> bool {
        (self.x0..=self.x1).contains(&p.0) && (self.y0..=self.y1).contains(&p.1)
    }

    /// The parameter range of `a`→`b` inside the window (Liang–Barsky).
    fn clip(self, a: (f64, f64), b: (f64, f64)) -> Option<(f64, f64)> {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
        for (p, q) in [
            (-dx, a.0 - self.x0),
            (dx, self.x1 - a.0),
            (-dy, a.1 - self.y0),
            (dy, self.y1 - a.1),
        ] {
            if p == 0.0 {
                if q < 0.0 {
                    return None;
                }
                continue;
            }
            let t = q / p;
            if p < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
        }
        (t0 <= t1).then_some((t0, t1))
    }
}

/// `path` with each straight-line subpath cut to its runs inside `window`.
fn visible(path: &Path, ctm: Transform, period: f64, window: Window) -> Option<Path> {
    let device = |p: Point| {
        let (x, y) = (f64::from(p.x), f64::from(p.y));
        let m = |a: f32, c: f32, e: f32| f64::from(a) * x + f64::from(c) * y + f64::from(e);
        (m(ctm.sx, ctm.kx, ctm.tx), m(ctm.ky, ctm.sy, ctm.ty))
    };
    let mut out = PathBuilder::new();
    for sub in subpaths(path) {
        let curved = sub
            .iter()
            .any(|s| matches!(s, PathSegment::QuadTo(..) | PathSegment::CubicTo(..)));
        let inside = points(&sub).all(|p| window.holds(device(p)));
        if curved || inside {
            push_whole(&mut out, &sub);
        } else {
            trim(&mut out, &sub, &device, period, window);
        }
    }
    out.finish()
}

fn subpaths(path: &Path) -> Vec<Vec<PathSegment>> {
    let mut out: Vec<Vec<PathSegment>> = Vec::new();
    for seg in path.segments() {
        if matches!(seg, PathSegment::MoveTo(_)) || out.is_empty() {
            out.push(Vec::new());
        }
        if let Some(last) = out.last_mut() {
            last.push(seg);
        }
    }
    out
}

fn points(sub: &[PathSegment]) -> impl Iterator<Item = Point> + '_ {
    sub.iter().flat_map(|s| match *s {
        PathSegment::MoveTo(p) | PathSegment::LineTo(p) => vec![p],
        PathSegment::QuadTo(c, p) => vec![c, p],
        PathSegment::CubicTo(c1, c2, p) => vec![c1, c2, p],
        PathSegment::Close => Vec::new(),
    })
}

fn push_whole(out: &mut PathBuilder, sub: &[PathSegment]) {
    for seg in sub {
        match *seg {
            PathSegment::MoveTo(p) => out.move_to(p.x, p.y),
            PathSegment::LineTo(p) => out.line_to(p.x, p.y),
            PathSegment::QuadTo(c, p) => out.quad_to(c.x, c.y, p.x, p.y),
            PathSegment::CubicTo(c1, c2, p) => out.cubic_to(c1.x, c1.y, c2.x, c2.y, p.x, p.y),
            PathSegment::Close => out.close(),
        }
    }
}

/// The runs of a straight-line subpath inside `window`, each opened a whole
/// number of `period`s from the subpath's start: a run entering mid-line is
/// extended back along that line, outside the window, to the period
/// boundary. A closing segment is drawn as a line.
fn trim(
    out: &mut PathBuilder,
    sub: &[PathSegment],
    device: &impl Fn(Point) -> (f64, f64),
    period: f64,
    window: Window,
) {
    let Some(PathSegment::MoveTo(start)) = sub.first().copied() else {
        return;
    };
    let (mut last, mut along, mut open) = (start, 0.0, false);
    for seg in sub.iter().skip(1) {
        let to = match *seg {
            PathSegment::LineTo(p) => p,
            PathSegment::Close => start,
            _ => continue,
        };
        let length = distance(last, to);
        let at = |t: f64| {
            let lerp = |a: f32, b: f32| (f64::from(a) + t * f64::from(b - a)) as f32;
            (lerp(last.x, to.x), lerp(last.y, to.y))
        };
        match window.clip(device(last), device(to)) {
            Some((t0, t1)) if length > 0.0 => {
                if !open || t0 > 0.0 {
                    let back = (along + t0 * length).rem_euclid(period);
                    let (x, y) = at(t0 - back / length);
                    out.move_to(x, y);
                }
                let (x, y) = at(t1);
                out.line_to(x, y);
                open = t1 >= 1.0;
            }
            _ => open = false,
        }
        along += length;
        last = to;
    }
}

#[cfg(test)]
// Test code: a failed expectation should panic with its message.
#[allow(clippy::unwrap_used, clippy::float_cmp, clippy::indexing_slicing)]
mod tests {
    use super::*;

    fn line(x0: f32, x1: f32) -> Path {
        let mut b = PathBuilder::new();
        b.move_to(x0, 5.0);
        b.line_to(x1, 5.0);
        b.finish().unwrap()
    }

    #[test]
    fn a_run_entering_mid_line_starts_on_a_period_boundary() {
        let w = Window {
            x0: 0.0,
            y0: 0.0,
            x1: 10.0,
            y1: 10.0,
        };
        let kept = visible(&line(-1000.0, 1000.0), Transform::identity(), 3.0, w).unwrap();
        let pts: Vec<Point> = points(&subpaths(&kept)[0]).collect();
        // Enters at x = 0, 1000 units in; 1000 mod 3 = 1, so it opens at -1.
        assert_eq!((pts[0].x, pts[1].x), (-1.0, 10.0));
    }

    #[test]
    fn a_subpath_inside_the_window_is_kept_whole() {
        let w = Window {
            x0: 0.0,
            y0: 0.0,
            x1: 10.0,
            y1: 10.0,
        };
        let kept = visible(&line(1.0, 9.0), Transform::identity(), 3.0, w).unwrap();
        assert_eq!(kept, line(1.0, 9.0));
    }

    #[test]
    fn an_odd_dash_array_repeats_to_even() {
        assert_eq!(period(&[1.0]), Some((2.0, 1.0)));
        assert_eq!(period(&[1.0, 2.0]), Some((3.0, 1.0)));
        assert_eq!(period(&[]), None);
        assert_eq!(period(&[0.0, 0.0]), None);
    }
}
