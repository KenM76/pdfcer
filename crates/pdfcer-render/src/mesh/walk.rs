//! A mesh's device triangles in painting order and each one's scan setup:
//! the one walk [`super::rasterise`] fills and the GPU packer records, so
//! the two cannot disagree on which triangles paint or where the page's
//! mesh budget stops them.

use super::{Mesh, MeshData, Patch, Shade, map, subdivision_for};
use crate::page_budget::{MESH_TRIANGLE_COST, MeshMeter};

/// The render note for a patch mesh [`subdivisions`] coarsened.
pub(crate) const MESH_COARSE_NOTE: &[u8] = b"ContentApproximated(patch mesh subdivided coarser to fit MAX_TRIANGLES; the whole mesh is drawn)";

/// A triangle's scan conversion: what the pixel loop reads.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Setup {
    /// Device vertices.
    pub(crate) dev: [[f32; 2]; 3],
    /// One over twice the signed area.
    pub(crate) inv_area: f32,
    /// Per-edge barycentric floors for [`super::CRACK_MARGIN_PX`].
    pub(crate) margin: [f32; 3],
    /// Scratch pixels scanned, `(lo_x, hi_x, lo_y, hi_y)`, high exclusive.
    pub(crate) span: (i32, i32, i32, i32),
}

/// What a triangle does to the scan.
pub(crate) enum Step {
    /// Paints nothing; the walk goes on.
    Skip,
    /// Scan these pixels.
    Fill(Setup),
    /// The page's mesh budget is spent; the walk stops.
    Stop,
}

/// `dev`'s setup over a `(w, h)` scratch at device `(ox, oy)`, charging
/// `meter` as the scan would.
pub(crate) fn setup(
    dev: [[f32; 2]; 3],
    origin: (i32, i32),
    dims: (i32, i32),
    meter: MeshMeter<'_>,
) -> Step {
    let Some((area, span)) = bounds(dev, origin, dims) else {
        return skip(meter);
    };
    if !meter.charge(MESH_TRIANGLE_COST + reach(span)) {
        return Step::Stop;
    }
    let [[x0, y0], [x1, y1], [x2, y2]] = dev;
    // A normalised barycentric weight is a normalised distance, so "up to
    // `margin` pixels outside edge `i`" is `w_i >= -margin * |edge_i| /
    // |area|`, per edge because a sliver's heights differ by magnitudes.
    let len = |ax: f32, ay: f32, bx: f32, by: f32| (bx - ax).hypot(by - ay);
    let scale = super::CRACK_MARGIN_PX / area.abs();
    let margin = [
        -scale * len(x1, y1, x2, y2),
        -scale * len(x0, y0, x2, y2),
        -scale * len(x0, y0, x1, y1),
    ];
    Step::Fill(Setup {
        dev,
        inv_area: 1.0 / area,
        margin,
        span,
    })
}

/// What [`setup`] charges `meter` for `dev`, without building the scan:
/// `false` where `setup` would return [`Step::Stop`].
pub(crate) fn charge(
    dev: [[f32; 2]; 3],
    origin: (i32, i32),
    dims: (i32, i32),
    meter: MeshMeter<'_>,
) -> bool {
    match bounds(dev, origin, dims) {
        None => !matches!(skip(meter), Step::Stop),
        Some((_, span)) => meter.charge(MESH_TRIANGLE_COST + reach(span)),
    }
}

fn skip(meter: MeshMeter<'_>) -> Step {
    if meter.charge(MESH_TRIANGLE_COST) {
        Step::Skip
    } else {
        Step::Stop
    }
}

#[allow(clippy::cast_sign_loss)] // both sides positive
const fn reach(span: (i32, i32, i32, i32)) -> u64 {
    ((span.1 - span.0) as u64) * ((span.3 - span.2) as u64)
}

/// Twice `dev`'s signed area and its scratch pixels, or `None` where it
/// can paint nothing: a non-finite vertex, zero area (MSH-N5: it covers no
/// pixel centre), or bounds wholly off the scratch.
fn bounds(
    dev: [[f32; 2]; 3],
    (ox, oy): (i32, i32),
    (w, h): (i32, i32),
) -> Option<(f32, (i32, i32, i32, i32))> {
    let [[x0, y0], [x1, y1], [x2, y2]] = dev;
    if !dev.iter().flatten().all(|v| v.is_finite()) {
        return None;
    }
    let area = (x1 - x0).mul_add(y2 - y0, -((x2 - x0) * (y1 - y0)));
    if area.abs() < f32::EPSILON {
        return None;
    }
    #[allow(clippy::cast_possible_truncation)] // device pixels
    let (min_x, max_x, min_y, max_y) = (
        x0.min(x1).min(x2).floor() as i32,
        x0.max(x1).max(x2).ceil() as i32,
        y0.min(y1).min(y2).floor() as i32,
        y0.max(y1).max(y2).ceil() as i32,
    );
    // Saturating: a triangle reaching past `i32` device pixels at deep zoom
    // has its bounds saturated by the casts above.
    let span = (
        min_x.saturating_sub(ox).max(0),
        max_x.saturating_sub(ox).saturating_add(1).min(w),
        min_y.saturating_sub(oy).max(0),
        max_y.saturating_sub(oy).saturating_add(1).min(h),
    );
    (span.0 < span.1 && span.2 < span.3).then_some((area, span))
}

/// `mesh`'s device triangles under `to_device` in painting order, each
/// handed to `each` until it returns `false`; patches are subdivided
/// (MSH-A3) and charged to `meter` per grid point.
pub(crate) fn walk(
    mesh: &Mesh,
    to_device: tiny_skia::Transform,
    meter: MeshMeter<'_>,
    mut each: impl FnMut([[f32; 2]; 3], [Shade; 3]) -> bool,
) {
    match &mesh.data {
        // The parser keeps at most MAX_TRIANGLES, so none is dropped here.
        MeshData::Triangles(tris) => {
            for tri in tris {
                let dev = tri.xy.map(|p| map(to_device, p));
                if !each(dev, tri.shade) {
                    break;
                }
            }
        }
        MeshData::Patches(patches) => {
            let (plan, coarse) = subdivisions(patches, to_device, mesh.limits.mesh_triangles());
            if coarse {
                meter.coarsened();
            }
            let mut grid_p: Vec<[f32; 2]> = Vec::new();
            let mut grid_s: Vec<Shade> = Vec::new();
            for (patch, &cells) in patches.iter().zip(&plan) {
                let side = grid(patch, to_device, cells, &mut grid_p, &mut grid_s);
                if !meter.charge(grid_p.len() as u64)
                    || !cells_of(&grid_p, &grid_s, side, &mut each)
                {
                    break;
                }
            }
        }
    }
}

/// Cells `[u, v]` per patch, chosen to fit `cap` triangles so the whole
/// mesh is drawn (ISO 32000-2 §8.7.4.5.6; the density is the renderer's,
/// MSH-A3). First choice: one cell per 4 device pixels of the control
/// hull's larger side in both directions, which follows a curved short
/// edge more closely than its own length asks. Past the ceiling, each
/// direction gets one cell per 4 pixels of its longest control polyline
/// (a Bezier is no longer than its control polygon), so a sliver patch is
/// not cut as finely across as along; that is the same density, not an
/// approximation. Past it still, every patch is coarsened by one factor,
/// and `true` is returned for the paint's note.
pub(crate) fn subdivisions(
    patches: &[Patch],
    to_device: tiny_skia::Transform,
    cap: usize,
) -> (Vec<[u32; 2]>, bool) {
    let cap = u64::try_from(cap).unwrap_or(u64::MAX);
    let triangles = |plan: &[[u32; 2]]| -> u64 {
        plan.iter()
            .map(|&[u, v]| 2 * u64::from(u) * u64::from(v))
            .sum()
    };
    let lengths: Vec<_> = patches
        .iter()
        .map(|p| device_lengths(p, to_device))
        .collect();
    let mut plan: Vec<[u32; 2]> = lengths
        .iter()
        .map(|&(_, hull)| [subdivision_for(hull); 2])
        .collect();
    let mut total = triangles(&plan);
    if total > cap {
        plan = lengths
            .iter()
            .map(|&(l, _)| l.map(subdivision_for))
            .collect();
        total = triangles(&plan);
    }
    let coarse = total > cap;
    while total > cap {
        #[allow(clippy::cast_precision_loss)] // a ratio of counts
        let f = (cap as f64 / total as f64).sqrt();
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let shrink = |n: u32| ((f64::from(n) * f).floor() as u32).max(1);
        plan.iter_mut().for_each(|c| *c = c.map(shrink));
        let next = triangles(&plan);
        if next == total {
            break;
        }
        total = next;
    }
    (plan, coarse)
}

/// A patch's longest device-space control polyline along `u` and along
/// `v`, and the larger side of its device control hull.
fn device_lengths(patch: &Patch, to_device: tiny_skia::Transform) -> ([f32; 2], f32) {
    let d = patch.p.map(|col| col.map(|pt| map(to_device, pt)));
    let len = |pts: [[f32; 2]; 4]| -> f32 {
        pts.windows(2)
            .map(|w| match w {
                [a, b] => (b[0] - a[0]).hypot(b[1] - a[1]),
                _ => 0.0,
            })
            .sum()
    };
    let along_v = d.iter().map(|&col| len(col)).fold(0.0, f32::max);
    let along_u = (0..4)
        .map(|j| len(d.map(|col| col.get(j).copied().unwrap_or_default())))
        .fold(0.0, f32::max);
    let (mut lo, mut hi) = ([f32::INFINITY; 2], [f32::NEG_INFINITY; 2]);
    for pt in d.iter().flatten() {
        lo = [lo[0].min(pt[0]), lo[1].min(pt[1])];
        hi = [hi[0].max(pt[0]), hi[1].max(pt[1])];
    }
    ([along_u, along_v], (hi[0] - lo[0]).max(hi[1] - lo[1]))
}

/// Evaluate `patch` on a `cells` grid into `grid_p` (device) and `grid_s`,
/// `v` outer and `u` inner; returns the row width.
pub(crate) fn grid(
    patch: &Patch,
    to_device: tiny_skia::Transform,
    [nu, nv]: [u32; 2],
    grid_p: &mut Vec<[f32; 2]>,
    grid_s: &mut Vec<Shade>,
) -> usize {
    grid_p.clear();
    grid_s.clear();
    #[allow(clippy::cast_precision_loss)] // a subdivision count
    for jv in 0..=nv {
        let v = jv as f32 / nv as f32;
        for iu in 0..=nu {
            let u = iu as f32 / nu as f32;
            grid_p.push(map(to_device, patch.at(u, v)));
            grid_s.push(patch.shade_at(u, v));
        }
    }
    (nu + 1) as usize
}

/// A grid's two triangles per cell, increasing `v` outer and `u` inner so
/// the largest-`v` point wins a fold (MSH32); `false` once `each` stops.
fn cells_of(
    grid_p: &[[f32; 2]],
    grid_s: &[Shade],
    side: usize,
    each: &mut impl FnMut([[f32; 2]; 3], [Shade; 3]) -> bool,
) -> bool {
    let rows_p = grid_p
        .chunks_exact(side)
        .zip(grid_p.chunks_exact(side).skip(1));
    let rows_s = grid_s
        .chunks_exact(side)
        .zip(grid_s.chunks_exact(side).skip(1));
    for ((p0, p1), (s0, s1)) in rows_p.zip(rows_s) {
        let cells = p0
            .windows(2)
            .zip(p1.windows(2))
            .zip(s0.windows(2).zip(s1.windows(2)));
        for ((pt, pb), (st, sb)) in cells {
            let (&[pa, pb_], &[pc, pd], &[sa, sb_], &[sc, sd]) = (pt, pb, st, sb) else {
                continue;
            };
            if !each([pa, pb_, pc], [sa, sb_, sc]) || !each([pb_, pc, pd], [sb_, sc, sd]) {
                return false;
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::super::MAX_TRIANGLES;
    use super::*;
    use crate::gstate::Rgb;

    fn square(x0: f32, y0: f32, w: f32, h: f32) -> Patch {
        let mut p = [[[0.0; 2]; 4]; 4];
        for (i, col) in p.iter_mut().enumerate() {
            for (j, pt) in col.iter_mut().enumerate() {
                #[allow(clippy::cast_precision_loss)] // 0..4
                let (fu, fv) = (i as f32 / 3.0, j as f32 / 3.0);
                *pt = [x0 + w * fu, y0 + h * fv];
            }
        }
        let c = Shade::Rgb(Rgb {
            r: 0.0,
            g: 0.0,
            b: 0.0,
        });
        Patch { p, corner: [c; 4] }
    }

    #[test]
    fn slivers_past_the_ceiling_are_cut_along_their_length_only() {
        let id = tiny_skia::Transform::identity();
        let one = subdivisions(&[square(0.0, 0.0, 0.5, 300.0)], id, MAX_TRIANGLES);
        assert_eq!(one, (vec![[64, 64]], false), "affordable: the hull density");
        let (plan, coarse) =
            subdivisions(&vec![square(0.0, 0.0, 0.5, 300.0); 600], id, MAX_TRIANGLES);
        assert!(plan.iter().all(|&c| c == [1, 64]));
        assert!(!coarse, "the same density is not an approximation");
    }

    #[test]
    fn a_mesh_past_the_ceiling_is_coarsened_whole() {
        let patches = vec![square(0.0, 0.0, 300.0, 300.0); 1000];
        let (plan, coarse) =
            subdivisions(&patches, tiny_skia::Transform::identity(), MAX_TRIANGLES);
        assert!(coarse);
        assert_eq!(plan.len(), 1000, "every patch is kept");
        let total: u64 = plan
            .iter()
            .map(|&[u, v]| 2 * u64::from(u) * u64::from(v))
            .sum();
        assert!(total <= MAX_TRIANGLES as u64);
        assert!(plan.iter().all(|&c| c == [44, 44]), "{:?}", plan.first());
    }
}
