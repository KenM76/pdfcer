//! Axis-aligned images drawn source-over without tiny-skia's pipeline.
//!
//! An upright image samples the same columns in every row and the same rows
//! in every column, so where each device column lands is worked out once.
//! Coverage still comes from tiny-skia's own scan converter, as a mask, and
//! every sample is weighed in the pipeline's order and arithmetic (see
//! [`crate::exact_over`]), so the result is the pipeline's, byte for byte.
//! Anything else (rotated, blended, too large, another mask size) is
//! declined and drawn by the pipeline.

use std::cell::RefCell;

use tiny_skia::{BlendMode, FillRule, FilterQuality, Mask, Path, Pixmap, Transform};

use crate::device_clip::{FitMask, row_origin};
use crate::exact_over::{Px, UNIT, over, over_row, pixels, pixels_mut, unit};

/// Above this side tiny-skia tiles a fill and re-derives the shader per tile.
const MAX_SIDE: u32 = 8191;
/// Path verbs of a placement; an image outline is a quadrilateral.
const MAX_VERBS: usize = 16;

/// One image placement, in the terms tiny-skia's pattern shader takes.
pub(crate) struct Draw<'a> {
    pub(crate) texels: &'a Pixmap,
    /// Texel space to `path`'s space.
    pub(crate) to_path: Transform,
    pub(crate) path: &'a Path,
    pub(crate) ctm: Transform,
    pub(crate) quality: FilterQuality,
    /// In `0..=1`.
    pub(crate) opacity: f32,
    pub(crate) blend: BlendMode,
    pub(crate) anti_alias: bool,
    pub(crate) clip: Option<&'a Mask>,
}

thread_local! {
    /// A zeroed page-sized mask, kept from one image to the next.
    static SPARE: RefCell<Option<Mask>> = const { RefCell::new(None) };
}

#[cfg(test)]
thread_local! {
    /// Lets a test render the same page with and without this route.
    pub(crate) static DISABLED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Free the spare mask. Called when a page is finished.
pub(crate) fn release_spare() {
    SPARE.with_borrow_mut(|s| *s = None);
}

/// Draw `d` into `dst`. `false`, with nothing drawn, when this route does
/// not apply.
pub(crate) fn draw(dst: &mut Pixmap, d: &Draw<'_>) -> bool {
    #[cfg(test)]
    if DISABLED.with(std::cell::Cell::get) {
        return false;
    }
    let (w, h) = (dst.width(), dst.height());
    let clip_fits = d.clip.is_none_or(|m| (m.width(), m.height()) == (w, h));
    if d.blend != BlendMode::SourceOver
        || d.quality == FilterQuality::Bicubic
        || w.max(h) > MAX_SIDE
        || d.path.len() > MAX_VERBS
        || !clip_fits
    {
        return false;
    }
    #[allow(clippy::cast_precision_loss)] // a row index
    let place = d.ctm.post_translate(0.0, -(row_origin() as f32));
    let Some(inverse) = d.to_path.post_concat(place).invert() else {
        return false;
    };
    if inverse.kx != 0.0 || inverse.ky != 0.0 || !inverse.is_finite() {
        return false;
    }
    let spare = SPARE.with_borrow_mut(Option::take);
    let Some(mut cover) = spare
        .filter(|m| (m.width(), m.height()) == (w, h))
        .or_else(|| Mask::new(w, h))
    else {
        return false;
    };
    let area = cover.fill_path_fit(d.path, FillRule::Winding, d.anti_alias, d.ctm);
    paint(dst, d, inverse, &cover, area);
    crate::clip_pool::clear(&mut cover, area);
    SPARE.with_borrow_mut(|s| *s = Some(cover));
    true
}

/// How much of a pixel the image covers: a run's, or one pixel's.
#[derive(Clone, Copy)]
struct Weight {
    opacity: f32,
    /// Edge coverage and clip, for a pixel not wholly inside both.
    edge: Option<(u8, u8)>,
}

impl Weight {
    const WHOLE: Self = Self {
        opacity: 1.0,
        edge: None,
    };

    /// `s` weighed as the pipeline weighs it. Its opacity stage and its
    /// edge stage read one shared field, so an edge pixel of a translucent
    /// image takes the edge coverage twice and the opacity not at all.
    #[inline(always)]
    fn apply(self, s: [f32; 4]) -> [f32; 4] {
        let Some((cover, clip)) = self.edge else {
            return s.map(|v| v * self.opacity);
        };
        let m = f32::from(clip) / 255.0;
        if cover == u8::MAX {
            return s.map(|v| v * self.opacity * m);
        }
        let c = f32::from(cover) * UNIT;
        let first = if self.opacity < 1.0 { c } else { 1.0 };
        s.map(|v| v * first * m * c)
    }
}

/// Composite the covered part of `area`.
fn paint(
    dst: &mut Pixmap,
    d: &Draw<'_>,
    inverse: Transform,
    cover: &Mask,
    (x0, y0, x1, y1): crate::clip_pool::Dirty,
) {
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let width = dst.width() as usize;
    let span = |y: u32| y as usize * width + x0 as usize..y as usize * width + x1 as usize;
    let mut sampler = Sampler::new(d, inverse, x0..x1);
    for y in y0..y1 {
        let (Some(row), Some(cov)) = (pixels_mut(dst).get_mut(span(y)), cover.data().get(span(y)))
        else {
            return;
        };
        let clip = d.clip.and_then(|m| m.data().get(span(y)));
        sampler.seek(y);
        let mut x = 0;
        while x < cov.len() {
            let (len, kind) = run(cov, clip, x);
            let weight = match kind {
                Run::Clear => {
                    x += len;
                    continue;
                }
                Run::Whole => Weight {
                    opacity: d.opacity,
                    ..Weight::WHOLE
                },
                Run::Edge(c, m) => Weight {
                    opacity: d.opacity,
                    edge: Some((c, m)),
                },
            };
            sampler.composite(row, x..x + len, weight);
            x += len;
        }
    }
}

enum Run {
    Clear,
    Whole,
    Edge(u8, u8),
}

/// The run of like coverage starting at `x`: its length and kind.
fn run(cov: &[u8], clip: Option<&[u8]>, x: usize) -> (usize, Run) {
    let at = |s: &[u8]| s.get(x).copied().unwrap_or(0);
    let (c, m) = (at(cov), clip.map_or(u8::MAX, at));
    let len = |s: &[u8], v: u8| same(s.get(x..).unwrap_or_default(), v);
    if c == 0 {
        return (len(cov, 0), Run::Clear);
    }
    if m == 0 {
        return (clip.map_or(1, |s| len(s, 0)), Run::Clear);
    }
    if c == u8::MAX && m == u8::MAX {
        let n = len(cov, c);
        return (clip.map_or(n, |s| len(s, m).min(n)), Run::Whole);
    }
    (1, Run::Edge(c, m))
}

/// How many bytes at the front of `s` equal `v`; at least 1.
fn same(s: &[u8], v: u8) -> usize {
    const WIDE: usize = 32;
    let blocks = s.as_chunks::<WIDE>().0;
    let whole = blocks.iter().take_while(|b| **b == [v; WIDE]).count() * WIDE;
    let rest = s.get(whole..).unwrap_or_default();
    (whole + rest.iter().take_while(|b| **b == v).count()).max(1)
}

/// A device coordinate along one axis, in texels: the one or two samples it
/// reads and the second one's share.
#[derive(Clone, Copy)]
struct Tap {
    near: u32,
    far: u32,
    share: f32,
}

/// Maps the device pixel `i` along one axis, exactly as the pipeline's
/// seed, transform and pad stages do.
#[derive(Clone, Copy)]
struct Axis {
    scale: f32,
    shift: f32,
    /// Texels along the axis.
    len: u32,
    smooth: bool,
}

impl Axis {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )] // clamped to the texels before every cast
    fn tap(self, i: u32) -> Tap {
        let last = f32::from_bits((self.len as f32).to_bits() - 1);
        let texel = |v: f32| {
            let v = if v > 0.0 { v } else { 0.0 };
            (if v < last { v } else { last }) as u32
        };
        let v = (i as f32 + 0.5) * self.scale + self.shift;
        if !self.smooth {
            let near = texel(v);
            return Tap {
                near,
                far: near,
                share: 0.0,
            };
        }
        let centre = v + 0.5;
        let low = v - 0.5;
        Tap {
            near: texel(low),
            far: texel(low + 1.0),
            share: centre - centre.floor(),
        }
    }
}

/// The image as one device row at a time.
struct Sampler<'a> {
    texels: &'a Pixmap,
    columns: Vec<Tap>,
    down: Axis,
    row: Tap,
    /// Nearest only: the gathered pixels, and the texel row and run they
    /// are for.
    line: Vec<Px>,
    line_of: (u32, std::ops::Range<usize>),
    /// Smooth only: two texel rows in unit scale, from column `first` on,
    /// and which rows they are.
    rows: [(Option<u32>, Vec<[f32; 4]>); 2],
    first: u32,
    last: u32,
}

impl<'a> Sampler<'a> {
    fn new(d: &Draw<'a>, inverse: Transform, span: std::ops::Range<u32>) -> Self {
        // The pipeline samples a 1:1 placement Nearest whatever was asked.
        let smooth = d.quality == FilterQuality::Bilinear
            && !(inverse.is_identity() || inverse.is_translate());
        let across = Axis {
            scale: inverse.sx,
            shift: inverse.tx,
            len: d.texels.width(),
            smooth,
        };
        let columns: Vec<Tap> = span.map(|x| across.tap(x)).collect();
        let ends = columns.iter().flat_map(|t| [t.near, t.far]);
        Self {
            texels: d.texels,
            down: Axis {
                scale: inverse.sy,
                shift: inverse.ty,
                len: d.texels.height(),
                smooth,
            },
            row: Tap {
                near: 0,
                far: 0,
                share: 0.0,
            },
            line: Vec::new(),
            line_of: (0, 0..0),
            rows: [(None, Vec::new()), (None, Vec::new())],
            first: ends.clone().min().unwrap_or(0),
            last: ends.max().unwrap_or(0),
            columns,
        }
    }

    /// Move to device row `y`.
    fn seek(&mut self, y: u32) {
        self.row = self.down.tap(y);
        if !self.down.smooth {
            return;
        }
        let (near, far) = (self.row.near, self.row.far);
        if self.rows[1].0 == Some(near) || self.rows[0].0 == Some(far) {
            self.rows.swap(0, 1);
        }
        for (slot, want) in self.rows.iter_mut().zip([near, far]) {
            if slot.0 != Some(want) {
                let texels = texel_row(self.texels, want);
                let texels = texels.get(self.first as usize..=self.last as usize);
                slot.1.clear();
                slot.1
                    .extend(texels.unwrap_or_default().iter().map(|p| unit(*p)));
                slot.0 = Some(want);
            }
        }
    }

    /// Composite the pixels `run` of the current row, all of one weight.
    fn composite(&mut self, row: &mut [Px], run: std::ops::Range<usize>, weight: Weight) {
        let Some(out) = row.get_mut(run.clone()) else {
            return;
        };
        if self.down.smooth {
            self.smooth(out, run, weight);
            return;
        }
        let key = (self.row.near, run.clone());
        if self.line_of != key {
            let texels = texel_row(self.texels, self.row.near);
            let columns = self.columns.get(run).unwrap_or_default();
            self.line.clear();
            self.line.extend(
                columns
                    .iter()
                    .map(|t| texels.get(t.near as usize).copied().unwrap_or_default()),
            );
            self.line_of = key;
        }
        if weight.edge.is_none() {
            over_row(out, &self.line, weight.opacity);
            return;
        }
        for (d, s) in out.iter_mut().zip(&self.line) {
            *d = over(*d, weight.apply(unit(*s)));
        }
    }

    #[allow(clippy::indexing_slicing)] // constant-length arrays, `k` below their length
    fn smooth(&self, out: &mut [Px], run: std::ops::Range<usize>, weight: Weight) {
        let [(_, top), (_, bottom)] = &self.rows;
        let columns = self.columns.get(run).unwrap_or_default();
        let (wy0, wy1) = (1.0 - self.row.share, self.row.share);
        let plain = weight.edge.is_none() && weight.opacity >= 1.0;
        for (d, t) in out.iter_mut().zip(columns) {
            let (i, j) = (
                (t.near - self.first) as usize,
                (t.far - self.first) as usize,
            );
            let (Some(a), Some(b), Some(c), Some(e)) =
                (top.get(i), top.get(j), bottom.get(i), bottom.get(j))
            else {
                continue;
            };
            let (wx0, wx1) = (1.0 - t.share, t.share);
            let w = [wx0 * wy0, wx1 * wy0, wx0 * wy1, wx1 * wy1];
            let mut s = [0.0_f32; 4];
            for (k, s) in s.iter_mut().enumerate() {
                *s = w[3] * e[k] + (w[2] * c[k] + (w[1] * b[k] + w[0] * a[k]));
            }
            *d = if plain {
                over(*d, s)
            } else {
                over(*d, weight.apply(s))
            };
        }
    }
}

/// Texel row `y` of `p`, empty outside it.
fn texel_row(p: &Pixmap, y: u32) -> &[Px] {
    let w = p.width() as usize;
    let start = y as usize * w;
    pixels(p).get(start..start + w).unwrap_or_default()
}

#[cfg(test)]
#[path = "image_over_tests.rs"]
mod image_over_tests;
