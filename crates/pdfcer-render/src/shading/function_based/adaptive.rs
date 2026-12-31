//! The adaptive lattice of a type 1 paint (ISO 32000-2 §8.7.4.4.1: a
//! reader may compute a subset of the points and interpolate the rest
//! within the smoothness tolerance; spec RAG `SH10`, `SH12`, `SH44`).

use super::{FLAT, FunctionWork, Lattice, MAX_VIEW_NODES, Sampler};
use crate::color::ColorDiagnostics;

/// The part of `/Domain` a paint covers and the lattice cells per axis
/// that put one node on each device pixel.
#[derive(Debug, Clone, Copy)]
pub(super) struct Area {
    pub lo: [f64; 2],
    pub hi: [f64; 2],
    pub cells: [usize; 2],
}

/// A sampled lattice and whether it ended coarser than device pixels.
pub(super) struct Sampled {
    pub lattice: Lattice,
    pub coarse: bool,
    pub failed: bool,
    /// Whether the first failed node stopped at the type 4 step cap.
    pub step_capped: bool,
}

/// Nodes of a lattice being refined, and what has been evaluated.
struct Nodes<'a> {
    sampler: &'a Sampler,
    area: Area,
    cols: usize,
    /// Whether each node is set, and its colour.
    slots: Vec<(bool, Option<[f32; 3]>)>,
    evals: u64,
    diag: ColorDiagnostics,
}

impl Nodes<'_> {
    fn eval(&mut self, i: usize, j: usize) {
        let sampler = self.sampler;
        let [u, v] = self.point(i, j);
        let Some(slot) = self.slots.get_mut(j * self.cols + i) else {
            return;
        };
        if slot.0 {
            return;
        }
        *slot = (true, sampler.at((u, v), &mut self.diag));
        self.evals += 1;
    }

    /// Domain point of node `(i, j)`.
    fn point(&self, i: usize, j: usize) -> [f64; 2] {
        let [cx, cy] = self.area.cells;
        #[allow(clippy::cast_precision_loss)]
        let at = |lo: f64, hi: f64, n: usize, c: usize| lo + (hi - lo) * n as f64 / c as f64;
        [
            at(self.area.lo[0], self.area.hi[0], i, cx),
            at(self.area.lo[1], self.area.hi[1], j, cy),
        ]
    }

    /// Whether the first node that failed stopped at the type 4 step cap.
    fn step_capped(&self) -> bool {
        let first = self.slots.iter().position(|&(set, v)| set && v.is_none());
        first.is_some_and(|k| {
            let at = self.point(k % self.cols, k / self.cols);
            self.sampler.function.step_cap(&at).is_some()
        })
    }

    fn get(&self, i: usize, j: usize) -> Option<[f32; 3]> {
        self.slots.get(j * self.cols + i).and_then(|s| s.1)
    }

    fn set(&mut self, i: usize, j: usize, value: Option<[f32; 3]>) {
        if let Some(slot) = self.slots.get_mut(j * self.cols + i)
            && !slot.0
        {
            *slot = (true, value);
        }
    }

    /// Whether the cell of side `h` at `(i, j)` must be split: its corners
    /// differ by more than [`FLAT`], or some but not all of them failed.
    fn needs_split(&self, i: usize, j: usize, h: usize) -> bool {
        let corners = [
            self.get(i, j),
            self.get(i + h, j),
            self.get(i, j + h),
            self.get(i + h, j + h),
        ];
        let failed = corners.iter().filter(|c| c.is_none()).count();
        if failed > 0 {
            return failed < 4;
        }
        let mut lo = [f32::MAX; 3];
        let mut hi = [f32::MIN; 3];
        for c in corners.into_iter().flatten() {
            for ((l, h), v) in lo.iter_mut().zip(hi.iter_mut()).zip(c) {
                (*l, *h) = (l.min(v), h.max(v));
            }
        }
        lo.iter().zip(&hi).any(|(l, h)| h - l > FLAT)
    }
}

/// Sample `area` with `sampler`, charging `work`: every node at device
/// resolution when the work allows, else a coarse lattice refined where
/// colour changes until the work is spent.
pub(super) fn sample(sampler: &Sampler, area: Area, work: &FunctionWork) -> Sampled {
    let (mut area, capped) = cap(area);
    let cost = sampler.cost();
    let [cx, cy] = area.cells;
    let coarse_nodes = |s: usize| (cx.div_ceil(s) as u64 + 1) * (cy.div_ceil(s) as u64 + 1);
    let mut step = 1;
    while step < cx.max(cy) && coarse_nodes(step).saturating_mul(cost) > work.left() / 2 {
        step *= 2;
    }
    area.cells = [cx.div_ceil(step) * step, cy.div_ceil(step) * step];
    let [cols, rows] = area.cells.map(|c| c + 1);
    let mut nodes = Nodes {
        sampler,
        area,
        cols,
        slots: vec![(false, None); cols * rows],
        evals: 0,
        diag: ColorDiagnostics::default(),
    };
    for j in (0..rows).step_by(step) {
        for i in (0..cols).step_by(step) {
            nodes.eval(i, j);
        }
    }
    work.charge(nodes.evals.saturating_mul(cost));
    let stopped = refine(&mut nodes, step, cost, work);
    let failed = nodes.slots.iter().any(|&(set, v)| set && v.is_none());
    let step_capped = failed && nodes.step_capped();
    fill(&mut nodes, step);
    let ([u0, v0], [u1, v1], [cx, cy]) = (area.lo, area.hi, area.cells);
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    let lattice = Lattice {
        origin: [u0 as f32, v0 as f32],
        scale: [
            (cx as f64 / (u1 - u0)) as f32,
            (cy as f64 / (v1 - v0)) as f32,
        ],
        cols,
        rows,
        nodes: nodes.slots.into_iter().map(|s| s.1).collect(),
    };
    Sampled {
        lattice,
        coarse: capped || stopped,
        failed,
        step_capped,
    }
}

/// `area` with at most [`MAX_VIEW_NODES`] nodes, and whether it was cut.
fn cap(mut area: Area) -> (Area, bool) {
    let [cx, cy] = area.cells.map(|c| c.max(1));
    area.cells = [cx, cy];
    let nodes = (cx as u64 + 1) * (cy as u64 + 1);
    if nodes <= MAX_VIEW_NODES {
        return (area, false);
    }
    #[allow(clippy::cast_precision_loss)]
    let shrink = (MAX_VIEW_NODES as f64 / nodes as f64).sqrt();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let scaled = |c: usize| ((c as f64 * shrink).floor() as usize).max(1);
    area.cells = [scaled(cx), scaled(cy)];
    (area, true)
}

/// Split cells breadth first from side `step` down to one node per device
/// pixel. Returns `true` when the work ran out with cells still to split.
fn refine(nodes: &mut Nodes<'_>, step: usize, cost: u64, work: &FunctionWork) -> bool {
    let [cx, cy] = nodes.area.cells;
    let mut cells: Vec<(usize, usize)> = (0..cy)
        .step_by(step)
        .flat_map(|j| (0..cx).step_by(step).map(move |i| (i, j)))
        .collect();
    let mut h = step;
    while h > 1 {
        cells.retain(|&(i, j)| nodes.needs_split(i, j, h));
        if cells.is_empty() {
            return false;
        }
        let worst = (cells.len() as u64).saturating_mul(5).saturating_mul(cost);
        if worst > work.left() {
            return true;
        }
        let half = h / 2;
        let before = nodes.evals;
        let mut next = Vec::with_capacity(cells.len() * 4);
        for &(i, j) in &cells {
            for (di, dj) in [(half, 0), (0, half), (half, half), (h, half), (half, h)] {
                nodes.eval(i + di, j + dj);
            }
            next.extend([(i, j), (i + half, j), (i, j + half), (i + half, j + half)]);
        }
        work.charge((nodes.evals - before).saturating_mul(cost));
        cells = next;
        h = half;
    }
    false
}

/// Give every unevaluated node the bilinear value of the cell it lies in,
/// coarse to fine, so each level's corners are set before its midpoints.
fn fill(nodes: &mut Nodes<'_>, step: usize) {
    let [cx, cy] = nodes.area.cells;
    let mut h = step;
    while h > 1 {
        let half = h / 2;
        for j in (0..cy).step_by(h) {
            for i in (0..cx).step_by(h) {
                let [a, b, c, d] =
                    [(i, j), (i + h, j), (i, j + h), (i + h, j + h)].map(|(x, y)| nodes.get(x, y));
                nodes.set(i + half, j, mean(&[a, b]));
                nodes.set(i, j + half, mean(&[a, c]));
                nodes.set(i + h, j + half, mean(&[b, d]));
                nodes.set(i + half, j + h, mean(&[c, d]));
                nodes.set(i + half, j + half, mean(&[a, b, c, d]));
            }
        }
        h = half;
    }
}

/// The mean of `values`, or `None` if any is `None`.
fn mean(values: &[Option<[f32; 3]>]) -> Option<[f32; 3]> {
    let mut sum = [0.0f32; 3];
    for v in values {
        let v = (*v)?;
        for (s, c) in sum.iter_mut().zip(v) {
            *s += c;
        }
    }
    #[allow(clippy::cast_precision_loss)]
    let n = values.len() as f32;
    Some(sum.map(|s| s / n))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

    use std::sync::Arc;

    use pdfcer_function::function::PdfFunction;
    use pdfcer_model::PdfVersion;
    use pdfcer_model::graph::ObjectGraph;
    use pdfcer_model::object::{Dict, Name, ObjId, Object, Stream};
    use pdfcer_model::span::ByteSpan;
    use pdfcer_model::view::DocumentView;

    use super::super::MAX_FUNCTION_WORK;
    use super::*;
    use crate::color::ColorSpace;
    use crate::shading::ShadingFunction;

    struct NoObjects;

    impl ObjectGraph for NoObjects {
        fn value(&self, _: ObjId) -> Option<&Object> {
            None
        }
        fn trailer_entry(&self, _: &[u8]) -> Option<&Object> {
            None
        }
    }

    /// An RGB sampler running type 4 `program` over `[0 1 0 1]`.
    fn sampler(program: &str) -> Sampler {
        let reals = |v: &[f64]| Object::Array(v.iter().map(|&x| Object::Real(x)).collect());
        let mut dict = Dict::new();
        dict.insert(Name::from(&b"FunctionType"[..]), Object::Integer(4));
        dict.insert(Name::from(&b"Domain"[..]), reals(&[0.0, 1.0, 0.0, 1.0]));
        dict.insert(
            Name::from(&b"Range"[..]),
            reals(&[0.0, 1.0, 0.0, 1.0, 0.0, 1.0]),
        );
        let stream = Stream {
            dict,
            data_span: ByteSpan::new(0, program.len()),
        };
        let view = DocumentView::new(
            &NoObjects,
            program.as_bytes(),
            PdfVersion { major: 1, minor: 7 },
        );
        let f = PdfFunction::load(&view, &Object::Stream(stream)).expect("loads");
        Sampler {
            function: ShadingFunction::Single(Arc::new(f)),
            space: ColorSpace::DeviceRgb,
            bridges: crate::icc::ColorBridges::default(),
            intent: pdfcer_color::color::CmykIntent::default(),
        }
    }

    fn area(cells: usize) -> Area {
        Area {
            lo: [0.0, 0.0],
            hi: [1.0, 1.0],
            cells: [cells, cells],
        }
    }

    /// Red rising with `x`: smooth, so it is never flat across a cell.
    const RAMP: &str = "{ pop 0 0 }";

    #[test]
    fn an_affordable_paint_evaluates_every_node() {
        let work = FunctionWork::default();
        let s = sample(&sampler(RAMP), area(64), &work);
        assert!(!s.coarse && !s.failed);
        assert_eq!((s.lattice.cols, s.lattice.rows), (65, 65));
        assert_eq!(work.spent.get(), 65 * 65 * sampler(RAMP).cost());
    }

    /// Past the budget the lattice is coarser but still covers the whole
    /// area, and the paint says so.
    #[test]
    fn a_spent_budget_samples_coarsely_over_the_whole_area() {
        let work = FunctionWork::default();
        let cost = sampler(RAMP).cost();
        work.charge(MAX_FUNCTION_WORK - 200 * cost);
        let s = sample(&sampler(RAMP), area(256), &work);
        assert!(s.coarse);
        assert!(s.lattice.nodes.iter().all(Option::is_some));
        let mid = s.lattice.at((0.5, 0.5)).expect("covered")[0];
        assert!((mid - 0.5).abs() < 0.02, "{mid}");
        assert!(work.spent.get() <= MAX_FUNCTION_WORK);
    }

    /// A cell whose corners agree is interpolated; one that changes is
    /// split down to single cells.
    #[test]
    fn refinement_follows_the_colour_change() {
        let work = FunctionWork::default();
        let step = "{ pop 0.5 ge { 1 } { 0 } ifelse 0 0 }";
        work.charge(MAX_FUNCTION_WORK - 8000 * sampler(step).cost());
        let s = sample(&sampler(step), area(256), &work);
        assert!(!s.coarse, "the edge was refined to one cell");
        assert!(s.lattice.at((0.49, 0.3)).expect("covered")[0] < 0.01);
        assert!(s.lattice.at((0.51, 0.7)).expect("covered")[0] > 0.99);
    }
}
