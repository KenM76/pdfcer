//! A triangle mesh whose scan would pass the page's coverage ceiling is
//! scanned at a whole fraction of device resolution and spread back over
//! its device pixels, so all of it is drawn rather than its first triangles.
//!
//! Patch meshes (types 6 and 7) are not reduced here: their cost is only
//! known after subdividing, and [`super::walk::subdivisions`] already fits
//! them to a triangle ceiling.

use super::{Mesh, MeshData, Scratch, map, walk};
use crate::page_budget::{MeshMeter, PageBudget};
use crate::shading::ColorRamp;

/// The render note for a mesh scanned below device resolution.
pub(crate) const MESH_REDUCED_NOTE: &[u8] = b"ContentApproximated(mesh scanned below device resolution to fit COVERAGE_PER_CANVAS; the whole mesh is drawn)";

/// The coarsest scan tried: one sample per this many device pixels a side.
const MAX_DIVISOR: i32 = 16;

/// The part of the remaining ceiling a reduced mesh may spend, as a
/// divisor, so the paints after it are still drawn.
const REDUCED_SHARE: u64 = 2;

/// [`super::rasterise`], at device resolution when `meter` has room for the
/// scan, else at the finest whole divisor of it whose scan fits
/// 1/[`REDUCED_SHARE`] of what is left, else the finest that fits at all. A mesh that fits no divisor up to
/// [`MAX_DIVISOR`] is scanned at full resolution and cut by the meter.
pub(super) fn rasterise(
    mesh: &Mesh,
    ramp: Option<&ColorRamp>,
    to_target: tiny_skia::Transform,
    region: (i32, i32, i32, i32),
    dst: (i32, i32),
    wants: (bool, bool),
    meter: MeshMeter<'_>,
) -> Option<(Scratch, i32, i32)> {
    let k = divisor(mesh, to_target, region, dst, meter);
    if k == 1 {
        return super::rasterise(mesh, ramp, to_target, region, dst, wants, meter);
    }
    #[allow(clippy::cast_precision_loss)] // at most MAX_DIVISOR
    let scaled = to_target.pre_scale(k as f32, k as f32);
    let (small, sx, sy) = super::rasterise(
        mesh,
        ramp,
        scaled,
        shrink(region, k),
        (up(dst.0, k), up(dst.1, k)),
        wants,
        meter,
    )?;
    meter.reduced();
    let (ox, oy, w, h) = window(region, dst)?;
    let at = Spread {
        k,
        from: (sx, sy),
        to: (ox, oy, w, h),
        stride: small.rgba.width() as usize,
    };
    #[allow(clippy::cast_sign_loss)] // `window` returns a positive size
    let mut rgba = tiny_skia::Pixmap::new(w as u32, h as u32)?;
    rgba.pixels_mut()
        .copy_from_slice(&at.spread(small.rgba.pixels())?);
    let ink = match &small.ink {
        Some(v) => Some(at.spread(v)?),
        None => None,
    };
    let spots = match &small.spots {
        Some(v) => Some(at.spread(v)?),
        None => None,
    };
    let scratch = Scratch {
        rgba,
        ink,
        spots,
        empty: small.empty,
    };
    Some((scratch, ox, oy))
}

/// The paint area clamped to the destination: `(x, y, width, height)`.
fn window(region: (i32, i32, i32, i32), dst: (i32, i32)) -> Option<(i32, i32, i32, i32)> {
    let (ox, oy) = (region.0.max(0), region.1.max(0));
    let (w, h) = (region.2.min(dst.0) - ox, region.3.min(dst.1) - oy);
    (w > 0 && h > 0).then_some((ox, oy, w, h))
}

/// `v / k` rounded up.
const fn up(v: i32, k: i32) -> i32 {
    -(-v).div_euclid(k)
}

/// `region` in a device `k` times coarser, rounded outward.
fn shrink(region: (i32, i32, i32, i32), k: i32) -> (i32, i32, i32, i32) {
    (
        region.0.div_euclid(k),
        region.1.div_euclid(k),
        up(region.2, k),
        up(region.3, k),
    )
}

/// 1 when the mesh fits the meter at device resolution or fits at none.
fn divisor(
    mesh: &Mesh,
    to_target: tiny_skia::Transform,
    region: (i32, i32, i32, i32),
    dst: (i32, i32),
    meter: MeshMeter<'_>,
) -> i32 {
    let MeshData::Triangles(tris) = &mesh.data else {
        return 1;
    };
    let (left, Some(to_device)) = (meter.left(), to_target.invert()) else {
        return 1;
    };
    if left == 0 || window(region, dst).is_none() {
        return 1;
    }
    // A cost is only compared against a room, so counting stops past it.
    let cost = |k: i32, room: u64| -> Option<u64> {
        let (ox, oy, w, h) = window(shrink(region, k), (up(dst.0, k), up(dst.1, k)))?;
        #[allow(clippy::cast_precision_loss)] // at most MAX_DIVISOR
        let down = to_device.post_scale(1.0 / k as f32, 1.0 / k as f32);
        let dry = PageBudget::default();
        let count = MeshMeter::new(&dry, u64::MAX);
        for tri in tris {
            let dev = tri.xy.map(|p| map(down, p));
            if !walk::charge(dev, (ox, oy), (w, h), count) || dry.coverage_spent() > room {
                break;
            }
        }
        Some(dry.coverage_spent())
    };
    if cost(1, left).is_none_or(|c| c <= left) {
        return 1;
    }
    let divisors = || (1..=MAX_DIVISOR.ilog2()).map(|e| 1 << e);
    let fits = |room: u64| divisors().find(|&k| cost(k, room).is_some_and(|c| c <= room));
    fits(left / REDUCED_SHARE)
        .or_else(|| fits(left))
        .unwrap_or(1)
}

/// Where each device pixel of the full window reads the coarse scratch.
struct Spread {
    k: i32,
    from: (i32, i32),
    to: (i32, i32, i32, i32),
    stride: usize,
}

impl Spread {
    /// `small` enlarged to the full window by repeating each sample.
    /// `None` if the allocation fails or `small` is not the coarse window.
    fn spread<T: Copy>(&self, small: &[T]) -> Option<Vec<T>> {
        let (ox, oy, w, h) = self.to;
        let n = usize::try_from(w)
            .ok()?
            .checked_mul(usize::try_from(h).ok()?)?;
        let mut out: Vec<T> = Vec::new();
        out.try_reserve_exact(n).ok()?;
        for y in oy..oy + h {
            let row = usize::try_from(y / self.k - self.from.1).ok()? * self.stride;
            for x in ox..ox + w {
                let col = usize::try_from(x / self.k - self.from.0).ok()?;
                if col >= self.stride {
                    return None;
                }
                out.push(*small.get(row + col)?);
            }
        }
        Some(out)
    }
}
