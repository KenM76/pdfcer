//! [`GlyphRaster::Fast`](crate::GlyphRaster::Fast): each glyph is rasterised
//! once into a coverage mask and composited from it for every repeat.
//!
//! A mask is a pure function of its key (face, glyph, the device matrix's
//! linear part as `f32`, the translation's quarter-pixel phase), never of the
//! instance that first asked for it, so a raster does not depend on what was
//! drawn before it or on how long the cache has lived.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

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

impl Glyph<'_> {
    /// Composites the glyph, filled with `brush` under `clip`, from its
    /// cached mask when `mode` is [`GlyphRaster::Fast`]. `false` when the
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
        let plain_fill = !gs.text.strokes() && !gs.text.clips();
        if mode != GlyphRaster::Fast || !plain_fill || gs.soft_mask.is_some() {
            return false;
        }
        let device = gs
            .text
            .glyph_to_user(self.3, self.1.upem())
            .post_concat(gs.ctm64);
        paint(self, device, brush, clip, canvas, diag)
    }
}

fn paint(
    glyph: &Glyph<'_>,
    device: Mat64,
    brush: &BrushSpec,
    clip: ClipRef<'_>,
    canvas: &mut Canvas<'_>,
    diag: &mut Diagnostics,
) -> bool {
    let Canvas::Paint(px) = canvas else {
        return false;
    };
    let Brush::Solid { rgba } = brush.brush else {
        return false;
    };
    let clip = clip.coverage();
    if brush.blend != BlendMode::SourceOver
        || crate::device_clip::row_origin() != 0
        || clip.is_some_and(|m| m.width() != px.width() || m.height() != px.height())
    {
        return false;
    }
    let Some((key, base)) = key_of(glyph, device, brush.anti_alias) else {
        return false;
    };
    let Some(mask) = lookup(key, glyph) else {
        return false;
    };
    let at = (base.0 + mask.origin.0, base.1 + mask.origin.1);
    composite(px, &mask, at, rgba, clip);
    diag.glyphs_from_mask_cache += 1;
    true
}

/// The cache key and the whole-pixel device origin the mask is placed at.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // bounded above
fn key_of(glyph: &Glyph<'_>, d: Mat64, anti_alias: bool) -> Option<(Key, (i64, i64))> {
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
        face: glyph.0.cache_identity(),
        gid: glyph.2,
        linear,
        phase: (px, py),
        anti_alias,
    };
    Some((key, (bx, by)))
}

fn lookup(key: Key, glyph: &Glyph<'_>) -> Option<Rc<GlyphMask>> {
    if let Some(hit) = CACHE.with_borrow(|c| c.masks.get(&key).cloned()) {
        return Some(hit);
    }
    let mask = Rc::new(rasterise(key, glyph)?);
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
fn rasterise(key: Key, glyph: &Glyph<'_>) -> Option<GlyphMask> {
    // The caller already drew this outline and counted its diagnostics.
    let mut counted = Diagnostics::default();
    let outline = glyph.0.outline(glyph.1, glyph.2, &mut counted)?;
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
    let mut mask = Mask::new(w as u32, h as u32)?;
    let ts = ts.post_translate(-(origin.0 as f32), -(origin.1 as f32));
    mask.fill_path(&outline, FillRule::Winding, key.anti_alias, ts);
    Some(GlyphMask {
        origin,
        width: w as usize,
        data: mask.data().into(),
        _face: glyph.0.cache_guard(),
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
