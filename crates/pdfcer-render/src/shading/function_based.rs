//! Type 1 (function-based) shadings, painted (ISO 32000-2 §8.7.4.5.2,
//! Table 78; ISO 32000-1 Table 79).
//!
//! The 2-in colour function is sampled on a lattice over the part of
//! `/Domain` a paint covers, at one node per device pixel, each node
//! converted to sRGB through the page's bridges and interpolated
//! bilinearly per pixel. §8.7.4.4.1 lets a reader compute "only some
//! subset of the points" and interpolate within the smoothness tolerance
//! (spec RAG `SH10`, `SH44`, `SH45`). An expensive function is sampled
//! adaptively within [`MAX_FUNCTION_WORK`]: a coarse lattice first, then
//! every cell whose corners differ by more than [`FLAT`] is split until
//! cells are one pixel or the work is spent. A paint that ends coarser
//! than device pixels is counted in [`FunctionWork`] and disclosed.
//!
//! When the fixed [`GRID`] lattice over the whole domain is already at
//! least as fine as the device, it is used instead (and it is what the
//! graphics card samples).
//!
//! A device pixel maps to target space by the route's `to_target`, then to
//! the domain by `/Matrix`⁻¹ (`SH20`). Outside the domain rectangle it is
//! left unpainted (`SH21`): `/Background` is not painted, as for types 2
//! and 3. A node where the function or the colour conversion fails leaves
//! its cells unpainted (`AMB-6`, the recommended reading).

use std::borrow::Cow;
use std::cell::Cell;
use std::sync::{Arc, OnceLock};

use pdfcer_color::color::CmykIntent;

use super::target::ShadeTarget;
use super::{Geometry, Shading, ShadingDiagnostics, ShadingFunction, target_at, unit_terms};
use crate::color::{ColorDiagnostics, ColorSpace};
use crate::icc::ColorBridges;

mod adaptive;
mod batch;

/// Lattice nodes per domain axis of the whole-domain lattice.
pub(crate) const GRID: usize = 128;

/// Nodes per axis of the lattice probed at load for failures and colour
/// notes.
const PROBE: usize = 17;

/// Function work a page's type 1 shadings may spend, in
/// [`pdfcer_function::function::PdfFunction::cost`] units (one type 4
/// operator each).
pub const MAX_FUNCTION_WORK: u64 = 1 << 29;

/// Nodes one paint's lattice may hold before it is rounded to its coarse
/// step (at most 1.6 times this after rounding).
const MAX_VIEW_NODES: u64 = 1 << 21;

/// The largest per-component sRGB difference between a cell's corners at
/// which the cell is interpolated rather than split.
pub(crate) const FLAT: f32 = 1.0 / 255.0;

/// The note for a type 1 paint sampled coarser than device pixels.
pub(crate) const FUNCTION_COARSE_NOTE: &[u8] = b"ContentApproximated(type 1 shading sampled coarser than device pixels within MAX_FUNCTION_WORK; colours between samples interpolated)";

/// The note for a type 1 paint whose function failed at a sampled node.
/// The note for a type 1 shading whose sampling stopped at the step cap.
pub(crate) const FUNCTION_STEP_CAP_NOTE: &[u8] =
    b"type 1 shading /Function stopped at the max_ps_steps limit; the cells it stopped on paint nothing";

pub(crate) const FUNCTION_FAILED_NOTE: &[u8] =
    b"type 1 shading /Function failed at one or more samples; those cells paint nothing";

/// A page's type 1 function work, shared by every paint.
#[derive(Debug)]
pub(crate) struct FunctionWork {
    spent: Cell<u64>,
    /// Work the evaluations really did: at most `spent`, and far less for
    /// a function that compiles.
    measured: Cell<u64>,
    coarse: Cell<usize>,
    failed: Cell<usize>,
    step_capped: Cell<usize>,
    cap: u64,
}

impl Default for FunctionWork {
    fn default() -> Self {
        Self::capped(Some(MAX_FUNCTION_WORK))
    }
}

impl FunctionWork {
    /// A budget of `cap` work units; `None` is unlimited.
    pub(crate) fn capped(cap: Option<u64>) -> Self {
        Self {
            spent: Cell::new(0),
            measured: Cell::new(0),
            coarse: Cell::new(0),
            failed: Cell::new(0),
            step_capped: Cell::new(0),
            cap: cap.unwrap_or(u64::MAX),
        }
    }

    fn left(&self) -> u64 {
        self.cap.saturating_sub(self.spent.get())
    }

    fn charge(&self, units: u64) {
        self.spent.set(self.spent.get().saturating_add(units));
    }

    fn measured_left(&self) -> u64 {
        self.cap.saturating_sub(self.measured.get())
    }

    fn charge_measured(&self, units: u64) {
        self.measured.set(self.measured.get().saturating_add(units));
    }

    /// Paints sampled coarser than device pixels.
    pub(crate) fn coarse(&self) -> usize {
        self.coarse.get()
    }

    /// Paints where the function failed at a sampled node.
    pub(crate) fn failed(&self) -> usize {
        self.failed.get()
    }

    /// Shadings whose sampling stopped at the type 4 step cap.
    pub(crate) fn step_capped(&self) -> usize {
        self.step_capped.get()
    }
}

/// The grid for a type 1 `geometry`, counted and noted in `diag` like a
/// ramp; `None` for any other type, or when there is no colour to sample.
/// A [`PROBE`] lattice is evaluated here, so a failing function and the
/// colour conversion's notes surface at load.
pub(super) fn grid_for(
    geometry: &Geometry,
    function: Option<&ShadingFunction>,
    (space, bridges, intent): (&ColorSpace, &ColorBridges, CmykIntent),
    diag: &mut ShadingDiagnostics,
    color_diag: &mut ColorDiagnostics,
) -> Option<Arc<FunctionGrid>> {
    let Geometry::FunctionBased { domain, matrix } = *geometry else {
        return None;
    };
    let function = function?;
    diag.ramps_sampled += 1;
    let sampler = Sampler {
        function: function.clone(),
        space: space.clone(),
        bridges: bridges.clone(),
        intent,
    };
    let Some(grid) = FunctionGrid::new(sampler, (domain, matrix)) else {
        diag.note("type 1 shading has an empty /Domain or a non-invertible /Matrix, so no point has a colour");
        return None;
    };
    // An expensive function is probed at its corners and centre only: the
    // probe is unmetered, and the paint notes any failure it meets.
    let n = if (PROBE * PROBE) as u64 * grid.sampler.cost() <= MAX_FUNCTION_WORK / 64 {
        PROBE
    } else {
        3
    };
    let probe = grid.whole_domain(n, color_diag);
    if let Some(k) = probe.nodes.iter().position(Option::is_none) {
        diag.ramps_incomplete += 1;
        let at = grid.node_point(n, k);
        if grid.sampler.function.step_cap(&at).is_some() {
            diag.limits_reached
                .mark(crate::limits_reached::Limit::PsSteps);
        }
        let why = grid
            .failure(&at)
            .unwrap_or_else(|| "no colour for the result".to_owned());
        diag.note(&format!(
            "type 1 shading /Function failed at one or more samples ({why}); those cells paint nothing"
        ));
    }
    Some(Arc::new(grid))
}

/// What turns a domain point into sRGB.
#[derive(Debug, Clone)]
struct Sampler {
    function: ShadingFunction,
    space: ColorSpace,
    bridges: ColorBridges,
    intent: CmykIntent,
}

impl Sampler {
    /// sRGB at one domain point: what [`Self::many`] repeats for many.
    #[cfg(test)]
    fn at(&self, (u, v): (f64, f64), diag: &mut ColorDiagnostics) -> Option<[f32; 3]> {
        let mut raw = Vec::new();
        if !self.function.eval(&[u, v], &mut raw) {
            return None;
        }
        #[allow(clippy::cast_possible_truncation)]
        let comps: Vec<f32> = raw.iter().map(|v| *v as f32).collect();
        self.bridges
            .to_rgb(&self.space, &comps, self.intent, diag)
            .map(|c| [c.r, c.g, c.b])
    }

    /// Why evaluation at `inputs` fails, or `None` when it succeeds.
    fn failure(&self, inputs: &[f64]) -> Option<String> {
        let fs = match &self.function {
            ShadingFunction::Single(f) => std::slice::from_ref(f),
            ShadingFunction::PerComponent(fs) => fs.as_slice(),
        };
        fs.iter()
            .find_map(|f| f.eval(inputs).err().map(|e| e.to_string()))
    }

    /// [`pdfcer_function::function::PdfFunction::cost`] of one sample.
    fn cost(&self) -> u64 {
        let one = match &self.function {
            ShadingFunction::Single(f) => f.cost(),
            ShadingFunction::PerComponent(fs) => fs.iter().map(|f| f.cost()).sum(),
        };
        one.max(1)
    }
}

/// A type 1 shading's colour source, with its whole-domain lattice built on
/// first use.
#[derive(Debug)]
pub(crate) struct FunctionGrid {
    /// `/Domain` as `[xmin xmax ymin ymax]` (Table 78's order).
    domain: [f32; 4],
    /// `/Matrix`⁻¹: target space to domain space.
    from_target: tiny_skia::Transform,
    sampler: Sampler,
    /// The [`GRID`] lattice over the whole domain.
    base: OnceLock<Lattice>,
}

/// Sampled sRGB over a domain rectangle; `None` where the function failed.
#[derive(Debug, Clone)]
struct Lattice {
    /// Domain point of node `(0, 0)`.
    origin: [f32; 2],
    /// Lattice cells per domain unit, per axis.
    scale: [f32; 2],
    cols: usize,
    rows: usize,
    /// Row-major in `v`.
    nodes: Vec<Option<[f32; 3]>>,
}

/// What the graphics card needs of a [`FunctionGrid`] to repeat
/// [`FunctionGrid`]'s lookup bit for bit.
#[cfg(feature = "gpu")]
pub(crate) struct GridTerms<'a> {
    /// `/Domain` as `[xmin xmax ymin ymax]`.
    pub domain: [f32; 4],
    /// Lattice cells per domain unit, per axis.
    pub scale: [f32; 2],
    /// Target space to domain space.
    pub from_target: tiny_skia::Transform,
    /// The nodes, row-major in `y`, [`GRID`] a row.
    pub nodes: &'a [Option<[f32; 3]>],
}

impl FunctionGrid {
    /// `None` for an empty domain or a non-invertible `/Matrix`, under
    /// which no point has a colour.
    fn new(sampler: Sampler, (domain, matrix): ([f32; 4], [f32; 6])) -> Option<Self> {
        let [a, b, c, d, e, f] = matrix;
        let from_target = tiny_skia::Transform::from_row(a, b, c, d, e, f).invert()?;
        let [x0, x1, y0, y1] = domain;
        if !(x1 > x0 && y1 > y0) {
            return None;
        }
        Some(Self {
            domain,
            from_target,
            sampler,
            base: OnceLock::new(),
        })
    }

    /// This grid under `matrix` (domain → target, inverted in `f64`), with
    /// the sampler and any lattice already sampled shared: the lattice is
    /// over the domain, which a change of target space leaves alone.
    pub(super) fn with_matrix(&self, matrix: crate::gstate::Mat64) -> Option<Self> {
        Some(Self {
            domain: self.domain,
            from_target: matrix.invert()?.to_f32(),
            sampler: self.sampler.clone(),
            base: self.base.clone(),
        })
    }

    /// An `n` x `n` lattice over the whole domain.
    fn failure(&self, inputs: &[f64]) -> Option<String> {
        self.sampler.failure(inputs)
    }

    /// Domain point of node `k` of the `n × n` whole-domain lattice.
    fn node_point(&self, n: usize, k: usize) -> [f64; 2] {
        let [x0, x1, y0, y1] = self.domain;
        #[allow(clippy::cast_precision_loss)] // n is at most GRID
        let step = |lo: f32, hi: f32, i: usize| {
            f64::from(lo) + f64::from(hi - lo) * i as f64 / (n - 1) as f64
        };
        [step(x0, x1, k % n), step(y0, y1, k / n)]
    }

    fn whole_domain(&self, n: usize, diag: &mut ColorDiagnostics) -> Lattice {
        let [x0, x1, y0, y1] = self.domain;
        let points: Vec<f64> = (0..n * n).flat_map(|k| self.node_point(n, k)).collect();
        let mut nodes = Vec::with_capacity(n * n);
        self.sampler
            .many(&points, &mut batch::Batch::default(), diag, &mut nodes);
        #[allow(clippy::cast_precision_loss)]
        let last = (n - 1) as f32;
        Lattice {
            origin: [x0, y0],
            scale: [last / (x1 - x0), last / (y1 - y0)],
            cols: n,
            rows: n,
            nodes,
        }
    }

    fn base(&self) -> &Lattice {
        self.base
            .get_or_init(|| self.whole_domain(GRID, &mut ColorDiagnostics::default()))
    }

    /// The grid's terms for the graphics card, `None` when the [`GRID`]
    /// lattice is coarser than device pixels under `to_target` or would
    /// spend more than [`MAX_FUNCTION_WORK`] to build (the paint is then
    /// rasterised on the CPU, adaptively).
    #[cfg(feature = "gpu")]
    pub(crate) fn gpu_terms(&self, to_target: tiny_skia::Transform) -> Option<GridTerms<'_>> {
        if !self.base_fits(self.per_unit(to_target)?) {
            return None;
        }
        let base_cost = (GRID * GRID) as u64 * self.sampler.cost();
        if self.base.get().is_none() && base_cost > MAX_FUNCTION_WORK {
            return None;
        }
        let base = self.base();
        Some(GridTerms {
            domain: self.domain,
            scale: base.scale,
            from_target: self.from_target,
            nodes: &base.nodes,
        })
    }

    /// The domain point of target-space `pt`, or `None` outside the domain.
    fn domain_point(&self, mut pt: tiny_skia::Point) -> Option<(f32, f32)> {
        self.from_target.map_point(&mut pt);
        let [x0, x1, y0, y1] = self.domain;
        ((x0..=x1).contains(&pt.x) && (y0..=y1).contains(&pt.y)).then_some((pt.x, pt.y))
    }
}

impl Lattice {
    /// The colour at domain point `(x, y)`, or `None` beside a failed node.
    fn at(&self, (x, y): (f32, f32)) -> Option<[f32; 3]> {
        #[allow(clippy::cast_precision_loss)]
        let (lu, lv) = ((self.cols - 1) as f32, (self.rows - 1) as f32);
        let (u, v) = (
            (x - self.origin[0]) * self.scale[0],
            (y - self.origin[1]) * self.scale[1],
        );
        // In 0..=side-2 after the clamp, so the cast is exact.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let cell = |t: f32, last: f32| t.floor().clamp(0.0, last - 1.0) as usize;
        let (i, j) = (cell(u, lu), cell(v, lv));
        #[allow(clippy::cast_precision_loss)]
        let (fu, fv) = (u - i as f32, v - j as f32);
        let node = |di: usize, dj: usize| {
            self.nodes
                .get((j + dj) * self.cols + i + di)
                .copied()
                .flatten()
        };
        let (c00, c10, c01, c11) = (node(0, 0)?, node(1, 0)?, node(0, 1)?, node(1, 1)?);
        let mut out = [0.0; 3];
        for (k, o) in out.iter_mut().enumerate() {
            let ch = |c: [f32; 3]| c.get(k).copied().unwrap_or(0.0);
            // Unfused, so the graphics card repeats it exactly.
            let top = fu * (ch(c10) - ch(c00)) + ch(c00);
            let bottom = fu * (ch(c11) - ch(c01)) + ch(c01);
            *o = fv * (bottom - top) + top;
        }
        Some(out)
    }
}

/// Paint `shading`'s `grid` over `region`, as [`Shading::paint`] does for
/// types 2 and 3, charging `work`. Returns the pixels written.
#[allow(clippy::too_many_arguments)]
pub(super) fn paint<T: ShadeTarget>(
    shading: &Shading,
    grid: &FunctionGrid,
    to_target: tiny_skia::Transform,
    region: (i32, i32, i32, i32),
    clip: Option<&tiny_skia::Mask>,
    alpha: f32,
    pixmap: &mut T,
    work: &FunctionWork,
) -> usize {
    let (width, height) = pixmap.size();
    // Pixmap sides are far below `i32::MAX`.
    #[allow(clippy::cast_possible_wrap)]
    let (width, height) = (width as i32, height as i32);
    let (x_lo, y_lo) = (region.0.max(0), region.1.max(0));
    let (x_hi, y_hi) = (region.2.min(width), region.3.min(height));
    if x_lo >= x_hi || y_lo >= y_hi {
        return 0;
    }
    let Some(lattice) = grid.view(to_target, (x_lo, y_lo, x_hi, y_hi), work) else {
        return 0;
    };
    let alpha = alpha.clamp(0.0, 1.0);
    let mut painted = 0;
    for py in y_lo..y_hi {
        for px in x_lo..x_hi {
            let Some((pt, coverage)) = target_at(shading, to_target, px, py, width, clip) else {
                continue;
            };
            let Some(rgb) = grid.domain_point(pt).and_then(|p| lattice.at(p)) else {
                continue;
            };
            // Both are non-negative and inside the pixmap.
            #[allow(clippy::cast_sign_loss)]
            let idx = (py as usize) * (width as usize) + (px as usize);
            let a = alpha * coverage;
            painted += usize::from(pixmap.over(idx, unit_terms(rgb, a), a));
        }
    }
    painted
}

/// Domain units per device pixel step, as `[du/dx, du/dy, dv/dx, dv/dy]`.
fn jacobian(grid: &FunctionGrid, to_target: tiny_skia::Transform) -> [f64; 4] {
    let m = grid.from_target.pre_concat(to_target);
    [m.sx, m.kx, m.ky, m.sy].map(f64::from)
}

impl FunctionGrid {
    /// The lattice a paint over pixel `region` looks colours up in.
    fn view(
        &self,
        to_target: tiny_skia::Transform,
        region: (i32, i32, i32, i32),
        work: &FunctionWork,
    ) -> Option<Cow<'_, Lattice>> {
        let per_unit = self.per_unit(to_target)?;
        let fits = self.base_fits(per_unit);
        let base_cost = (GRID * GRID) as u64 * self.sampler.cost();
        if fits && (self.base.get().is_some() || base_cost <= work.left()) {
            if self.base.get().is_none() {
                work.charge(base_cost);
                work.charge_measured(base_cost);
            }
            return Some(Cow::Borrowed(self.base()));
        }
        let area = self.visible(to_target, region, per_unit)?;
        let sampled = adaptive::sample(&self.sampler, area, work);
        work.coarse
            .set(work.coarse.get() + usize::from(sampled.coarse));
        work.failed
            .set(work.failed.get() + usize::from(sampled.failed));
        work.step_capped
            .set(work.step_capped.get() + usize::from(sampled.step_capped));
        Some(Cow::Owned(sampled.lattice))
    }

    /// Device pixels per domain unit along each domain axis (the columns of
    /// the pixel-to-domain Jacobian's inverse); `None` when degenerate.
    fn per_unit(&self, to_target: tiny_skia::Transform) -> Option<[f64; 2]> {
        let [dudx, dudy, dvdx, dvdy] = jacobian(self, to_target);
        let det = dudx * dvdy - dudy * dvdx;
        if !det.is_finite() || det == 0.0 {
            return None;
        }
        Some([dvdy.hypot(dvdx) / det.abs(), dudy.hypot(dudx) / det.abs()])
    }

    /// Whether the [`GRID`] lattice has a node for every device pixel.
    fn base_fits(&self, per_unit: [f64; 2]) -> bool {
        let [x0, x1, y0, y1] = self.domain.map(f64::from);
        #[allow(clippy::cast_precision_loss)]
        let last = (GRID - 1) as f64;
        (x1 - x0) * per_unit[0] <= last && (y1 - y0) * per_unit[1] <= last
    }

    /// The part of the domain under pixel `region`, `None` when none is.
    fn visible(
        &self,
        to_target: tiny_skia::Transform,
        (x_lo, y_lo, x_hi, y_hi): (i32, i32, i32, i32),
        per_unit: [f64; 2],
    ) -> Option<adaptive::Area> {
        let m = self.from_target.pre_concat(to_target);
        #[allow(clippy::cast_precision_loss)]
        let corners = [(x_lo, y_lo), (x_hi, y_lo), (x_lo, y_hi), (x_hi, y_hi)].map(|(x, y)| {
            let mut p = tiny_skia::Point::from_xy(x as f32, y as f32);
            m.map_point(&mut p);
            [f64::from(p.x), f64::from(p.y)]
        });
        let [x0, x1, y0, y1] = self.domain.map(f64::from);
        let range = |pick: fn(&[f64; 2]) -> f64, lo: f64, hi: f64| {
            let (mn, mx) = corners
                .iter()
                .map(pick)
                .fold((f64::MAX, f64::MIN), |(mn, mx), c| (mn.min(c), mx.max(c)));
            let (mn, mx) = (mn.max(lo), mx.min(hi));
            if mn > mx {
                None
            } else if mn == mx {
                Some((lo, hi))
            } else {
                Some((mn, mx))
            }
        };
        let (u0, u1) = range(|c| c[0], x0, x1)?;
        let (v0, v1) = range(|c| c[1], y0, y1)?;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let cells = |span: f64, per: f64| ((span * per).ceil().min(1e9) as usize).max(1);
        Some(adaptive::Area {
            lo: [u0, v0],
            hi: [u1, v1],
            cells: [cells(u1 - u0, per_unit[0]), cells(v1 - v0, per_unit[1])],
        })
    }
}
