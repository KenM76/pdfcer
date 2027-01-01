//! Placing content exactly when the CTM's translation is too large for
//! `f32` ([`Mat64::needs_precise_paths`]).
//!
//! A deep-zoom region's CTM carries a translation of billions of device
//! pixels, and `f32` holds that only to the nearest few hundred. Geometry
//! that crosses into `tiny_skia` must therefore be expressed relative to an
//! origin near the raster. The origin used throughout is the user-space
//! preimage of device pixel `(0, 0)` ([`pixmap_origin`]): every visible
//! point then has an offset no larger than the raster itself, the remaining
//! device translation is zero to `f64` precision, and the narrowing error of
//! a visible point is at most `2^-24` of the raster's extent. The linear
//! part of the CTM is never altered, so strokes, dashes and pattern space
//! keep their user-space meaning (§8.4.3.2 line width, §8.4.3.6 dash).

use crate::gstate::{GraphicsState, Mat64};
use std::borrow::Cow;
use tiny_skia::{FilterQuality, Path, PathBuilder, Pixmap, Rect, Transform};

impl Mat64 {
    /// The inverse transform, or `None` when `self` is singular or not
    /// finite.
    ///
    /// Computed in `f64` from the closed form for a 2×3 affine (§8.3.4):
    /// with a CTM that maps page points to region pixels, the inverse maps
    /// a region pixel back to its page point without the `f32` narrowing
    /// that would put it hundreds of pixels off at deep zoom.
    ///
    /// ```
    /// use pdfcer_render::gstate::Mat64;
    /// let m = Mat64::from_row(2.0, 0.0, 0.0, -2.0, -4.4e9, 10.0);
    /// let (x, y) = m.invert().unwrap().map(12.5, 3.0);
    /// assert_eq!(m.map(x, y), (12.5, 3.0));
    /// assert!(Mat64::from_row(1.0, 2.0, 2.0, 4.0, 0.0, 0.0).invert().is_none());
    /// ```
    #[must_use]
    pub fn invert(self) -> Option<Self> {
        let det = self.sx * self.sy - self.ky * self.kx;
        if !det.is_finite() || det == 0.0 {
            return None;
        }
        let (sx, ky, kx, sy) = (self.sy / det, -self.ky / det, -self.kx / det, self.sx / det);
        let tx = -(self.tx * sx + self.ty * kx);
        let ty = -(self.tx * ky + self.ty * sy);
        (tx.is_finite() && ty.is_finite()).then(|| Self::from_row(sx, ky, kx, sy, tx, ty))
    }
}

/// The user-space point `ctm` maps to device pixel `(0, 0)`, or `None`
/// when `ctm` is singular.
pub(crate) fn pixmap_origin(ctm: Mat64) -> Option<(f64, f64)> {
    ctm.invert().map(|inv| inv.map(0.0, 0.0))
}

/// `ctm` applied to coordinates stored relative to `origin`: the linear
/// part unchanged, the translation where `origin` lands (near zero for
/// [`pixmap_origin`]), narrowed only after the cancellation.
#[allow(clippy::cast_possible_truncation)] // the narrowing this module bounds
pub(crate) fn rebased(ctm: Mat64, (ox, oy): (f64, f64)) -> Transform {
    let (dx, dy) = ctm.map(ox, oy);
    Transform::from_row(
        ctm.sx as f32,
        ctm.ky as f32,
        ctm.kx as f32,
        ctm.sy as f32,
        dx as f32,
        dy as f32,
    )
}

/// The origin a deep-zoom path is stored relative to, and the matching
/// path → device transform; `(0, 0)` and `ctm` narrowed at ordinary zoom.
pub(crate) fn origin_or_zero(ctm: Mat64) -> ((f64, f64), Transform) {
    match ctm
        .needs_precise_paths()
        .then(|| pixmap_origin(ctm))
        .flatten()
    {
        Some(o) => (o, rebased(ctm, o)),
        None => ((0.0, 0.0), ctm.to_f32()),
    }
}

/// `rect` as a path, and its path → device map: unchanged under `ctm` at
/// ordinary zoom, relative to the pixmap origin at deep zoom.
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn rect_path(rect: Rect, ctm64: Mat64, ctm: Transform) -> Option<(Path, Transform)> {
    if !ctm64.needs_precise_paths() {
        return Some((PathBuilder::from_rect(rect), ctm));
    }
    let ((ox, oy), ctm) = origin_or_zero(ctm64);
    let shift = |v: f32, o: f64| (f64::from(v) - o) as f32;
    let r = Rect::from_ltrb(
        shift(rect.left(), ox),
        shift(rect.top(), oy),
        shift(rect.right(), ox),
        shift(rect.bottom(), oy),
    )?;
    Some((PathBuilder::from_rect(r), ctm))
}

/// A glyph outline in path space, and the path space → device transform.
///
/// Ordinary zoom transforms `outline` by `glyph_to_user` narrowed and
/// returns `ctm` untouched, the route every byte of an ordinary render was
/// produced by. Under [`Mat64::needs_precise_paths`] each outline point is
/// mapped in `f64` to a position relative to [`pixmap_origin`] and only the
/// result narrowed: a narrowed matrix would round the glyph's own offset
/// from its origin, which at deep zoom is billions of pixels.
pub(crate) fn glyph_placement(
    outline: Path,
    glyph_to_user: Mat64,
    gs: &GraphicsState,
) -> Option<(Path, Transform)> {
    let (ctm64, ctm) = (gs.ctm64, gs.ctm);
    match ctm64
        .needs_precise_paths()
        .then(|| pixmap_origin(ctm64))
        .flatten()
    {
        Some(o) => {
            let shift = Mat64::from_row(1.0, 0.0, 0.0, 1.0, -o.0, -o.1);
            Some((
                map_path(&outline, glyph_to_user.post_concat(shift))?,
                rebased(ctm64, o),
            ))
        }
        None => Some((outline.transform(glyph_to_user.to_f32())?, ctm)),
    }
}

/// `path` with every point mapped through `m` in `f64`.
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn map_path(path: &Path, m: Mat64) -> Option<Path> {
    use tiny_skia::PathSegment as S;
    let p = |pt: tiny_skia::Point| {
        let (x, y) = m.map(f64::from(pt.x), f64::from(pt.y));
        (x as f32, y as f32)
    };
    let mut b = PathBuilder::with_capacity(path.verbs().len(), path.points().len());
    for seg in path.segments() {
        match seg {
            S::MoveTo(a) => b.move_to(p(a).0, p(a).1),
            S::LineTo(a) => b.line_to(p(a).0, p(a).1),
            S::QuadTo(c, a) => b.quad_to(p(c).0, p(c).1, p(a).0, p(a).1),
            S::CubicTo(c, d, a) => b.cubic_to(p(c).0, p(c).1, p(d).0, p(d).1, p(a).0, p(a).1),
            S::Close => b.close(),
        }
    }
    b.finish()
}

/// How an image's texels reach `tiny_skia`'s pattern shader (§8.9.4).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ImageMap {
    /// Texel space → path space, as the shader takes it.
    pub(crate) to_path: Transform,
    /// Texel space → device in `f64`, set only for a point-sampled image at
    /// deep zoom. The shader finds a texel from `f32` texel coordinates, so a
    /// texel boundary at index `k` lands up to `ulp(k)` of a texel off, and a
    /// deep-zoom texel is billions of pixels wide.
    pub(crate) exact: Option<Mat64>,
}

impl ImageMap {
    /// The ordinary mapping: the shader's own sampling.
    pub(crate) const fn plain(to_path: Transform) -> Self {
        Self {
            to_path,
            exact: None,
        }
    }
}

/// §8.9.4's unit square, its texel mapping and the transform that paints
/// the square: ordinary zoom gets exactly the shapes an ordinary render
/// always had; deep zoom gets them relative to [`pixmap_origin`], plus the
/// exact texel mapping for a point-sampled image ([`ImageMap::exact`]).
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
pub(crate) fn image_placement(
    (w, h): (u32, u32),
    quality: FilterQuality,
    ctm64: Mat64,
    ctm: Transform,
) -> Option<(Path, ImageMap, Transform)> {
    let deep = ctm64
        .needs_precise_paths()
        .then(|| pixmap_origin(ctm64))
        .flatten();
    let Some((ox, oy)) = deep else {
        let to_path = Transform::from_row(1.0 / w as f32, 0.0, 0.0, -1.0 / h as f32, 0.0, 1.0);
        let path = PathBuilder::from_rect(Rect::from_ltrb(0.0, 0.0, 1.0, 1.0)?);
        return Some((path, ImageMap::plain(to_path), ctm));
    };
    let texel_to_unit =
        Mat64::from_row(1.0 / f64::from(w), 0.0, 0.0, -1.0 / f64::from(h), 0.0, 1.0);
    let shift = Mat64::from_row(1.0, 0.0, 0.0, 1.0, -ox, -oy);
    let rect = Rect::from_ltrb(-ox as f32, -oy as f32, (1.0 - ox) as f32, (1.0 - oy) as f32)?;
    let map = ImageMap {
        to_path: texel_to_unit.post_concat(shift).to_f32(),
        exact: matches!(quality, FilterQuality::Nearest).then(|| texel_to_unit.post_concat(ctm64)),
    };
    Some((PathBuilder::from_rect(rect), map, rebased(ctm64, (ox, oy))))
}

/// `rect`'s device bounds under `m`, for a cull test. At deep zoom the
/// corners are mapped in `f64` and only the result narrowed: an `f32`
/// matrix there carries a translation error of thousands of pixels, which
/// would cull content that reaches the view.
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn device_bounds(rect: Rect, m: Mat64) -> Option<Rect> {
    if !m.needs_precise_paths() {
        return rect.transform(m.to_f32());
    }
    let (l, t) = (f64::from(rect.left()), f64::from(rect.top()));
    let (r, b) = (f64::from(rect.right()), f64::from(rect.bottom()));
    let pts = [m.map(l, t), m.map(r, t), m.map(l, b), m.map(r, b)];
    let lim = |v: f64| v.clamp(-1e30, 1e30) as f32;
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for (x, y) in pts {
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
    }
    Rect::from_ltrb(lim(x0), lim(y0), lim(x1), lim(y1))
}

/// The texels and shader transform that paint `path` under `ctm` into a
/// `width × height` raster.
///
/// Without [`ImageMap::exact`] these are `texels` and `map.to_path`
/// unchanged. With it, the part of the raster `path` covers is resampled
/// in `f64` (nearest texel to each device pixel centre, clamped at the
/// edges as `SpreadMode::Pad` clamps) and handed back to be painted 1:1,
/// so every texel boundary is placed to the exactness of `f64`. Inside a
/// banded replay, or when the resample cannot be allocated, the ordinary
/// pair is returned.
pub(crate) fn sampled<'a>(
    texels: &'a Pixmap,
    map: ImageMap,
    path: &Path,
    ctm: Transform,
    (width, height): (u32, u32),
) -> (Cow<'a, Pixmap>, Transform) {
    let exact = map
        .exact
        .filter(|_| crate::device_clip::row_origin() == 0)
        .and_then(|exact| resample(texels, exact, path, ctm, (width, height)));
    match exact {
        Some((px, to_path)) => (Cow::Owned(px), to_path),
        None => (Cow::Borrowed(texels), map.to_path),
    }
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)] // clamped to the raster before every cast
fn resample(
    texels: &Pixmap,
    exact: Mat64,
    path: &Path,
    ctm: Transform,
    (width, height): (u32, u32),
) -> Option<(Pixmap, Transform)> {
    let b = path.clone().transform(ctm)?.bounds();
    let clamp = |v: f32, hi: u32| v.max(0.0).min(hi as f32) as u32;
    let (x0, y0) = (
        clamp(b.left().floor(), width),
        clamp(b.top().floor(), height),
    );
    let (x1, y1) = (
        clamp(b.right().ceil(), width),
        clamp(b.bottom().ceil(), height),
    );
    let mut out = Pixmap::new(x1.checked_sub(x0)?, y1.checked_sub(y0)?)?;
    let inv = exact.invert()?;
    let to_path = Mat64::from_row(1.0, 0.0, 0.0, 1.0, f64::from(x0), f64::from(y0))
        .post_concat(Mat64::from_f32(ctm).invert()?)
        .to_f32();
    let (tw, th) = (texels.width(), texels.height());
    let index = |u: f64, n: u32| {
        if u.is_nan() {
            0
        } else {
            u.floor().clamp(0.0, f64::from(n - 1)) as u32
        }
    };
    let src = texels.pixels();
    let ow = out.width();
    for (k, px) in out.pixels_mut().iter_mut().enumerate() {
        let (col, row) = (k as u32 % ow, k as u32 / ow);
        let (u, v) = inv.map(f64::from(x0 + col) + 0.5, f64::from(y0 + row) + 0.5);
        if let Some(&texel) = src.get((index(v, th) * tw + index(u, tw)) as usize) {
            *px = texel;
        }
    }
    Some((out, to_path))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)] // test assertions
mod tests {
    use super::*;

    #[test]
    fn a_transform_composed_with_its_inverse_is_the_identity() {
        let m = Mat64::from_row(0.4, 0.3, -0.3, 0.4, 120.0, -7.5);
        let i = m.invert().map(|inv| m.post_concat(inv));
        let near = |a: f64, b: f64| (a - b).abs() < 1e-12;
        assert!(i.is_some_and(|i| near(i.sx, 1.0)
            && near(i.sy, 1.0)
            && near(i.kx, 0.0)
            && near(i.ky, 0.0)
            && near(i.tx, 0.0)
            && near(i.ty, 0.0)));
        assert!(
            Mat64::from_row(1.0, 2.0, 2.0, 4.0, 0.0, 0.0)
                .invert()
                .is_none()
        );
    }

    #[test]
    fn the_pixmap_origin_lands_on_device_zero_at_deep_zoom() {
        let ctm = Mat64::from_row(1e7, 0.0, 0.0, -1e7, -2.301_37e10, 1.600_123e10);
        let o = pixmap_origin(ctm).unwrap();
        let t = rebased(ctm, o);
        assert!(t.tx.abs() < 1e-3 && t.ty.abs() < 1e-3, "{t:?}");
    }

    #[test]
    fn ordinary_zoom_glyph_placement_is_the_narrowed_pair() {
        let outline = PathBuilder::from_rect(Rect::from_ltrb(10.0, 0.0, 90.0, 700.0).unwrap());
        let g = Mat64::from_row(0.012, 0.0, 0.0, 0.012, 300.0, 400.0);
        let ctm = Transform::from_row(2.0, 0.0, 0.0, -2.0, 0.0, 1584.0);
        let (a, b) =
            glyph_placement(outline.clone(), g, &GraphicsState::default_with_ctm(ctm)).unwrap();
        assert_eq!((a, b), (outline.transform(g.to_f32()).unwrap(), ctm));
    }

    #[test]
    fn a_deep_zoom_glyph_corner_is_placed_in_f64() {
        let outline = PathBuilder::from_rect(Rect::from_ltrb(10.0, 0.0, 90.0, 700.0).unwrap());
        let g = Mat64::from_row(0.5, 0.0, 0.0, 0.5, 2301.37 - 5.0, 1600.123 - 350.0);
        let ctm64 = Mat64::from_row(
            1e7,
            0.0,
            0.0,
            -1e7,
            -2.301_37e10 + 100.0,
            1.600_123e10 + 100.0,
        );
        let (path, t) =
            glyph_placement(outline, g, &GraphicsState::default_with_ctm64(ctm64)).unwrap();
        let mut corner = tiny_skia::Point::from_xy(path.bounds().left(), path.bounds().bottom());
        t.map_point(&mut corner);
        let (ex, ey) = ctm64.map(2301.37, 1600.123);
        assert!(
            (f64::from(corner.x) - ex).abs() < 0.01,
            "{corner:?} vs {ex}"
        );
        assert!(
            (f64::from(corner.y) - ey).abs() < 0.01,
            "{corner:?} vs {ey}"
        );
    }
}
