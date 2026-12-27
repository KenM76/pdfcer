//! Miter joins at near-reversals, which tiny-skia always bevels.
//!
//! ISO 32000-1 §8.4.3.4 (join 0) extends the outer edges until they meet;
//! §8.4.3.5 converts the join to a bevel only when `1 / sin(φ/2)` exceeds the
//! miter limit, with `φ` measured in user space. tiny-skia's stroker treats a
//! turn with `1 + cos θ ≤ 1/4096` (θ between the two tangents) as "nearly
//! 180°" and bevels it whatever the limit, so a large `M` (e.g. 600, admitting
//! ratios up to 600) loses a tip that can reach far across the page. This
//! module adds exactly that tip — the triangle beyond the bevel edge — to the
//! outline, oriented to the outline's own winding so the non-zero fill unions
//! rather than cancels.

use tiny_skia::{LineJoin, Path, PathBuilder, PathSegment, Point, Stroke};

/// tiny-skia's `SCALAR_NEARLY_ZERO`, the threshold of its `Nearly180` case.
const NEARLY_180: f32 = 1.0 / 4096.0;

/// `outline` (the stroke of `centre`, user space) plus every miter tip
/// tiny-skia dropped at a near-reversal the miter limit admits.
pub(crate) fn add_reversal_miters(centre: &Path, outline: Path, stroke: &Stroke) -> Path {
    if stroke.line_join != LineJoin::Miter {
        return outline;
    }
    let tips = reversal_tips(centre, stroke.width / 2.0, stroke.miter_limit);
    if tips.is_empty() {
        return outline;
    }
    let mut pb = PathBuilder::new();
    pb.push_path(&outline);
    let mut added = false;
    for tip in tips {
        let w = winding(&outline, tip.probe);
        if w == 0 {
            continue;
        }
        let [a, t, b] = tip.corners;
        let centroid = Point::from_xy((a.x + t.x + b.x) / 3.0, (a.y + t.y + b.y) / 3.0);
        let tri = [a, t, b];
        let own = winding_of_polygon(&tri, centroid);
        let ordered = if own.signum() == w.signum() {
            tri
        } else {
            [b, t, a]
        };
        pb.move_to(ordered[0].x, ordered[0].y);
        pb.line_to(ordered[1].x, ordered[1].y);
        pb.line_to(ordered[2].x, ordered[2].y);
        pb.close();
        added = true;
    }
    if !added {
        return outline;
    }
    pb.finish().unwrap_or(outline)
}

/// One missing tip: the bevel corners `A`, `B` and the miter point `T` as
/// `[A, T, B]`, and a point inside the stroke body next to the join.
struct Tip {
    corners: [Point; 3],
    probe: Point,
}

/// A non-degenerate centreline segment's end points and end tangents.
#[derive(Clone, Copy)]
struct Seg {
    start: Point,
    end: Point,
    t_start: Point,
    t_end: Point,
}

fn reversal_tips(centre: &Path, radius: f32, limit: f32) -> Vec<Tip> {
    let mut tips = Vec::new();
    if radius.is_nan() || radius <= 0.0 {
        return tips;
    }
    for_each_contour(centre, |segs, closed| {
        let wrap = segs.first().filter(|_| closed && segs.len() > 1);
        let next = segs.iter().skip(1).chain(wrap);
        for (&s1, &s2) in segs.iter().zip(next) {
            if let Some(tip) = tip_at(s1, s2, radius, limit) {
                tips.push(tip);
            }
        }
    });
    tips
}

/// The tip at the join `s1 → s2`, when tiny-skia bevels it and §8.4.3.5
/// would not.
fn tip_at(s1: Seg, s2: Seg, radius: f32, limit: f32) -> Option<Tip> {
    let d1 = unit(s1.t_end)?;
    let d2 = unit(s2.t_start)?;
    let one_plus_dot = 1.0 + (d1.x * d2.x + d1.y * d2.y);
    if one_plus_dot > NEARLY_180 {
        return None;
    }
    // sin(φ/2) with φ the angle between the segments (§8.4.3.5, Figure 15).
    let sin_half = (one_plus_dot.max(0.0) / 2.0).sqrt();
    if sin_half <= 0.0 || 1.0 / sin_half > limit {
        return None;
    }
    let u = unit(Point::from_xy(d1.x - d2.x, d1.y - d2.y))?;
    let outward = |d: Point| {
        let n = Point::from_xy(-d.y, d.x);
        if n.x * u.x + n.y * u.y < 0.0 {
            Point::from_xy(-n.x, -n.y)
        } else {
            n
        }
    };
    let v = s1.end;
    let (n1, n2) = (outward(d1), outward(d2));
    let miter = radius / sin_half;
    let a = Point::from_xy(v.x + n1.x * radius, v.y + n1.y * radius);
    let b = Point::from_xy(v.x + n2.x * radius, v.y + n2.y * radius);
    let t = Point::from_xy(v.x + u.x * miter, v.y + u.y * miter);
    let back = 0.5
        * radius
            .min(dist(s1.start, s1.end))
            .min(dist(s2.start, s2.end));
    let probe = Point::from_xy(v.x - u.x * back, v.y - u.y * back);
    Some(Tip {
        corners: [a, t, b],
        probe,
    })
}

/// Call `f` with each contour's non-degenerate segments and whether it is
/// closed. One buffer serves every contour: a fine dash yields millions.
fn for_each_contour(path: &Path, mut f: impl FnMut(&[Seg], bool)) {
    let mut segs: Vec<Seg> = Vec::new();
    let (mut start, mut cur) = (Point::zero(), Point::zero());
    let push = |segs: &mut Vec<Seg>, p0: Point, ctrl: &[Point], p1: Point| {
        let ts = ctrl
            .iter()
            .chain([&p1])
            .map(|c| sub(*c, p0))
            .find(|d| nonzero(*d));
        let te = ctrl
            .iter()
            .rev()
            .chain([&p0])
            .map(|c| sub(p1, *c))
            .find(|d| nonzero(*d));
        if let (Some(t_start), Some(t_end)) = (ts, te) {
            segs.push(Seg {
                start: p0,
                end: p1,
                t_start,
                t_end,
            });
        }
    };
    for seg in path.segments() {
        match seg {
            PathSegment::MoveTo(p) => {
                if !segs.is_empty() {
                    f(&segs, false);
                    segs.clear();
                }
                (start, cur) = (p, p);
            }
            PathSegment::LineTo(p) => {
                push(&mut segs, cur, &[], p);
                cur = p;
            }
            PathSegment::QuadTo(c, p) => {
                push(&mut segs, cur, &[c], p);
                cur = p;
            }
            PathSegment::CubicTo(c1, c2, p) => {
                push(&mut segs, cur, &[c1, c2], p);
                cur = p;
            }
            PathSegment::Close => {
                push(&mut segs, cur, &[], start);
                if !segs.is_empty() {
                    f(&segs, true);
                    segs.clear();
                }
                cur = start;
            }
        }
    }
    if !segs.is_empty() {
        f(&segs, false);
    }
}

/// Non-zero winding number of `path` (every contour implicitly closed) at
/// `p`; curves are flattened coarsely, which is enough for a sign.
fn winding(path: &Path, p: Point) -> i32 {
    let mut w = 0;
    let (mut start, mut cur) = (Point::zero(), Point::zero());
    let mut edge = |a: Point, b: Point| w += crossing(a, b, p);
    for seg in path.segments() {
        match seg {
            PathSegment::MoveTo(q) => {
                edge(cur, start);
                (start, cur) = (q, q);
            }
            PathSegment::LineTo(q) => {
                edge(cur, q);
                cur = q;
            }
            PathSegment::QuadTo(c, q) => {
                let mut prev = cur;
                for k in 1..=8 {
                    let t = k as f32 / 8.0;
                    let m = 1.0 - t;
                    let n = Point::from_xy(
                        m * m * cur.x + 2.0 * m * t * c.x + t * t * q.x,
                        m * m * cur.y + 2.0 * m * t * c.y + t * t * q.y,
                    );
                    edge(prev, n);
                    prev = n;
                }
                cur = q;
            }
            PathSegment::CubicTo(c1, c2, q) => {
                let mut prev = cur;
                for k in 1..=8 {
                    let t = k as f32 / 8.0;
                    let m = 1.0 - t;
                    let (b0, b1, b2, b3) = (m * m * m, 3.0 * m * m * t, 3.0 * m * t * t, t * t * t);
                    let n = Point::from_xy(
                        b0 * cur.x + b1 * c1.x + b2 * c2.x + b3 * q.x,
                        b0 * cur.y + b1 * c1.y + b2 * c2.y + b3 * q.y,
                    );
                    edge(prev, n);
                    prev = n;
                }
                cur = q;
            }
            PathSegment::Close => {
                edge(cur, start);
                cur = start;
            }
        }
    }
    edge(cur, start);
    w
}

fn winding_of_polygon(poly: &[Point; 3], p: Point) -> i32 {
    let [a, b, c] = *poly;
    crossing(a, b, p) + crossing(b, c, p) + crossing(c, a, p)
}

/// Signed crossing of edge `a → b` with the rightward ray from `p`.
fn crossing(a: Point, b: Point, p: Point) -> i32 {
    let side = (b.x - a.x) * (p.y - a.y) - (p.x - a.x) * (b.y - a.y);
    if a.y <= p.y {
        i32::from(b.y > p.y && side > 0.0)
    } else {
        -i32::from(b.y <= p.y && side < 0.0)
    }
}

fn sub(a: Point, b: Point) -> Point {
    Point::from_xy(a.x - b.x, a.y - b.y)
}

fn nonzero(d: Point) -> bool {
    d.x != 0.0 || d.y != 0.0
}

fn dist(a: Point, b: Point) -> f32 {
    (a.x - b.x).hypot(a.y - b.y)
}

fn unit(d: Point) -> Option<Point> {
    let len = d.x.hypot(d.y);
    (len > 0.0 && len.is_finite()).then(|| Point::from_xy(d.x / len, d.y / len))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use tiny_skia::{FillRule, Paint, Pixmap, Transform};

    /// The arena shape: a turn back by ~0.38° (ratio ≈ 300), stroked 160
    /// wide, whose miter tip reaches the right half of a 200-unit page.
    fn reversal(limit: f32) -> Pixmap {
        let mut pb = PathBuilder::new();
        pb.move_to(-2060.0, 93.333_3);
        pb.line_to(-60.0, 100.0);
        pb.line_to(-2060.0, 106.666_7);
        let centre = pb.finish().unwrap();
        let stroke = Stroke {
            width: 160.0,
            miter_limit: limit,
            line_join: LineJoin::Miter,
            ..Stroke::default()
        };
        let outline = crate::device_clip::stroke_outline(&centre, &stroke, Transform::identity())
            .expect("an outline");
        let mut px = Pixmap::new(200, 200).unwrap();
        let mut paint = Paint::default();
        paint.set_color_rgba8(0, 0, 0, 255);
        px.fill_path(
            &outline,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
        px
    }

    fn alpha_at(px: &Pixmap, x: u32, y: u32) -> u8 {
        px.pixel(x, y).unwrap().alpha()
    }

    #[test]
    fn a_near_reversal_within_the_miter_limit_gets_its_tip() {
        let px = reversal(600.0);
        assert_eq!(alpha_at(&px, 100, 100), 255, "tip covers the page centre");
        assert_eq!(alpha_at(&px, 150, 100), 255);
        assert_eq!(
            alpha_at(&px, 100, 10),
            0,
            "the wedge ends at the outer edges"
        );
    }

    #[test]
    fn a_near_reversal_beyond_the_miter_limit_stays_bevelled() {
        let px = reversal(150.0);
        assert_eq!(alpha_at(&px, 100, 100), 0);
    }

    #[test]
    fn an_ordinary_sharp_join_is_left_to_tiny_skia() {
        let mut pb = PathBuilder::new();
        pb.move_to(0.0, 0.0);
        pb.line_to(10.0, 0.0);
        pb.line_to(0.0, 1.0);
        let centre = pb.finish().unwrap();
        let tips = reversal_tips(&centre, 2.0, 1000.0);
        assert!(tips.is_empty());
    }
}
