//! `PatternType 1` tiling patterns (ISO 32000-1 §8.7.3, Table 75; ISO
//! 32000-2 §8.7.3): the dictionary, the cell raster plan and the tiled
//! paint. Running the pattern's content stream into the cell is the
//! interpreter's job (`interpret::tiling`); this module owns geometry.
//!
//! The cell is rendered ONCE, axis-aligned in pattern space, at roughly
//! device resolution. Copies of the `/BBox` raster that overlap the
//! `XStep × YStep` period window are folded into one periodic cell, which a
//! `SpreadMode::Repeat` shader then replicates through
//! `base CTM × /Matrix`. Cost is therefore independent of how many tiles
//! the fill covers; it is bounded by [`MAX_CELL_PIXELS`] (raster size) and
//! [`MAX_CELL_COPIES`] (overlap folding).
//!
//! `TilingType` 1, 2 and 3 are painted alike: rounding the period to whole
//! cell pixels distorts spacing by under one device pixel, which Table 75
//! permits for types 1 and 3 and, as spacing variation, for type 2.

use std::cell::Cell;

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Object};
use pdfcer_model::view::DocumentView;
use tiny_skia::{
    FilterQuality, Mask, Paint, Pattern, Pixmap, PixmapPaint, Rect, SpreadMode, Transform,
};

/// Ceiling on the pixels of either raster (the `/BBox` raster and the
/// period cell). Above it the cell is rendered at reduced resolution.
pub(crate) const MAX_CELL_PIXELS: u64 = 1 << 22;

/// Ceiling on `/BBox` copies folded into one period cell. A `/BBox` many
/// times larger than `XStep × YStep` (or a tiny step under a normal box)
/// exceeds it and the pattern is refused rather than folded.
pub(crate) const MAX_CELL_COPIES: u64 = 4096;

/// Ceiling on the cell-raster pixels held by all open tiling patterns
/// nested inside tiling patterns: six levels of two [`MAX_CELL_PIXELS`]
/// rasters. Each level holds its rasters while its content runs, so this
/// bounds memory where the shared XObject depth limit alone would not;
/// small cells (below a device pixel, every level is one pixel) nest as
/// deep as that depth limit.
pub(crate) const MAX_NESTED_CELL_PIXELS: u64 = 12 * MAX_CELL_PIXELS;

/// Table 75 `PaintType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PaintType {
    /// 1 — the content stream specifies its own colours.
    Coloured,
    /// 2 — shape only; the colour comes from the `scn` operands in the
    /// underlying space (§8.7.3.3).
    Uncoloured,
}

/// A parsed Table 75 dictionary.
#[derive(Debug, Clone)]
pub(crate) struct TilingPattern {
    pub paint_type: PaintType,
    /// `/BBox`, normalised so `x0 < x1`, `y0 < y1`.
    pub bbox: [f32; 4],
    /// `|XStep|`, `|YStep|`. The sign is irrelevant to the lattice
    /// (`{k · XStep}` over all integers `k` is the same set either way).
    pub step: (f32, f32),
    /// `/Matrix`, pattern space → the parent stream's default space.
    pub matrix: Transform,
}

impl TilingPattern {
    /// Read the Table 75 entries pdfcer needs. `Err` names the defect.
    pub(crate) fn parse(doc: &DocumentView<'_>, dict: &Dict) -> Result<Self, &'static str> {
        let num = |key: &[u8]| {
            dict.get(key)
                .map(|o| doc.resolve(o))
                .and_then(Object::as_number)
        };
        let paint_type = match num(b"PaintType").map(|v| v as i64) {
            Some(1) => PaintType::Coloured,
            Some(2) => PaintType::Uncoloured,
            _ => return Err("missing or invalid /PaintType"),
        };
        let bbox = read_rect(doc, dict).ok_or("missing or degenerate /BBox")?;
        let (Some(xs), Some(ys)) = (num(b"XStep"), num(b"YStep")) else {
            return Err("missing /XStep or /YStep");
        };
        #[allow(clippy::cast_possible_truncation)]
        let step = ((xs as f32).abs(), (ys as f32).abs());
        // Table 75: "shall not be zero".
        if !(step.0.is_finite() && step.1.is_finite() && step.0 > 0.0 && step.1 > 0.0) {
            return Err("zero or non-finite /XStep or /YStep");
        }
        Ok(Self {
            paint_type,
            bbox,
            step,
            matrix: crate::interpret::pattern_matrix(doc, dict),
        })
    }
}

fn read_rect(doc: &DocumentView<'_>, dict: &Dict) -> Option<[f32; 4]> {
    let arr = dict
        .get(b"BBox")
        .map(|o| doc.resolve(o))
        .and_then(Object::as_array)?;
    #[allow(clippy::cast_possible_truncation)]
    let n: Vec<f32> = arr
        .iter()
        .filter_map(|o| doc.resolve(o).as_number())
        .map(|v| v as f32)
        .collect();
    let &[a, b, c, d] = n.as_slice() else {
        return None;
    };
    let r = [a.min(c), b.min(d), a.max(c), b.max(d)];
    (r.iter().all(|v| v.is_finite()) && r[2] > r[0] && r[3] > r[1]).then_some(r)
}

/// Why a plan could not be made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PlanRefusal {
    /// The pattern-to-device transform collapses an axis.
    Degenerate,
    /// More than [`MAX_CELL_COPIES`] `/BBox` copies overlap one period.
    TooManyCopies(u64),
}

/// The raster plan for one tiled paint.
#[derive(Debug, Clone)]
pub(crate) struct CellPlan {
    /// Period cell size in pixels.
    pub cell: (u32, u32),
    /// `/BBox` raster size in pixels.
    pub bbox_px: (u32, u32),
    /// `/BBox` copies per axis folded into the cell.
    pub copies: (u32, u32),
    /// Pattern space → `/BBox` raster pixels; the content's initial CTM.
    pub bbox_ctm: Transform,
    /// Cell pixels → device pixels; the shader's transform.
    pub shader: Transform,
    /// Whether the resolution was reduced to fit [`MAX_CELL_PIXELS`].
    pub reduced: bool,
    /// For a cell under [`MIN_CELL_PIXELS`]: the plan the content is drawn
    /// and folded at before [`downsample`] brings it to `cell`.
    pub fine: Option<Box<CellPlan>>,
}

impl CellPlan {
    /// Pixels of the rasters the cell is built in, the fine plan's included.
    pub(crate) fn pixels(&self) -> u64 {
        u64::from(self.cell.0) * u64::from(self.cell.1)
            + u64::from(self.bbox_px.0) * u64::from(self.bbox_px.1)
            + self.fine.as_ref().map_or(0, |f| f.pixels())
    }
}

/// A period cell covering fewer device pixels than this is drawn at
/// [`FINE_CELL_SIDE`] pixels on its shorter side and box-filtered down.
/// Drawn at device size, its content is point-sampled into one or two
/// pixels, and a stroke widened to the thinnest-line floor (§8.4.3.2) fills
/// the whole period, so a sub-pixel texture paints as its stroke colour.
pub(crate) const MIN_CELL_PIXELS: f32 = 16.0;

/// Shorter side, in raster pixels, a cell under [`MIN_CELL_PIXELS`] is
/// drawn at.
pub(crate) const FINE_CELL_SIDE: f32 = 8.0;

/// Plan the cell for `pattern` painted through `to_device`
/// (`base CTM × /Matrix`, §8.7.2). A cell under [`MIN_CELL_PIXELS`] carries
/// a [`CellPlan::fine`] plan at [`FINE_CELL_SIDE`].
#[cfg(test)]
pub(crate) fn plan(pattern: &TilingPattern, to_device: Transform) -> Result<CellPlan, PlanRefusal> {
    plan_capped(pattern, to_device, &crate::RenderLimits::default())
}

/// [`plan`] under `limits`' cell-raster and copies caps rather than
/// [`MAX_CELL_PIXELS`] and [`MAX_CELL_COPIES`].
pub(crate) fn plan_capped(
    pattern: &TilingPattern,
    to_device: Transform,
    limits: &crate::RenderLimits,
) -> Result<CellPlan, PlanRefusal> {
    let caps = (
        limits.tile_cell_pixels(),
        limits.max_tile_copies.unwrap_or(u64::MAX),
    );
    let mut plan = plan_at(pattern, to_device, caps)?;
    let (cw, ch) = period_px(pattern, to_device);
    if !plan.reduced && cw * ch < MIN_CELL_PIXELS {
        let m = FINE_CELL_SIDE / cw.min(ch);
        if m.is_finite() && m > 1.0 {
            let fine = plan_at(pattern, to_device.post_scale(m, m), caps)?;
            plan.fine = Some(Box::new(fine));
        }
    }
    Ok(plan)
}

/// One period's device size along each pattern axis, in fractional pixels.
fn period_px(pattern: &TilingPattern, t: Transform) -> (f32, f32) {
    let (xs, ys) = pattern.step;
    (xs * t.sx.hypot(t.ky), ys * t.kx.hypot(t.sy))
}

/// [`plan`] without the fine plan, under `(cell pixels, copies)` caps.
fn plan_at(
    pattern: &TilingPattern,
    to_device: Transform,
    (max_pixels, max_copies): (u64, u64),
) -> Result<CellPlan, PlanRefusal> {
    let [x0, y0, x1, y1] = pattern.bbox;
    let (xs, ys) = pattern.step;
    // Device length of one pattern unit along each pattern axis.
    let sx = to_device.sx.hypot(to_device.ky);
    let sy = to_device.kx.hypot(to_device.sy);
    // In f64: a zoomed pattern's scale squared passes `f32::MAX`.
    let det = f64::from(to_device.sx) * f64::from(to_device.sy)
        - f64::from(to_device.kx) * f64::from(to_device.ky);
    if !(sx.is_finite() && sy.is_finite() && det.is_finite()) || sx <= 0.0 || sy <= 0.0 {
        return Err(PlanRefusal::Degenerate);
    }
    if det == 0.0 {
        return Err(PlanRefusal::Degenerate);
    }
    let (bw_f, bh_f) = ((x1 - x0) * sx, (y1 - y0) * sy);
    let (cw_f, ch_f) = (xs * sx, ys * sy);
    let copies = (
        (f64::from(x1 - x0) / f64::from(xs)).ceil().max(1.0),
        (f64::from(y1 - y0) / f64::from(ys)).ceil().max(1.0),
    );
    let total = copies.0 * copies.1;
    if !total.is_finite() || total > max_copies as f64 {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        return Err(PlanRefusal::TooManyCopies(total.min(u64::MAX as f64) as u64));
    }
    let area = (f64::from(cw_f.max(1.0)) * f64::from(ch_f.max(1.0)))
        .max(f64::from(bw_f) * f64::from(bh_f));
    let fit = (max_pixels as f64 / area).sqrt();
    let reduced = fit < 1.0;
    #[allow(clippy::cast_possible_truncation)]
    let k = fit.min(1.0) as f32;
    let cell = (px(cw_f * k), px(ch_f * k));
    #[allow(clippy::cast_precision_loss)]
    let (rx, ry) = (cell.0 as f32 / xs, cell.1 as f32 / ys);
    let bbox_px = (px((x1 - x0) * rx), px((y1 - y0) * ry));
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let copies = (
        bbox_px.0.div_ceil(cell.0).max(copies.0 as u32),
        bbox_px.1.div_ceil(cell.1).max(copies.1 as u32),
    );
    Ok(CellPlan {
        cell,
        bbox_px,
        copies,
        bbox_ctm: Transform::from_row(rx, 0.0, 0.0, ry, -x0 * rx, -y0 * ry),
        shader: Transform::from_row(1.0 / rx, 0.0, 0.0, 1.0 / ry, x0, y0).post_concat(to_device),
        reduced,
        fine: None,
    })
}

/// Box-filter `src` down to `w × h`: each destination pixel is the mean of
/// the premultiplied source pixels whose centres fall in it.
pub(crate) fn downsample(src: &Pixmap, w: u32, h: u32) -> Option<Pixmap> {
    let mut out = Pixmap::new(w, h)?;
    let (sw, sh) = (src.width() as usize, src.height() as usize);
    let (w, h) = (w as usize, h as usize);
    let mut sums = vec![[0u32; 5]; w * h];
    for (i, p) in src.pixels().iter().enumerate() {
        let (x, y) = (i % sw, i / sw);
        let Some(cell) = sums.get_mut((y * h / sh) * w + x * w / sw) else {
            continue;
        };
        for (acc, v) in cell
            .iter_mut()
            .zip([p.red(), p.green(), p.blue(), p.alpha()])
        {
            *acc += u32::from(v);
        }
        cell[4] += 1;
    }
    for (d, s) in out.pixels_mut().iter_mut().zip(&sums) {
        let n = s[4].max(1);
        #[allow(clippy::cast_possible_truncation)] // a mean of u8 values
        let avg = |v: u32| ((v + n / 2) / n) as u8;
        let a = avg(s[3]);
        let c = |v: u32| avg(v).min(a);
        *d = tiny_skia::PremultipliedColorU8::from_rgba(c(s[0]), c(s[1]), c(s[2]), a)?;
    }
    Some(out)
}

/// Most `/BBox` copies [`tiles_over`] lists for one paint.
pub(crate) const MAX_DIRECT_TILES: usize = 16;

/// The lattice offsets `(i · XStep, j · YStep)` whose `/BBox` copy, mapped
/// through `to_device`, can overlap device `region` `(left, top, right,
/// bottom)`, in increasing painting order (see [`fold_cell`]). `None` when
/// the transform is singular or more than [`MAX_DIRECT_TILES`] copies
/// overlap.
///
/// A cell too large for [`MAX_CELL_PIXELS`] at device resolution covers the
/// region with a few copies; drawing those copies straight into the region
/// keeps full resolution where the reduced cell would be magnified.
pub(crate) fn tiles_over(
    pattern: &TilingPattern,
    to_device: crate::gstate::Mat64,
    region: (i32, i32, i32, i32),
) -> Option<Vec<(f64, f64)>> {
    let m = to_device;
    let det = m.sx * m.sy - m.kx * m.ky;
    if !det.is_finite() || det == 0.0 {
        return None;
    }
    // The inverse, applied to the region's corners: their pattern-space
    // bounds.
    let inv = |x: f64, y: f64| {
        let (dx, dy) = (x - m.tx, y - m.ty);
        ((dx * m.sy - dy * m.kx) / det, (dy * m.sx - dx * m.ky) / det)
    };
    let (l, t, r, b) = (
        f64::from(region.0),
        f64::from(region.1),
        f64::from(region.2),
        f64::from(region.3),
    );
    let corners = [inv(l, t), inv(r, t), inv(l, b), inv(r, b)];
    let lo = |f: fn(&(f64, f64)) -> f64| corners.iter().map(f).fold(f64::INFINITY, f64::min);
    let hi = |f: fn(&(f64, f64)) -> f64| corners.iter().map(f).fold(f64::NEG_INFINITY, f64::max);
    let [x0, y0, x1, y1] = pattern.bbox.map(f64::from);
    let (xs, ys) = (f64::from(pattern.step.0), f64::from(pattern.step.1));
    // Copy `i` spans `[i·xs + x0, i·xs + x1]`; it overlaps `[lo, hi]` when
    // `(lo − x1)/xs < i < (hi − x0)/xs`.
    let span = |lo: f64, hi: f64, a: f64, b: f64, step: f64| {
        ((lo - b) / step).floor() + 1.0..=((hi - a) / step).ceil() - 1.0
    };
    let i = span(lo(|c| c.0), hi(|c| c.0), x0, x1, xs);
    let j = span(lo(|c| c.1), hi(|c| c.1), y0, y1, ys);
    let count = (i.end() - i.start() + 1.0) * (j.end() - j.start() + 1.0);
    #[allow(clippy::cast_precision_loss)]
    if !count.is_finite() || count > MAX_DIRECT_TILES as f64 {
        return None;
    }
    let mut out = Vec::new();
    let mut jy = *j.start();
    while jy <= *j.end() {
        let mut ix = *i.start();
        while ix <= *i.end() {
            out.push((ix * xs, jy * ys));
            ix += 1.0;
        }
        jy += 1.0;
    }
    Some(out)
}

/// Whole pixels for a raster edge: at least 1, and capped so a pathological
/// value cannot overflow the allocation arithmetic.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn px(v: f32) -> u32 {
    if v.is_finite() {
        v.ceil().clamp(1.0, 65_535.0) as u32
    } else {
        1
    }
}

/// Fold the `/BBox` raster into one period cell: every copy at a lattice
/// offset that overlaps `[0, XStep) × [0, YStep)` is drawn into it, so
/// content spilling past the step (§8.7.3.1 permits overlap) wraps.
///
/// Copy `k` is the tile `k` steps below the cell, so copies are drawn from
/// the highest `k` down: where tiles overlap, the tile with the higher
/// lattice index lands on top, as when tiles are painted in increasing
/// order. §8.7.3.1 leaves the order unspecified (spec RAG `PA-6`); this is
/// the order other readers use.
pub(crate) fn fold_cell(bbox: &Pixmap, plan: &CellPlan) -> Option<Pixmap> {
    let (cw, ch) = plan.cell;
    let mut cell = Pixmap::new(cw, ch)?;
    for ky in (0..plan.copies.1).rev() {
        for kx in (0..plan.copies.0).rev() {
            let x = i64::from(kx) * -i64::from(cw);
            let y = i64::from(ky) * -i64::from(ch);
            let (Ok(x), Ok(y)) = (i32::try_from(x), i32::try_from(y)) else {
                continue;
            };
            cell.draw_pixmap(
                x,
                y,
                bbox.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }
    }
    Some(cell)
}

/// Paint `region` of `dest` with the cell repeated through `plan.shader`,
/// under `mask` (path coverage × clip).
pub(crate) fn paint_tiled(
    dest: &mut Pixmap,
    cell: &Pixmap,
    plan: &CellPlan,
    mask: &Mask,
    region: (i32, i32, i32, i32),
    alpha: f32,
    blend: tiny_skia::BlendMode,
) -> bool {
    #[allow(clippy::cast_precision_loss)]
    let Some(rect) = Rect::from_ltrb(
        region.0 as f32,
        region.1 as f32,
        region.2 as f32,
        region.3 as f32,
    ) else {
        return false;
    };
    // An axis-aligned shader is sampled Nearest: the cell is already at
    // device resolution and bilinear would only soften it.
    let quality = if plan.shader.kx == 0.0 && plan.shader.ky == 0.0 && !plan.reduced {
        FilterQuality::Nearest
    } else {
        FilterQuality::Bilinear
    };
    let paint = Paint {
        shader: Pattern::new(
            cell.as_ref(),
            SpreadMode::Repeat,
            quality,
            alpha.clamp(0.0, 1.0),
            plan.shader,
        ),
        blend_mode: blend,
        anti_alias: false,
        force_hq_pipeline: false,
    };
    dest.fill_rect(rect, &paint, Transform::identity(), Some(mask));
    true
}

thread_local! {
    static NESTING: Cell<u64> = const { Cell::new(0) };
}

/// One level of tiling-pattern nesting on this thread, holding its cell
/// pixels against [`MAX_NESTED_CELL_PIXELS`]; released on drop.
pub(crate) struct NestGuard(u64);

impl NestGuard {
    /// `None` when `pixels` more would pass `cap` (by default
    /// [`MAX_NESTED_CELL_PIXELS`]) with another pattern already open. The
    /// outermost pattern always enters: its rasters are already bounded by
    /// the cell-pixel cap.
    pub(crate) fn enter(pixels: u64, cap: u64) -> Option<Self> {
        NESTING.with(|n| {
            let held = n.get();
            let total = held.saturating_add(pixels);
            if held > 0 && total > cap {
                None
            } else {
                n.set(total);
                Some(Self(pixels))
            }
        })
    }
}

impl Drop for NestGuard {
    fn drop(&mut self) {
        NESTING.with(|n| n.set(n.get().saturating_sub(self.0)));
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod tests {
    use super::*;

    fn pat(bbox: [f32; 4], step: (f32, f32)) -> TilingPattern {
        TilingPattern {
            paint_type: PaintType::Coloured,
            bbox,
            step,
            matrix: Transform::identity(),
        }
    }

    #[test]
    fn the_cell_is_the_step_at_device_scale() {
        let p = plan(
            &pat([0.0, 0.0, 5.0, 5.0], (10.0, 20.0)),
            Transform::from_scale(2.0, 2.0),
        )
        .unwrap();
        assert_eq!(p.cell, (20, 40));
        assert_eq!(p.bbox_px, (10, 10));
        assert_eq!(p.copies, (1, 1));
        assert!(!p.reduced);
    }

    #[test]
    fn a_bbox_wider_than_the_step_folds_several_copies() {
        let p = plan(
            &pat([0.0, 0.0, 25.0, 10.0], (10.0, 10.0)),
            Transform::identity(),
        )
        .unwrap();
        assert_eq!(p.copies, (3, 1));
    }

    #[test]
    fn a_tiny_step_under_a_normal_box_is_refused() {
        let r = plan(
            &pat([0.0, 0.0, 100.0, 100.0], (0.01, 0.01)),
            Transform::identity(),
        );
        assert!(matches!(r, Err(PlanRefusal::TooManyCopies(_))));
    }

    #[test]
    fn a_huge_cell_is_reduced_under_the_ceiling() {
        let p = plan(
            &pat([0.0, 0.0, 10_000.0, 10_000.0], (10_000.0, 10_000.0)),
            Transform::from_scale(4.0, 4.0),
        )
        .unwrap();
        assert!(p.reduced);
        assert!(u64::from(p.cell.0) * u64::from(p.cell.1) <= MAX_CELL_PIXELS);
        assert!(u64::from(p.bbox_px.0) * u64::from(p.bbox_px.1) <= MAX_CELL_PIXELS);
    }

    #[test]
    fn a_collapsed_matrix_is_degenerate() {
        let r = plan(
            &pat([0.0, 0.0, 1.0, 1.0], (1.0, 1.0)),
            Transform::from_row(1.0, 0.0, 2.0, 0.0, 0.0, 0.0),
        );
        assert_eq!(r.unwrap_err(), PlanRefusal::Degenerate);
    }

    #[test]
    fn folding_wraps_overspill_into_the_cell() {
        // A 2-px-wide red bbox raster over a 1-px period: both copies land.
        let p = plan(
            &pat([0.0, 0.0, 2.0, 1.0], (1.0, 1.0)),
            Transform::identity(),
        )
        .unwrap();
        let mut bbox = Pixmap::new(2, 1).unwrap();
        bbox.pixels_mut()[1] = tiny_skia::ColorU8::from_rgba(255, 0, 0, 255).premultiply();
        let cell = fold_cell(&bbox, &p).unwrap();
        assert_eq!(
            cell.pixels()[0].red(),
            255,
            "the spilled pixel wraps to x = 0"
        );
    }

    #[test]
    fn nesting_is_bounded_by_held_pixels_and_released() {
        let big = 2 * MAX_CELL_PIXELS;
        let guards: Vec<_> = (0..6)
            .map(|_| NestGuard::enter(big, MAX_NESTED_CELL_PIXELS).unwrap())
            .collect();
        assert!(NestGuard::enter(big, MAX_NESTED_CELL_PIXELS).is_none());
        assert!(
            NestGuard::enter(1, MAX_NESTED_CELL_PIXELS).is_none(),
            "the ceiling is spent"
        );
        drop(guards);
        let small: Vec<_> = (0..64)
            .map(|_| NestGuard::enter(2, MAX_NESTED_CELL_PIXELS).unwrap())
            .collect();
        assert_eq!(small.len(), 64, "one-pixel cells nest deep");
        drop(small);
        assert!(NestGuard::enter(big, MAX_NESTED_CELL_PIXELS).is_some());
    }

    #[test]
    fn a_cell_under_the_minimum_is_planned_finer() {
        let p = plan(
            &pat([0.0, 0.0, 1.0, 1.0], (1.0, 1.0)),
            Transform::from_scale(2.0, 2.0),
        )
        .unwrap();
        assert_eq!(p.cell, (2, 2));
        let fine = p.fine.as_deref().expect("a 4 px cell is drawn finer");
        assert_eq!(fine.cell, (8, 8));
        assert!(fine.fine.is_none());
        let big = plan(
            &pat([0.0, 0.0, 5.0, 5.0], (10.0, 20.0)),
            Transform::identity(),
        )
        .unwrap();
        assert!(big.fine.is_none());
    }

    #[test]
    fn downsample_averages_each_block() {
        let mut src = Pixmap::new(2, 2).unwrap();
        src.fill(tiny_skia::Color::WHITE);
        src.pixels_mut()[0] = tiny_skia::PremultipliedColorU8::from_rgba(0, 0, 0, 255).unwrap();
        let out = downsample(&src, 1, 1).unwrap();
        let p = out.pixels()[0];
        assert_eq!((p.red(), p.alpha()), (191, 255));
    }
}
