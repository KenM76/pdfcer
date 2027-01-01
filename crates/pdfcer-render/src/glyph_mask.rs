//! [`GlyphRaster::Fast`](crate::GlyphRaster::Fast) and
//! [`GlyphRaster::Area`](crate::GlyphRaster::Area): each glyph is rasterised
//! once into a coverage mask and composited from it for every repeat.
//!
//! A mask is a pure function of its key (face, glyph, the device matrix's
//! linear part as `f32`, the translation's quarter-pixel phase, the
//! rasteriser), never of the
//! instance that first asked for it, so a raster does not depend on what was
//! drawn before it or on how long the cache has lived.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

use pdfcer_coverage::Accumulator;
use tiny_skia::{BlendMode, ColorU8, FillRule, Mask, Pixmap, Transform};

use crate::canvas::{Brush, BrushSpec, Canvas, ClipRef};
use crate::font::FontData;
use crate::font::GlyphRaster;
use crate::font::program::FontProgram;
use crate::gstate::{GraphicsState, Mat64};
use crate::interpret::Diagnostics;

/// Sub-pixel positions per device pixel along each axis.
pub(crate) const PHASES: f64 = 4.0;
/// Bytes of mask data a thread keeps; the oldest masks are evicted past it.
const BUDGET: usize = 16 << 20;
/// Per-mask bookkeeping charged against [`BUDGET`] on top of its pixels.
const OVERHEAD: usize = 96;
/// Masks wider or taller than this are not cached: the glyph is filled.
pub(crate) const MAX_SIDE: i64 = 256;
/// Device translations beyond this magnitude are filled, not masked.
const MAX_OFFSET: f64 = 1.0e7;

/// One glyph to draw: its face, parsed program, outline id and the text
/// matrix it is shown at.
pub(crate) struct Glyph<'a>(
    pub &'a FontData,
    pub &'a FontProgram<'a>,
    pub u32,
    pub Mat64,
);

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    face: usize,
    gid: u32,
    linear: [u32; 4],
    phase: (u8, u8),
    anti_alias: bool,
    /// Rasterised by `pdfcer-coverage` rather than `tiny-skia`.
    area: bool,
}

struct GlyphMask {
    /// Offset of the mask's top-left from the glyph's whole-pixel origin.
    origin: (i64, i64),
    width: usize,
    data: Box<[u8]>,
    /// Keeps the face's cache allocation, and so [`Key::face`], unique
    /// while this entry exists.
    _face: std::sync::Weak<crate::font::program::OutlineCache>,
}

#[derive(Default)]
struct Cache {
    masks: HashMap<Key, Rc<GlyphMask>>,
    order: VecDeque<(Key, usize)>,
    bytes: usize,
}

thread_local! {
    static CACHE: RefCell<Cache> = RefCell::new(Cache::default());
}

/// A glyph a cache recording drew under [`GlyphRaster::Fast`]: replay
/// stamps it from the same mask cache a direct render uses
/// (`Op::Fill::glyph`).
///
/// Holds the face, so the cache identity its masks are keyed on stays
/// unique for as long as the recording lives.
#[doc(hidden)]
#[derive(Clone)]
pub struct GlyphStamp {
    face: FontData,
    gid: u32,
    /// Glyph space to page-device space at the recording's scale.
    device: Mat64,
    /// Recorded under [`GlyphRaster::Area`].
    area: bool,
}

impl std::fmt::Debug for GlyphStamp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GlyphStamp")
            .field("face", &self.face.cache_identity())
            .field("gid", &self.gid)
            .field("device", &self.device)
            .field("area", &self.area)
            .finish()
    }
}

impl GlyphStamp {
    /// Composites the glyph into `px`, whose top-left is page-device
    /// `origin`, at the same pixels a direct Fast render of that region
    /// gives it. `false` when a direct render would fill the outline; the
    /// caller then fills the recorded path.
    pub(crate) fn replay(
        &self,
        brush: &BrushSpec,
        px: &mut Pixmap,
        clip: Option<&Mask>,
        origin: (f32, f32),
    ) -> bool {
        let mut device = self.device;
        device.tx -= f64::from(origin.0);
        device.ty -= f64::from(origin.1);
        let row0 = i64::from(crate::device_clip::row_origin());
        let outline = || {
            let program = self.face.program().ok()?;
            self.face
                .outline(&program, self.gid, &mut Diagnostics::default())
        };
        stamp(
            px,
            (&self.face, self.gid, device),
            self.area,
            brush,
            clip,
            row0,
            outline,
        )
    }
}

impl Glyph<'_> {
    /// The stamp a cache recording keeps for this glyph, when `canvas`
    /// records them and `mode` would stamp it in a direct render.
    pub(crate) fn stamp(
        &self,
        canvas: &Canvas<'_>,
        gs: &GraphicsState,
        mode: GlyphRaster,
    ) -> Option<std::sync::Arc<GlyphStamp>> {
        if !canvas.caching() || !stamps(gs, mode) {
            return None;
        }
        Some(std::sync::Arc::new(GlyphStamp {
            face: self.0.clone(),
            gid: self.2,
            device: self.device(gs),
            area: mode == GlyphRaster::Area,
        }))
    }

    fn device(&self, gs: &GraphicsState) -> Mat64 {
        gs.text
            .glyph_to_user(self.3, self.1.upem())
            .post_concat(gs.ctm64)
    }

    /// Composites the glyph, filled with `brush` under `clip`, from its
    /// cached mask when `mode` is [`GlyphRaster::Fast`] or
    /// [`GlyphRaster::Area`]. `false` when the
    /// paint is not one a mask reproduces (not a plain solid source-over
    /// antialiased paint into a whole pixmap, a render mode other than
    /// plain fill, a soft mask in force, an oversized glyph); the caller
    /// then fills the outline exactly.
    pub(crate) fn paint(
        &self,
        brush: &BrushSpec,
        clip: ClipRef<'_>,
        canvas: &mut Canvas<'_>,
        gs: &GraphicsState,
        mode: GlyphRaster,
        diag: &mut Diagnostics,
    ) -> bool {
        if !stamps(gs, mode) {
            return false;
        }
        let Canvas::Paint(px) = canvas else {
            return false;
        };
        if crate::device_clip::row_origin() != 0 {
            return false;
        }
        // Already drawn once and counted by the caller.
        let outline = || self.0.outline(self.1, self.2, &mut Diagnostics::default());
        let glyph = (self.0, self.2, self.device(gs));
        let area = mode == GlyphRaster::Area;
        let stamped = stamp(px, glyph, area, brush, clip.coverage(), 0, outline);
        diag.glyphs_from_mask_cache += usize::from(stamped);
        stamped
    }
}

/// Whether `mode` stamps a glyph shown under `gs`: plain fill, no soft mask.
pub(crate) fn stamps(gs: &GraphicsState, mode: GlyphRaster) -> bool {
    matches!(mode, GlyphRaster::Fast | GlyphRaster::Area)
        && !gs.text.strokes()
        && !gs.text.clips()
        && gs.soft_mask.is_none()
}

/// Composites glyph `(face, gid, device)` from its cached mask into `px`,
/// whose row 0 is device row `row0`. `outline` is the glyph-space outline,
/// asked for only on a cache miss; `area` picks the rasteriser.
fn stamp(
    px: &mut Pixmap,
    (face, gid, device): (&FontData, u32, Mat64),
    area: bool,
    brush: &BrushSpec,
    clip: Option<&Mask>,
    row0: i64,
    outline: impl FnOnce() -> Option<tiny_skia::Path>,
) -> bool {
    let Brush::Solid { rgba } = brush.brush else {
        return false;
    };
    if brush.blend != BlendMode::SourceOver
        || clip.is_some_and(|m| m.width() != px.width() || m.height() != px.height())
    {
        return false;
    }
    let Some((mut key, base)) = key_of(face, gid, device, brush.anti_alias) else {
        return false;
    };
    // A hard-edged mask is the same from either rasteriser: one entry.
    key.area = area && brush.anti_alias;
    let Some(mask) = lookup(key, face, outline) else {
        return false;
    };
    let at = (base.0 + mask.origin.0, base.1 + mask.origin.1 - row0);
    composite(px, &mask, at, rgba, clip);
    true
}

/// The cache key and the whole-pixel device origin the mask is placed at.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // bounded above
fn key_of(face: &FontData, gid: u32, d: Mat64, anti_alias: bool) -> Option<(Key, (i64, i64))> {
    let all = [d.sx, d.ky, d.kx, d.sy, d.tx, d.ty];
    if !all.iter().all(|v| v.is_finite()) || d.tx.abs() > MAX_OFFSET || d.ty.abs() > MAX_OFFSET {
        return None;
    }
    let split = |t: f64| {
        let q = (t * PHASES).round();
        let whole = (q / PHASES).floor();
        (whole as i64, (q - whole * PHASES) as u8)
    };
    let ((bx, px), (by, py)) = (split(d.tx), split(d.ty));
    let linear = [d.sx, d.ky, d.kx, d.sy].map(|v| (v as f32).to_bits());
    let key = Key {
        face: face.cache_identity(),
        gid,
        linear,
        phase: (px, py),
        anti_alias,
        area: false,
    };
    Some((key, (bx, by)))
}

fn lookup(
    key: Key,
    face: &FontData,
    outline: impl FnOnce() -> Option<tiny_skia::Path>,
) -> Option<Rc<GlyphMask>> {
    if let Some(hit) = CACHE.with_borrow(|c| c.masks.get(&key).cloned()) {
        return Some(hit);
    }
    let mask = Rc::new(rasterise(key, &outline()?, face)?);
    let cost = mask.data.len() + OVERHEAD;
    CACHE.with_borrow_mut(|c| {
        while c.bytes + cost > BUDGET {
            let Some((old, size)) = c.order.pop_front() else {
                break;
            };
            c.masks.remove(&old);
            c.bytes -= size;
        }
        c.masks.insert(key, Rc::clone(&mask));
        c.order.push_back((key, cost));
        c.bytes += cost;
    });
    Some(mask)
}

/// The glyph's coverage at the key's linear part and phase.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // bounded by MAX_SIDE
fn rasterise(key: Key, outline: &tiny_skia::Path, face: &FontData) -> Option<GlyphMask> {
    let [sx, ky, kx, sy] = key.linear.map(f32::from_bits);
    let quarter = |p: u8| f32::from(p) / PHASES as f32;
    let ts = Transform::from_row(sx, ky, kx, sy, quarter(key.phase.0), quarter(key.phase.1));
    let b = outline.bounds();
    let corners = [
        (b.left(), b.top()),
        (b.right(), b.top()),
        (b.left(), b.bottom()),
        (b.right(), b.bottom()),
    ];
    let (mut lo, mut hi) = (
        (f32::INFINITY, f32::INFINITY),
        (f32::NEG_INFINITY, f32::NEG_INFINITY),
    );
    for (x, y) in corners {
        let (dx, dy) = (sx * x + kx * y + ts.tx, ky * x + sy * y + ts.ty);
        lo = (lo.0.min(dx), lo.1.min(dy));
        hi = (hi.0.max(dx), hi.1.max(dy));
    }
    if !(lo.0.is_finite() && lo.1.is_finite() && hi.0.is_finite() && hi.1.is_finite()) {
        return None;
    }
    let origin = (lo.0.floor() as i64 - 1, lo.1.floor() as i64 - 1);
    let (w, h) = (
        hi.0.ceil() as i64 + 1 - origin.0,
        hi.1.ceil() as i64 + 1 - origin.1,
    );
    if !(1..=MAX_SIDE).contains(&w) || !(1..=MAX_SIDE).contains(&h) {
        return None;
    }
    let ts = ts.post_translate(-(origin.0 as f32), -(origin.1 as f32));
    let data = if key.area {
        area_mask(outline, ts, (w as usize, h as usize))?
    } else {
        let mut mask = Mask::new(w as u32, h as u32)?;
        mask.fill_path(outline, FillRule::Winding, key.anti_alias, ts);
        mask.data().into()
    };
    Some(GlyphMask {
        origin,
        width: w as usize,
        data,
        _face: face.cache_guard(),
    })
}

/// `outline` under `ts` as exact-area coverage, nonzero winding. `None`
/// when the rasteriser refuses the outline; the glyph is then filled.
fn area_mask(
    outline: &tiny_skia::Path,
    ts: Transform,
    (w, h): (usize, usize),
) -> Option<Box<[u8]>> {
    use tiny_skia::PathSegment as S;
    thread_local! {
        static ACC: RefCell<Accumulator> = RefCell::new(Accumulator::new());
    }
    let at = |p: tiny_skia::Point| {
        (
            ts.sx * p.x + ts.kx * p.y + ts.tx,
            ts.ky * p.x + ts.sy * p.y + ts.ty,
        )
    };
    ACC.with_borrow_mut(|acc| {
        acc.begin(w, h, pdfcer_coverage::DEFAULT_TOLERANCE).ok()?;
        for segment in outline.segments() {
            match segment {
                S::MoveTo(p) => {
                    let p = at(p);
                    acc.move_to(p.0, p.1);
                }
                S::LineTo(p) => {
                    let p = at(p);
                    acc.line_to(p.0, p.1);
                }
                S::QuadTo(c, p) => {
                    let (c, p) = (at(c), at(p));
                    acc.quad_to(c.0, c.1, p.0, p.1);
                }
                S::CubicTo(c1, c2, p) => {
                    let (c1, c2, p) = (at(c1), at(c2), at(p));
                    acc.cubic_to(c1.0, c1.1, c2.0, c2.1, p.0, p.1);
                }
                S::Close => acc.close(),
            }
        }
        let mut data = vec![0u8; w.checked_mul(h)?].into_boxed_slice();
        acc.finish(&mut data).ok()?;
        Some(data)
    })
}

/// `a·b / 255` in tiny-skia's low-precision rounding.
fn mul255(a: u32, b: u32) -> u32 {
    (a * b + 255) >> 8
}

/// Source-over of `rgba` through `mask` (and `clip`) with the mask's
/// top-left at device pixel `at`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped to the pixmap
fn composite(
    px: &mut Pixmap,
    mask: &GlyphMask,
    at: (i64, i64),
    rgba: [u8; 4],
    clip: Option<&Mask>,
) {
    let src = ColorU8::from_rgba(rgba[0], rgba[1], rgba[2], rgba[3]).premultiply();
    let src = [src.red(), src.green(), src.blue(), src.alpha()].map(u32::from);
    let (pw, ph) = (i64::from(px.width()), i64::from(px.height()));
    let mw = mask.width as i64;
    let (i0, i1) = ((-at.0).max(0), mw.min(pw - at.0));
    let (j0, j1) = ((-at.1).max(0), mh(mask).min(ph - at.1));
    if i0 >= i1 || j0 >= j1 {
        return;
    }
    let (x0, n) = ((at.0 + i0) as usize, (i1 - i0) as usize);
    let width = pw as usize;
    let data = px.data_mut();
    for j in j0..j1 {
        let y = (at.1 + j) as usize;
        let m0 = j as usize * mask.width + i0 as usize;
        let (Some(cov), Some(dst)) = (
            mask.data.get(m0..m0 + n),
            data.get_mut((y * width + x0) * 4..(y * width + x0 + n) * 4),
        ) else {
            continue;
        };
        let clip_row = clip.and_then(|m| m.data().get(y * width + x0..y * width + x0 + n));
        for (k, (&c, dst)) in cov.iter().zip(dst.as_chunks_mut::<4>().0).enumerate() {
            let mut c = u32::from(c);
            if let Some(&m) = clip_row.and_then(|r| r.get(k)) {
                c = mul255(c, u32::from(m));
            }
            if c == 0 {
                continue;
            }
            let s = src.map(|v| mul255(v, c));
            let inv = 255 - s[3];
            for (d, s) in dst.iter_mut().zip(s) {
                *d = (s + mul255(u32::from(*d), inv)).min(255) as u8;
            }
        }
    }
}

/// Rows in `mask`.
#[allow(clippy::cast_possible_wrap)] // at most MAX_SIDE
fn mh(mask: &GlyphMask) -> i64 {
    (mask.data.len() / mask.width.max(1)) as i64
}
