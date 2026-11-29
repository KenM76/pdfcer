//! The point probe behind [`super::StructureTree::element_at`]: during one
//! page walk, the owner of the last paint covering a point (paint order is
//! stacking order, ISO 32000-1 §8.2) and the nearest paint within a
//! tolerance.
//!
//! Geometry is in default user space. Fills use the operator's winding rule
//! (§8.5.3.3), Béziers are flattened to 16 chords, a stroke covers points
//! within half its width of the path (joins, caps and dashes are not
//! modelled), images cover their transformed unit square (§8.9.4), `sh`
//! covers the clip, and text covers its glyph cells. Clips are the walk's
//! rectangular approximation.

use std::collections::HashMap;

use pdfcer_model::object::ObjId;
use pdfcer_model::page_tree::Rect;

use super::walk::{Clip, SeqKey};

/// Who owns a piece of paint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Owner {
    /// A marked-content sequence with an `/MCID`.
    Seq(SeqKey),
    /// An indirect image XObject painted outside any such sequence (the
    /// target of an `/OBJR`, §14.7.4.3).
    Object(ObjId),
    /// Paint no structure element can own.
    Untagged,
}

type Pt = (f64, f64);

/// Chords per Bézier segment when flattening.
const BEZIER_STEPS: u32 = 16;

/// The probe state for one walk.
#[derive(Debug, Default)]
pub(super) struct Probe {
    x: f64,
    y: f64,
    tolerance: f64,
    /// Glyph cells per sequence, already filtered to those within the
    /// tolerance of the point.
    text: HashMap<SeqKey, Vec<Rect>>,
    subpaths: Vec<Vec<Pt>>,
    /// The topmost paint covering the point so far.
    pub top: Option<Owner>,
    /// The nearest paint within the tolerance; a later paint wins a tie.
    pub near: Option<(f64, Owner)>,
}

impl Probe {
    /// A probe at (`x`, `y`); a negative or non-finite `tolerance` is 0.
    /// `text` holds each sequence's glyph cells, which stand in for its
    /// text paint.
    pub(super) fn new(x: f64, y: f64, tolerance: f64, text: HashMap<SeqKey, Vec<Rect>>) -> Self {
        let tolerance = if tolerance.is_finite() {
            tolerance.max(0.0)
        } else {
            0.0
        };
        let text = text
            .into_iter()
            .map(|(k, cells)| {
                let near: Vec<Rect> = cells
                    .into_iter()
                    .filter(|c| rect_distance(*c, (x, y)) <= tolerance)
                    .collect();
                (k, near)
            })
            .filter(|(_, cells)| !cells.is_empty())
            .collect();
        Self {
            x,
            y,
            tolerance,
            text,
            ..Self::default()
        }
    }

    fn point(&self) -> Pt {
        (self.x, self.y)
    }

    /// Whether the point (grown by the tolerance for a near hit) is inside
    /// the clip.
    fn clip_admits(&self, clip: Clip, reach: f64) -> bool {
        match clip {
            Clip::Unbounded => true,
            Clip::Empty => false,
            Clip::Within(c) => rect_distance(c, self.point()) <= reach,
        }
    }

    /// Record one piece of paint at `distance` from the point (0 = covers).
    fn record(&mut self, owner: Owner, distance: f64, clip: Clip) {
        if distance <= 0.0 && self.clip_admits(clip, 0.0) {
            self.top = Some(owner);
        } else if distance <= self.tolerance
            && self.clip_admits(clip, self.tolerance)
            && self.near.is_none_or(|(d, _)| distance <= d)
        {
            self.near = Some((distance, owner));
        }
    }

    /// A path-construction operator, its points already in default user
    /// space. `m` starts a subpath; `l`, `c`, `v`, `y` extend it.
    pub(super) fn path_op(&mut self, name: &[u8], pts: &[Pt]) {
        if name == b"m" {
            if let Some(&p) = pts.first() {
                self.subpaths.push(vec![p]);
            }
            return;
        }
        let Some(current) = self.subpaths.last().and_then(|s| s.last()).copied() else {
            return;
        };
        let curve = match (name, pts) {
            (b"l", [p]) => {
                self.extend(&[*p]);
                return;
            }
            (b"c", [a, b, p]) => [current, *a, *b, *p],
            (b"v", [b, p]) => [current, current, *b, *p],
            (b"y", [a, p]) => [current, *a, *p, *p],
            _ => return,
        };
        let flat: Vec<Pt> = (1..=BEZIER_STEPS)
            .map(|i| cubic(curve, f64::from(i) / f64::from(BEZIER_STEPS)))
            .collect();
        self.extend(&flat);
    }

    fn extend(&mut self, pts: &[Pt]) {
        if let Some(s) = self.subpaths.last_mut() {
            s.extend_from_slice(pts);
        }
    }

    /// `h`: close the current subpath.
    pub(super) fn close(&mut self) {
        if let Some(s) = self.subpaths.last_mut()
            && let (Some(&first), Some(&last)) = (s.first(), s.last())
            && first != last
        {
            s.push(first);
        }
    }

    /// `re`: a closed four-corner subpath.
    pub(super) fn rect(&mut self, corners: [Pt; 4]) {
        let [a, b, c, d] = corners;
        self.subpaths.push(vec![a, b, c, d, a]);
    }

    /// A path-painting operator. `half` is half the stroke width in default
    /// user space; `close` closes every subpath first (`s`, `b`, `b*`).
    pub(super) fn paint_path(&mut self, paint: PathPaint, owner: Owner, clip: Clip) {
        let subpaths = std::mem::take(&mut self.subpaths);
        if subpaths.is_empty() || !(paint.fill || paint.stroke) {
            return;
        }
        let p = self.point();
        let mut distance = f64::INFINITY;
        if paint.fill {
            let inside = if paint.even_odd {
                !crossings(&subpaths, p).is_multiple_of(2)
            } else {
                winding(&subpaths, p) != 0
            };
            distance = if inside {
                0.0
            } else {
                edge_distance(&subpaths, p, true)
            };
        }
        if paint.stroke {
            let edge = edge_distance(&subpaths, p, paint.close);
            distance = distance.min((edge - paint.half).max(0.0));
            if edge <= paint.half {
                distance = 0.0;
            }
        }
        self.record(owner, distance, clip);
    }

    /// The current path is discarded (`n` without a fill, or a form
    /// boundary).
    pub(super) fn clear_path(&mut self) {
        self.subpaths.clear();
    }

    /// An image: the unit square under `ctm` (§8.9.4).
    pub(super) fn quad(&mut self, corners: [Pt; 4], owner: Owner, clip: Clip) {
        let [a, b, c, d] = corners;
        let ring = vec![a, b, c, d, a];
        let p = self.point();
        let rings = [ring];
        let distance = if winding(&rings, p) != 0 {
            0.0
        } else {
            edge_distance(&rings, p, true)
        };
        self.record(owner, distance, clip);
    }

    /// `sh`: paint filling `area`.
    pub(super) fn area(&mut self, area: Rect, owner: Owner, clip: Clip) {
        let distance = rect_distance(area, self.point());
        self.record(owner, distance, clip);
    }

    /// A text-showing operator in sequence `key`: the sequence's glyph cells
    /// near the point count at this position in the paint order.
    pub(super) fn text(&mut self, key: Option<SeqKey>, clip: Clip) {
        let Some(key) = key else {
            return;
        };
        let Some(cells) = self.text.get(&key) else {
            return;
        };
        let p = self.point();
        let distance = cells
            .iter()
            .map(|c| rect_distance(*c, p))
            .fold(f64::INFINITY, f64::min);
        self.record(Owner::Seq(key), distance, clip);
    }
}

/// How a path is painted.
#[derive(Debug, Clone, Copy)]
pub(super) struct PathPaint {
    pub fill: bool,
    pub stroke: bool,
    pub even_odd: bool,
    pub close: bool,
    pub half: f64,
}

fn cubic([p0, p1, p2, p3]: [Pt; 4], t: f64) -> Pt {
    let u = 1.0 - t;
    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    (
        a * p0.0 + b * p1.0 + c * p2.0 + d * p3.0,
        a * p0.1 + b * p1.1 + c * p2.1 + d * p3.1,
    )
}

/// Each subpath's edges; `closed` adds the closing edge.
fn edges(subpaths: &[Vec<Pt>], closed: bool) -> impl Iterator<Item = (Pt, Pt)> + '_ {
    subpaths.iter().flat_map(move |s| {
        let closing = match (closed, s.first(), s.last()) {
            (true, Some(&f), Some(&l)) if f != l => Some((l, f)),
            _ => None,
        };
        s.windows(2)
            .filter_map(|w| match w {
                [a, b] => Some((*a, *b)),
                _ => None,
            })
            .chain(closing)
    })
}

/// Nonzero winding number of the implicitly closed subpaths about `p`.
fn winding(subpaths: &[Vec<Pt>], p: Pt) -> i32 {
    let mut w = 0;
    for (a, b) in edges(subpaths, true) {
        if a.1 <= p.1 {
            if b.1 > p.1 && side(a, b, p) > 0.0 {
                w += 1;
            }
        } else if b.1 <= p.1 && side(a, b, p) < 0.0 {
            w -= 1;
        }
    }
    w
}

/// Edge crossings of a ray from `p` (the even-odd count).
fn crossings(subpaths: &[Vec<Pt>], p: Pt) -> u32 {
    let mut n = 0;
    for (a, b) in edges(subpaths, true) {
        if (a.1 > p.1) != (b.1 > p.1) {
            let x = a.0 + (p.1 - a.1) * (b.0 - a.0) / (b.1 - a.1);
            if x > p.0 {
                n += 1;
            }
        }
    }
    n
}

fn side(a: Pt, b: Pt, p: Pt) -> f64 {
    (b.0 - a.0) * (p.1 - a.1) - (p.0 - a.0) * (b.1 - a.1)
}

fn edge_distance(subpaths: &[Vec<Pt>], p: Pt, closed: bool) -> f64 {
    let lone = subpaths
        .iter()
        .filter(|s| s.len() == 1)
        .filter_map(|s| s.first())
        .map(|q| (q.0 - p.0).hypot(q.1 - p.1));
    edges(subpaths, closed)
        .map(|(a, b)| segment_distance(a, b, p))
        .chain(lone)
        .fold(f64::INFINITY, f64::min)
}

fn segment_distance(a: Pt, b: Pt, p: Pt) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (a.0 + t * dx - p.0).hypot(a.1 + t * dy - p.1)
}

/// Distance from `p` to `r` (0 inside or on the edge).
pub(super) fn rect_distance(r: Rect, p: Pt) -> f64 {
    let dx = (r.llx - p.0).max(p.0 - r.urx).max(0.0);
    let dy = (r.lly - p.1).max(p.1 - r.ury).max(0.0);
    dx.hypot(dy)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square() -> Vec<Pt> {
        vec![(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]
    }

    #[test]
    fn winding_rules_differ_on_a_doubled_square() {
        let twice = vec![square(), square()];
        assert_eq!(winding(&twice, (5.0, 5.0)), 2);
        assert_eq!(crossings(&twice, (5.0, 5.0)) % 2, 0);
        assert_eq!(winding(&twice, (15.0, 5.0)), 0);
    }

    #[test]
    fn a_segment_distance_clamps_to_its_ends() {
        assert!((segment_distance((0.0, 0.0), (10.0, 0.0), (5.0, 3.0)) - 3.0).abs() < 1e-9);
        assert!((segment_distance((0.0, 0.0), (10.0, 0.0), (13.0, 4.0)) - 5.0).abs() < 1e-9);
    }

    #[test]
    fn a_later_covering_paint_is_on_top() {
        let a = Owner::Seq((crate::text_extract::ContentStreamRef::Page, 1));
        let b = Owner::Seq((crate::text_extract::ContentStreamRef::Page, 2));
        let mut probe = Probe::new(5.0, 5.0, 0.0, HashMap::new());
        let fill = PathPaint {
            fill: true,
            stroke: false,
            even_odd: false,
            close: false,
            half: 0.0,
        };
        probe.subpaths.push(square());
        probe.paint_path(fill, a, Clip::Unbounded);
        probe.subpaths.push(square());
        probe.paint_path(fill, b, Clip::Unbounded);
        assert_eq!(probe.top, Some(b));
        probe.subpaths.push(square());
        probe.paint_path(fill, a, Clip::Empty);
        assert_eq!(probe.top, Some(b), "clipped-away paint is not on top");
    }
}
