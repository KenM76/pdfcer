//! The geometry oracle's record of a painted path.

use tiny_skia::{Path, Transform};

use super::{TracedNode, TracedPath};

/// `path` as a [`TracedPath`], quadratics reduced to their end point.
pub(super) fn traced_path(path: &Path, ctm: Transform, fill: bool, stroke: bool) -> TracedPath {
    let nodes = path
        .segments()
        .map(|seg| match seg {
            tiny_skia::PathSegment::MoveTo(p) => TracedNode::Move(p.x, p.y),
            tiny_skia::PathSegment::LineTo(p) => TracedNode::Line(p.x, p.y),
            tiny_skia::PathSegment::CubicTo(a, b, c) => {
                TracedNode::Cubic(a.x, a.y, b.x, b.y, c.x, c.y)
            }
            tiny_skia::PathSegment::QuadTo(_, p) => TracedNode::Line(p.x, p.y),
            tiny_skia::PathSegment::Close => TracedNode::Close,
        })
        .collect();
    TracedPath {
        nodes,
        ctm,
        fill,
        stroke,
    }
}
