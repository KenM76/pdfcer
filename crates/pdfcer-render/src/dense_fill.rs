//! Coverage of a path with very many edges, by sample counting.
//!
//! A scanline rasteriser keeps its active edges sorted by `x`, which costs
//! the square of the number of edges that cross one another on a row. Here
//! every edge adds its winding step at the sample where it crosses each
//! sample row, and a running sum along the row gives the winding number at
//! every sample (ISO 32000-2 §8.5.3.3.2 and §8.5.3.3.3), so the cost is the number of
//! crossings whatever their order.
//!
//! Sample ownership is half-open: an edge counts
//! for the samples at or right of it, on rows from its top (inclusive) to
//! its bottom (exclusive), so shapes that share an edge neither overlap nor
//! leave a gap.

use tiny_skia::{FillRule, Mask, Paint, Path, PathSegment, PixmapMut, Point, Rect, Transform};

/// A device path with at least this many points is filled by [`coverage`].
pub(crate) const DENSE_PATH_POINTS: usize = 1 << 18;

/// Sample rows and columns per pixel when anti-aliasing.
const ROWS: usize = 4;
const COLS: usize = 16;

/// Pixel rows resolved together; bounds the winding buffer.
const BAND: usize = 8;

/// Flattening tolerance for curves, in pixels.
const TOLERANCE: f32 = 0.05;

/// Fill `path` (device space) into `pixmap` from its [`coverage`], under
/// `clip`. False, with nothing drawn, when the raster or the clip cannot
/// take it.
pub(crate) fn fill(
    pixmap: &mut PixmapMut<'_>,
    path: &Path,
    paint: &Paint<'_>,
    rule: FillRule,
    clip: Option<&Mask>,
) -> bool {
    let (w, h) = (pixmap.width(), pixmap.height());
    if clip.is_some_and(|c| (c.width(), c.height()) != (w, h)) {
        return false;
    }
    #[allow(clippy::cast_precision_loss)] // a raster edge
    let (Some(mut cover), Some(all)) = (
        coverage(path, rule, paint.anti_alias, w, h),
        Rect::from_xywh(0.0, 0.0, w as f32, h as f32),
    ) else {
        return false;
    };
    if let Some(clip) = clip {
        for (c, &k) in cover.data_mut().iter_mut().zip(clip.data()) {
            #[allow(clippy::cast_possible_truncation)] // at most 255
            let v = ((u32::from(*c) * u32::from(k) + 127) / 255) as u8;
            *c = v;
        }
    }
    pixmap.fill_rect(all, paint, Transform::identity(), Some(&cover));
    true
}

/// A non-horizontal line, top to bottom, with the winding step it carries.
#[derive(Clone, Copy)]
struct Edge {
    x: f32,
    top: f32,
    bottom: f32,
    /// `dx/dy`.
    slope: f32,
    step: i32,
}

/// The coverage of `path` (device space) on a `width` × `height` raster:
/// 255 where every sample of a pixel is inside. `None` when the raster has
/// no area. Without `anti_alias` the one sample is the pixel centre.
pub(crate) fn coverage(
    path: &Path,
    rule: FillRule,
    anti_alias: bool,
    width: u32,
    height: u32,
) -> Option<Mask> {
    let mut mask = Mask::new(width, height)?;
    let (rows, cols) = if anti_alias { (ROWS, COLS) } else { (1, 1) };
    let (w, h) = (width as usize, height as usize);
    let mut edges = edges_of(path, h);
    // By first band only: the sweep below needs no finer order, and few
    // distinct keys sort in near-linear time.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    edges.sort_unstable_by_key(|e| (e.top.max(0.0) as usize) / BAND);
    let stride = w * cols + 1;
    let mut winding = vec![0i32; stride * BAND * rows];
    let mut active: Vec<Edge> = Vec::new();
    let mut next = 0;
    for band in (0..h).step_by(BAND) {
        let band_rows = BAND.min(h - band) * rows;
        #[allow(clippy::cast_precision_loss)] // a row index
        let bottom = (band + BAND) as f32;
        let entering = edges.get(next..).unwrap_or_default();
        let n = entering.iter().take_while(|e| e.top < bottom).count();
        active.extend(entering.iter().take(n));
        next += n;
        if active.is_empty() {
            continue;
        }
        let steps = winding.get_mut(..stride * band_rows)?;
        steps.fill(0);
        for e in &active {
            deposit(e, band * rows, band_rows, rows, cols, stride, steps);
        }
        active.retain(|e| e.bottom > bottom);
        resolve(steps, band, rows, cols, rule, &mut mask);
    }
    Some(mask)
}

/// Add `e`'s step at the sample it crosses on each sample row of the band
/// that starts at sample row `first`.
fn deposit(
    e: &Edge,
    first: usize,
    band_rows: usize,
    rows: usize,
    cols: usize,
    stride: usize,
    winding: &mut [i32],
) {
    #![allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    let (rows_f, cols_f) = (rows as f32, cols as f32);
    // Sample row `r` is at y = (r + 0.5) / rows; the rows with
    // top <= y < bottom are r in [ceil(top*rows - 0.5), ceil(bottom*rows - 0.5)).
    let lo = (e.top * rows_f - 0.5).ceil().max(first as f32) as usize;
    let hi = ((e.bottom * rows_f - 0.5).ceil().max(0.0) as usize).min(first + band_rows);
    for r in lo..hi {
        let y = (r as f32 + 0.5) / rows_f;
        let x = e.x + (y - e.top) * e.slope;
        // The first sample at or right of x: centres are (c + 0.5) / cols.
        let c = (x * cols_f - 0.5).ceil().clamp(0.0, (stride - 1) as f32) as usize;
        if let Some(cell) = winding.get_mut((r - first) * stride + c) {
            *cell += e.step;
        }
    }
}

/// Turn the band's winding steps into coverage for its pixel rows.
fn resolve(
    winding: &[i32],
    band: usize,
    rows: usize,
    cols: usize,
    rule: FillRule,
    mask: &mut Mask,
) {
    let w = mask.width() as usize;
    let stride = w * cols + 1;
    let full = rows * cols;
    let mut counts = vec![0u32; w];
    for (i, block) in winding.chunks(stride * rows).enumerate() {
        counts.fill(0);
        for row in block.chunks(stride) {
            let mut sum = 0i32;
            for (count, samples) in counts.iter_mut().zip(row.chunks(cols)) {
                for step in samples {
                    sum += step;
                    let inside = match rule {
                        FillRule::Winding => sum != 0,
                        FillRule::EvenOdd => sum & 1 != 0,
                    };
                    *count += u32::from(inside);
                }
            }
        }
        let Some(out) = mask.data_mut().get_mut((band + i) * w..(band + i + 1) * w) else {
            return;
        };
        for (o, &c) in out.iter_mut().zip(&counts) {
            #[allow(clippy::cast_possible_truncation)] // at most 255
            let v = ((c * 255 + (full as u32) / 2) / full as u32) as u8;
            *o = v;
        }
    }
}

/// `path`'s edges that reach rows `0..height`, curves flattened and every
/// contour closed.
fn edges_of(path: &Path, height: usize) -> Vec<Edge> {
    let mut out = Vec::with_capacity(path.len());
    #[allow(clippy::cast_precision_loss)] // a row count
    let height = height as f32;
    let mut push = |a: Point, b: Point| {
        let (top, bottom, step) = if a.y < b.y { (a, b, 1) } else { (b, a, -1) };
        if top.y == bottom.y || bottom.y <= 0.0 || top.y >= height {
            return;
        }
        if !(top.x.is_finite() && bottom.x.is_finite() && top.y.is_finite() && bottom.y.is_finite())
        {
            return;
        }
        out.push(Edge {
            x: top.x,
            top: top.y,
            bottom: bottom.y,
            slope: (bottom.x - top.x) / (bottom.y - top.y),
            step,
        });
    };
    let (mut start, mut last) = (Point::zero(), Point::zero());
    for seg in path.segments() {
        match seg {
            PathSegment::MoveTo(p) => {
                push(last, start);
                (start, last) = (p, p);
            }
            PathSegment::LineTo(p) => {
                push(last, p);
                last = p;
            }
            PathSegment::QuadTo(c, p) => {
                let from = last;
                flatten(deviation(&[from, c, p]), |t| quad(from, c, p, t), &mut push);
                last = p;
            }
            PathSegment::CubicTo(c1, c2, p) => {
                let from = last;
                flatten(
                    deviation(&[from, c1, c2, p]),
                    |t| cubic(from, c1, c2, p, t),
                    &mut push,
                );
                last = p;
            }
            PathSegment::Close => {
                push(last, start);
                last = start;
            }
        }
    }
    push(last, start);
    out
}

/// How far a curve's control polygon strays from its chord.
fn deviation(points: &[Point]) -> f32 {
    let (Some(&a), Some(&b)) = (points.first(), points.last()) else {
        return 0.0;
    };
    points
        .get(1..points.len().saturating_sub(1))
        .unwrap_or_default()
        .iter()
        .map(|p| (p.x - (a.x + b.x) / 2.0).abs() + (p.y - (a.y + b.y) / 2.0).abs())
        .fold(0.0, f32::max)
}

/// Emit a curve as chords short enough to stay within [`TOLERANCE`].
fn flatten(deviation: f32, at: impl Fn(f32) -> Point, push: &mut impl FnMut(Point, Point)) {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let n = ((deviation / TOLERANCE).sqrt().ceil() as usize).clamp(1, 1024);
    let mut prev = at(0.0);
    for i in 1..=n {
        #[allow(clippy::cast_precision_loss)] // at most 1024
        let p = at(i as f32 / n as f32);
        push(prev, p);
        prev = p;
    }
}

fn lerp(a: Point, b: Point, t: f32) -> Point {
    Point::from_xy(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
}

fn quad(a: Point, c: Point, b: Point, t: f32) -> Point {
    lerp(lerp(a, c, t), lerp(c, b, t), t)
}

fn cubic(a: Point, c1: Point, c2: Point, b: Point, t: f32) -> Point {
    let (p, q, r) = (lerp(a, c1, t), lerp(c1, c2, t), lerp(c2, b, t));
    lerp(lerp(p, q, t), lerp(q, r, t), t)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use tiny_skia::{PathBuilder, Rect};

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Path {
        PathBuilder::from_rect(Rect::from_xywh(x, y, w, h).unwrap())
    }

    #[test]
    fn a_pixel_aligned_rectangle_is_exactly_covered() {
        let m = coverage(&rect(2.0, 3.0, 4.0, 5.0), FillRule::Winding, true, 10, 20).unwrap();
        for y in 0..20u32 {
            for x in 0..10u32 {
                let inside = (2..6).contains(&x) && (3..8).contains(&y);
                assert_eq!(
                    m.data()[(y * 10 + x) as usize],
                    if inside { 255 } else { 0 }
                );
            }
        }
    }

    #[test]
    fn a_half_covered_pixel_is_half() {
        let m = coverage(&rect(0.5, 0.0, 1.0, 1.0), FillRule::Winding, true, 2, 1).unwrap();
        assert_eq!(m.data(), &[128, 128]);
    }

    #[test]
    fn the_same_contour_twice_counts_once_under_nonzero_and_cancels_under_even_odd() {
        let mut pb = PathBuilder::new();
        for _ in 0..2 {
            pb.push_rect(Rect::from_xywh(0.0, 0.0, 2.0, 2.0).unwrap());
        }
        let path = pb.finish().unwrap();
        let nz = coverage(&path, FillRule::Winding, true, 2, 2).unwrap();
        assert_eq!(nz.data(), &[255; 4]);
        let eo = coverage(&path, FillRule::EvenOdd, true, 2, 2).unwrap();
        assert_eq!(eo.data(), &[0; 4]);
    }

    #[test]
    fn an_open_contour_is_closed_and_a_curve_is_filled() {
        let mut pb = PathBuilder::new();
        pb.move_to(0.0, 0.0);
        pb.line_to(8.0, 0.0);
        pb.line_to(8.0, 8.0);
        pb.line_to(0.0, 8.0);
        pb.move_to(10.0, 16.0);
        pb.quad_to(14.0, 8.0, 18.0, 16.0);
        let m = coverage(&pb.finish().unwrap(), FillRule::Winding, false, 20, 17).unwrap();
        assert_eq!(m.data()[4 * 20 + 4], 255);
        assert_eq!(m.data()[14 * 20 + 14], 255, "under the arch");
        assert_eq!(m.data()[9 * 20 + 14], 0, "above the arch");
        assert_eq!(m.data()[4 * 20 + 14], 0);
    }

    #[test]
    fn geometry_left_of_the_raster_still_sets_the_winding() {
        let m = coverage(&rect(-5.0, 0.0, 6.0, 1.0), FillRule::Winding, true, 3, 1).unwrap();
        assert_eq!(m.data(), &[255, 0, 0]);
    }
}
