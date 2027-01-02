//! Many domain points through a [`Sampler`] at once. A type 4 function
//! (ISO 32000-1 §7.10.5) that compiles is run over groups of points; every
//! value is the one [`Sampler::at`] gives.

use pdfcer_function::function::{BatchScratch, PdfFunction};

use super::Sampler;
use crate::color::ColorDiagnostics;
use crate::shading::ShadingFunction;

/// [`PdfFunction::eval_batch`] work units charged as one unit of
/// [`PdfFunction::cost`]. Compiled lanes were measured at 16 to 43 times
/// the interpreter's rate per unit; the low end keeps a budget a bound on
/// time.
const COMPILED_RATE: u64 = 16;

/// Working memory of [`Sampler::many`], reusable across calls.
#[derive(Debug, Default)]
pub(super) struct Batch {
    scratch: BatchScratch,
    /// The function outputs of every point, one point after another.
    raw: Vec<f64>,
    ok: Vec<bool>,
    part: Vec<f64>,
    done: Vec<bool>,
    one: Vec<f64>,
}

impl Batch {
    /// Run `f` at every point, writing its first `width` outputs at column
    /// `col` of the `stride`-wide rows of `raw`. Returns the work done in
    /// [`PdfFunction::cost`] units.
    fn run(
        &mut self,
        f: &PdfFunction,
        points: &[f64],
        (col, width, stride): (usize, usize, usize),
    ) -> u64 {
        let n = self.ok.len();
        let outs = f.outputs().max(1);
        self.part.clear();
        self.part.resize(n * outs, 0.0);
        self.done.clear();
        self.done.resize(n, false);
        let mut compiled = 0;
        if f.batches() {
            compiled = f.eval_batch(&mut self.scratch, points, &mut self.part, &mut self.done);
        }
        let mut work = compiled.div_ceil(COMPILED_RATE);
        let rows = self
            .part
            .chunks_exact(outs)
            .zip(self.raw.chunks_exact_mut(stride.max(1)));
        let lanes = points
            .as_chunks::<2>()
            .0
            .iter()
            .zip(&self.done)
            .zip(&mut self.ok);
        for ((values, row), ((point, &done), ok)) in rows.zip(lanes) {
            let mut values = values;
            if !done {
                work = work.saturating_add(f.cost().max(1));
                *ok &= f.eval_into(point, &mut self.one).is_ok();
                values = &self.one;
            }
            let (Some(from), Some(to)) = (values.get(..width), row.get_mut(col..col + width))
            else {
                *ok = false;
                continue;
            };
            to.copy_from_slice(from);
        }
        work
    }
}

impl Sampler {
    /// sRGB at each `(u, v)` pair of `points`, appended to `out`: what
    /// [`Self::at`] gives for each, in order. Returns the work done in
    /// [`PdfFunction::cost`] units, which is [`Self::cost`] per point for a
    /// function that does not compile and less for one that does.
    pub(super) fn many(
        &self,
        points: &[f64],
        batch: &mut Batch,
        diag: &mut ColorDiagnostics,
        out: &mut Vec<Option<[f32; 3]>>,
    ) -> u64 {
        let n = points.len() / 2;
        let stride = self.function.outputs();
        batch.raw.clear();
        batch.raw.resize(n * stride, 0.0);
        batch.ok.clear();
        batch.ok.resize(n, true);
        let work = match &self.function {
            ShadingFunction::Single(f) => batch.run(f, points, (0, stride, stride)),
            ShadingFunction::PerComponent(fs) => {
                let each = fs
                    .iter()
                    .enumerate()
                    .map(|(col, f)| batch.run(f, points, (col, 1, stride)));
                each.fold(0u64, u64::saturating_add)
            }
        };
        let mut comps = Vec::with_capacity(stride);
        let rows = batch
            .raw
            .chunks_exact(stride.max(1))
            .chain(std::iter::repeat(&[][..]));
        for (row, &ok) in rows.zip(&batch.ok) {
            comps.clear();
            #[allow(clippy::cast_possible_truncation)]
            comps.extend(row.iter().map(|v| *v as f32));
            let rgb = ok.then(|| self.bridges.to_rgb(&self.space, &comps, self.intent, diag));
            out.push(rgb.flatten().map(|c| [c.r, c.g, c.b]));
        }
        work
    }
}
