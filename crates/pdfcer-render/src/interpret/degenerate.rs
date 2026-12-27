//! Zero-length subpaths under `S` (ISO 32000-1 §8.5.3.2).
//!
//! "If a subpath is degenerate (consists of a single-point closed path or of
//! two or more points at the same coordinates), the S operator shall paint it
//! only if round line caps have been specified, producing a filled circle
//! centered at the single point. If butt or projecting square line caps have
//! been specified, S shall produce no output". The rule covers subpaths, not
//! zero-length dashes, so it runs before dashing. Dropping such a subpath
//! changes no fill: it encloses no area.

use tiny_skia::{Path, PathBuilder, PathSegment, Point};

use crate::gstate::LineCap;

/// The path to paint and whether to stroke it: `path` minus its degenerate
/// subpaths when `stroke` is set under a butt or square cap. When every
/// subpath is degenerate the path comes back unchanged with `stroke` false,
/// so a fill or clip of it still behaves as before.
pub(super) fn strokable(path: Path, stroke: bool, cap: LineCap) -> (Path, bool) {
    if !stroke || matches!(cap, LineCap::Round) {
        return (path, stroke);
    }
    let subpaths = split(&path);
    if subpaths.iter().all(|s| !is_degenerate(s)) {
        return (path, stroke);
    }
    let mut b = PathBuilder::new();
    for seg in subpaths.iter().filter(|s| !is_degenerate(s)).flatten() {
        match *seg {
            PathSegment::MoveTo(p) => b.move_to(p.x, p.y),
            PathSegment::LineTo(p) => b.line_to(p.x, p.y),
            PathSegment::QuadTo(c, p) => b.quad_to(c.x, c.y, p.x, p.y),
            PathSegment::CubicTo(c1, c2, p) => b.cubic_to(c1.x, c1.y, c2.x, c2.y, p.x, p.y),
            PathSegment::Close => b.close(),
        }
    }
    match b.finish() {
        Some(kept) => (kept, true),
        None => (path, false),
    }
}

fn split(path: &Path) -> Vec<Vec<PathSegment>> {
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

/// Every point of the subpath, control points included, equals its start.
fn is_degenerate(sub: &[PathSegment]) -> bool {
    let Some(&PathSegment::MoveTo(start)) = sub.first() else {
        return false;
    };
    let same = |p: Point| p == start;
    sub.iter().all(|seg| match *seg {
        PathSegment::MoveTo(p) | PathSegment::LineTo(p) => same(p),
        PathSegment::QuadTo(c, p) => same(c) && same(p),
        PathSegment::CubicTo(c1, c2, p) => same(c1) && same(c2) && same(p),
        PathSegment::Close => true,
    })
}
