//! The interpreter side of the page-wide coverage ceiling
//! ([`crate::page_budget::COVERAGE_PER_CANVAS`], ARCHITECTURE.md §10.1).
//! Each fill, stroke, shading and image is charged the device area it can
//! reach before it paints. Past the ceiling, paints are drawn without edge
//! anti-aliasing and counted in `Diagnostics::content_approximated`; past
//! [`crate::page_budget::REDUCED_COVERAGE_FACTOR`] times it, everything left
//! on the page is skipped and counted in `Diagnostics::content_truncated`.

use pdfcer_model::content::Operation;
use tiny_skia::{FillRule, Path, PathSegment, Rect, Transform};

use super::Interpreter;
use crate::canvas::Canvas;
use crate::limits_reached::Limit;
use crate::mesh::reduced::MESH_REDUCED_NOTE;
use crate::mesh::walk::MESH_COARSE_NOTE;
use crate::page_budget::{
    BLENDED_PAINT_WEIGHT, Fidelity, HARD_COVERAGE_NOTE, MeshMeter, REDUCED_COVERAGE_NOTE, Refusal,
};
use crate::shading::function_based::{
    FUNCTION_COARSE_NOTE, FUNCTION_FAILED_NOTE, FUNCTION_STEP_CAP_NOTE,
};

impl<'a> Interpreter<'a> {
    /// Charge a paint whose device-space bounds are `bounds` (`None`: the
    /// whole clip) and whose painted area cannot exceed `cap` pixels.
    /// `fill` and `stroke` say which alphas apply; a fill-only paint (`sh`,
    /// an image) passes `fill` alone. Returns `true` when the paint must be
    /// skipped. A paint past the ceiling turns edge anti-aliasing off for
    /// the rest of this stream: every later charge is past it too.
    pub(super) fn coverage_spent(
        &mut self,
        bounds: Option<Rect>,
        cap: Option<u64>,
        (fill, stroke): (bool, bool),
        canvas: &Canvas<'_>,
    ) -> bool {
        let (w, h) = (canvas.width(), canvas.height());
        let area = reach(bounds, w, h, self.gs.current.clip_bbox);
        let area = cap.map_or(area, |c| area.min(c));
        let area = area.saturating_mul(self.paint_weight(fill, stroke));
        match self.budget.cover_tiered(area, u64::from(w) * u64::from(h)) {
            Some(Fidelity::Full) => false,
            Some(Fidelity::Reduced) => {
                self.edge_aa = false;
                self.diag.content_approximated += 1;
                self.diag.cut(Limit::Coverage, REDUCED_COVERAGE_NOTE);
                false
            }
            None => {
                self.diag.content_truncated += 1;
                self.diag.cut(Limit::Coverage, HARD_COVERAGE_NOTE);
                true
            }
        }
    }

    /// [`Self::coverage_spent`] for a path painted under `ctm`. A stroke is
    /// charged no more than its device length times its width, so long
    /// diagonal hairlines are not charged for their whole bounding box.
    pub(super) fn path_coverage_spent(
        &mut self,
        path: &Path,
        ctm: Transform,
        fill: bool,
        stroke: bool,
        canvas: &Canvas<'_>,
    ) -> bool {
        // `n` paints nothing; CAD exporters set a page-sized clip with it
        // before every stroke.
        if !fill && !stroke {
            return false;
        }
        let width = stroke.then(|| device_width(self.gs.current.line_width, ctm));
        let pad = width.unwrap_or(0.0) / 2.0 + 1.0;
        let bounds = padded_device(path.bounds(), ctm, pad);
        let cap = match width {
            Some(w) if !fill => Some(stroke_area(path, ctm, w)),
            Some(_) => None,
            None => direct_fill_charge(self, path, ctm, fill, canvas),
        };
        self.coverage_spent(bounds, cap, (fill, stroke), canvas)
    }

    /// The `sh` operator, with its mesh charged to the page's ceiling.
    pub(super) fn shading_operator(&mut self, op: &Operation<'_>, canvas: &mut Canvas<'_>) {
        let meter = self.mesh_meter(canvas);
        let before = self.cuts();
        self.shading_operator_metered(op, canvas, meter);
        self.note_mesh_cuts(before);
    }

    /// Fill or stroke `path` with the current pattern, with a shading
    /// pattern's mesh charged to the page's ceiling. Returns whether the
    /// pattern painted.
    pub(super) fn paint_with_pattern(
        &mut self,
        path: &Path,
        rule: FillRule,
        ctm: Transform,
        stroking: bool,
        canvas: &mut Canvas<'_>,
    ) -> bool {
        let meter = self.mesh_meter(canvas);
        let before = self.cuts();
        // §8.7.3.1: an inherited pattern anchors to the stream that named it.
        let own = self.base_ctm64;
        let home = self.color.pattern_home(stroking).map_or(own, |h| h.base);
        self.base_ctm64 = home;
        let painted = self.paint_with_pattern_metered((path, rule, ctm, stroking), canvas, meter);
        self.base_ctm64 = own;
        self.note_mesh_cuts(before);
        painted
    }

    fn mesh_meter(&self, canvas: &Canvas<'_>) -> MeshMeter<'a> {
        let pixels = u64::from(canvas.width()) * u64::from(canvas.height());
        MeshMeter::new(self.budget, pixels)
    }

    /// Meshes cut, and type 1 shadings sampled coarse or failing, so far.
    fn cuts(&self) -> [usize; 6] {
        let (b, f) = (&self.budget, &self.budget.functions);
        [
            b.mesh_cuts(),
            f.coarse(),
            f.failed(),
            b.mesh_coarse(),
            b.mesh_reduced(),
            f.step_capped(),
        ]
    }

    /// Note each mesh the meter stopped since `before` as truncated, and
    /// each type 1 shading sampled coarser than device pixels (ISO 32000-2
    /// §8.7.4.4.1 permits the interpolation) or patch mesh subdivided
    /// coarser to fit `MAX_TRIANGLES` as approximated.
    fn note_mesh_cuts(&mut self, before: [usize; 6]) {
        let (now, mut d) = (self.cuts(), [0; 6]);
        for ((d, n), b) in d.iter_mut().zip(now).zip(before) {
            *d = n - b;
        }
        let [cut, coarse, failed, mesh_coarse, mesh_reduced, step_capped] = d;
        if step_capped > 0 {
            self.diag.cut(Limit::PsSteps, FUNCTION_STEP_CAP_NOTE);
        }
        if cut > 0 {
            self.diag.content_truncated += cut;
            self.diag.refused(Refusal::Coverage);
        }
        if coarse > 0 {
            self.diag.content_approximated += coarse;
            self.diag.cut(Limit::FunctionWork, FUNCTION_COARSE_NOTE);
        }
        if failed > 0 {
            self.diag.note(FUNCTION_FAILED_NOTE);
        }
        if mesh_coarse > 0 {
            self.diag.content_approximated += mesh_coarse;
            self.diag.cut(Limit::MeshTriangles, MESH_COARSE_NOTE);
        }
        if mesh_reduced > 0 {
            self.diag.content_approximated += mesh_reduced;
            self.diag.cut(Limit::Coverage, MESH_REDUCED_NOTE);
        }
    }

    /// [`BLENDED_PAINT_WEIGHT`] when the paint composites rather than
    /// overwrites, else 1.
    fn paint_weight(&self, fill: bool, stroke: bool) -> u64 {
        let gs = &self.gs.current;
        let blended = gs.blend_mode != tiny_skia::BlendMode::SourceOver
            || (fill && gs.fill_alpha < 1.0)
            || (stroke && gs.stroke_alpha < 1.0);
        if blended { BLENDED_PAINT_WEIGHT } else { 1 }
    }
}

/// User-space `bounds` under `ctm`, grown by `pad` device pixels a side.
fn padded_device(bounds: Rect, ctm: Transform, pad: f32) -> Option<Rect> {
    bounds.transform(ctm).and_then(|b| {
        Rect::from_ltrb(
            b.left() - pad,
            b.top() - pad,
            b.right() + pad,
            b.bottom() + pad,
        )
    })
}

/// [`Interpreter::path_coverage_spent`] for a fill-only paint with no clip mask
/// in force, from the path's user-space `bounds` alone.
pub(super) fn fill_bounds_coverage_spent(
    it: &mut Interpreter<'_>,
    bounds: Rect,
    ctm: Transform,
    canvas: &Canvas<'_>,
) -> bool {
    debug_assert!(it.gs.current.clip_ref().mask.is_none());
    let bounds = padded_device(bounds, ctm, 1.0);
    it.coverage_spent(bounds, None, (true, false), canvas)
}

/// The area to charge a fill that [`crate::cover_fill`] composites directly
/// through the clip mask; `None` for any other paint.
fn direct_fill_charge(
    it: &Interpreter<'_>,
    path: &Path,
    ctm: Transform,
    fill: bool,
    canvas: &Canvas<'_>,
) -> Option<u64> {
    let gs = &it.gs.current;
    let clip = gs.clip_ref();
    let direct = fill
        && matches!(canvas, Canvas::Paint(_))
        && clip.mask.is_some()
        && it.color.paints(false)
        && it.paint_weight(true, false) == 1;
    let (w, h) = (canvas.width(), canvas.height());
    let bbox = clip.bbox.filter(|_| direct)?;
    let (x0, y0, x1, y1) = crate::cover_fill::covered(path, ctm, bbox, w, h)?;
    let area = u64::from(x1 - x0) * u64::from(y1 - y0);
    Some(area.div_ceil(crate::cover_fill::DIRECT_FILL_SHARE))
}

/// Pixels of `bounds` that land on a `w` x `h` canvas inside `clip`
/// (`(left, top, right, bottom)` in device pixels).
fn reach(bounds: Option<Rect>, w: u32, h: u32, clip: Option<(f32, f32, f32, f32)>) -> u64 {
    let (mut l, mut t, mut r, mut b) = (0.0f32, 0.0f32, w as f32, h as f32);
    if let Some(bb) = bounds {
        (l, t, r, b) = (
            l.max(bb.left()),
            t.max(bb.top()),
            r.min(bb.right()),
            b.min(bb.bottom()),
        );
    }
    if let Some((cl, ct, cr, cb)) = clip {
        (l, t, r, b) = (l.max(cl), t.max(ct), r.min(cr), b.min(cb));
    }
    if r <= l || b <= t {
        return 0;
    }
    // Both spans are within the canvas, so each fits in a u32 after `ceil`.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let px = |v: f32| v.ceil() as u64;
    px(r - l) * px(b - t)
}

/// A user-space line width in device pixels: the larger axis scale, and
/// at least one pixel, since a zero-width line still paints a hairline.
pub(super) fn device_width(width: f32, ctm: Transform) -> f32 {
    let sx = ctm.sx.hypot(ctm.ky);
    let sy = ctm.kx.hypot(ctm.sy);
    (width * sx.max(sy)).max(1.0)
}

/// An upper bound on the pixels a stroke of device width `width` paints:
/// the device length of the path's control polygon times `width + 2`.
fn stroke_area(path: &Path, ctm: Transform, width: f32) -> u64 {
    let map = |p: tiny_skia::Point| {
        let mut q = [p];
        ctm.map_points(&mut q);
        q[0]
    };
    let mut length = 0.0f64;
    let (mut last, mut start) = (None, None);
    let mut step = |from: &mut Option<tiny_skia::Point>, to: tiny_skia::Point| {
        if let Some(f) = *from {
            length += f64::from(f.distance(to));
        }
        *from = Some(to);
    };
    for seg in path.segments() {
        match seg {
            PathSegment::MoveTo(p) => {
                last = Some(map(p));
                start = last;
            }
            PathSegment::LineTo(p) => step(&mut last, map(p)),
            PathSegment::QuadTo(a, p) => {
                step(&mut last, map(a));
                step(&mut last, map(p));
            }
            PathSegment::CubicTo(a, b, p) => {
                step(&mut last, map(a));
                step(&mut last, map(b));
                step(&mut last, map(p));
            }
            PathSegment::Close => {
                if let Some(s) = start {
                    step(&mut last, s);
                }
            }
        }
    }
    let area = length * f64::from(width + 2.0);
    // Saturating float-to-int: a non-finite or huge length charges the most.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let area = area.ceil() as u64;
    area
}

#[cfg(test)]
#[allow(clippy::expect_used)] // Tests fail loudly by design.
mod tests {
    use super::*;
    use tiny_skia::PathBuilder;

    #[test]
    fn reach_clamps_to_the_canvas_and_the_clip() {
        let r = Rect::from_ltrb(-50.0, -50.0, 500.0, 500.0);
        assert_eq!(reach(r, 100, 200, None), 100 * 200);
        assert_eq!(reach(r, 100, 200, Some((10.0, 10.0, 20.0, 30.0))), 10 * 20);
        assert_eq!(
            reach(Rect::from_ltrb(150.0, 0.0, 160.0, 10.0), 100, 100, None),
            0
        );
        assert_eq!(reach(None, 100, 100, None), 10_000);
    }

    #[test]
    fn a_diagonal_hairline_is_charged_by_length_not_bbox() {
        let mut pb = PathBuilder::new();
        pb.move_to(0.0, 0.0);
        pb.line_to(1000.0, 1000.0);
        let path = pb.finish().expect("two points make a path");
        let area = stroke_area(&path, Transform::identity(), 1.0);
        assert!((4242..=4244).contains(&area), "{area}");
    }

    #[test]
    fn device_width_follows_the_ctm_scale() {
        assert!((device_width(2.0, Transform::from_scale(10.0, 10.0)) - 20.0).abs() < 1e-4);
        assert!((device_width(0.0, Transform::identity()) - 1.0).abs() < 1e-6);
    }
}
