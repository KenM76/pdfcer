//! A solid fill under a clip covering a small part of the target is
//! rasterised into that part alone, byte for byte as the whole target would.
//!
//! tiny-skia samples the clip mask over every pixel a path covers, so a
//! page-sized fill through a two-pixel clip pays for the page; thousands of
//! such stamps made a 730 KB file take minutes. Where the mask is zero the
//! paint changes nothing, so drawing into a smaller raster over the clip
//! changes no byte provided tiny-skia sees the same edges there:
//!
//! * rows: the band starts and ends on `device_clip::ROW_LATTICE` rows or
//!   the target's edge, the display list's banding (decision 223);
//! * columns: a strip is used only when no slanted edge crosses its sides,
//!   since tiny-skia would chop it there and re-derive its slope. An edge
//!   wholly beside the strip becomes a vertical edge at the side with the
//!   same rows, which leaves every winding number inside unchanged;
//! * a target under 8192 px a side, so tiny-skia anti-aliases both ways,
//!   and a path `device_clip::fit` keeps whole, so both see one geometry.

use tiny_skia::{FillRule, IntSize, Mask, Paint, Path, PathSegment, Pixmap, Shader, Transform};

use crate::device_clip::{Fit, FitPaint, ROW_LATTICE, fit, fits_whole, lattice_offset, row_origin};

/// A raster smaller than this share of the target is worth the copies.
const MAX_SHARE: u32 = 4;
/// tiny-skia's supersampling limit (`32767 >> SHIFT`).
const MAX_EDGE: u32 = 8191;

#[cfg(test)]
thread_local! {
    /// Lets a test render the same page with and without the restriction.
    pub(crate) static DISABLED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Lets a test copy the whole band instead of the part a path reaches.
    static UNTRIMMED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// A clip mask and the device bounds of its non-zero region.
pub(crate) type Clip<'a> = (Option<&'a Mask>, Option<(f32, f32, f32, f32)>);

/// Fill `path` as [`FitPaint::fill_path_fit`] does, rasterising only the
/// rows and columns `bbox` (`GraphicsState::clip_bbox`, the device bounds
/// of `mask`'s non-zero region) allows.
pub(crate) fn fill(
    px: &mut Pixmap,
    path: &Path,
    paint: &Paint,
    rule: FillRule,
    ts: Transform,
    clip: Clip<'_>,
) {
    if crate::cover_fill::fill(px, path, paint, ts, clip) {
        return;
    }
    let (w, h) = (px.width(), px.height());
    let area = match clip {
        (Some(m), Some(b)) if eligible(m, paint, w, h) && fits_whole(path, ts) => {
            window(b, w, h).map(|r| (m, r))
        }
        _ => None,
    };
    let Some((mask, (x0, y0, x1, y1))) = area else {
        px.fill_path_fit(path, paint, rule, ts, clip.0);
        return;
    };
    let Fit::Device(dev) = crate::device_clip::with_row_origin(y0, || fit(path, ts, w, y1 - y0))
    else {
        return;
    };
    // `fit` already placed `dev` in band space (rows `y0..`).
    let (x0, x1) = if straddles(&dev, x0, x1) {
        (0, w)
    } else {
        (x0, x1)
    };
    // The band is copied out and back, so only as much of it as the path
    // reaches: a glyph under a tall clip would otherwise pay for the clip.
    let b = dev.bounds();
    let (Some((x0, x1)), Some((top, bottom))) = (
        reached((x0, x1), b.left(), b.right()),
        reached((0, y1 - y0), b.top(), b.bottom()),
    ) else {
        return;
    };
    #[allow(clippy::cast_precision_loss)] // below `MAX_EDGE`
    let shift = Transform::from_translate(-(x0 as f32), -(top as f32));
    let moved = if (x0, top) == (0, 0) {
        Some(dev)
    } else {
        dev.transform(shift)
    };
    let Some(dev) = moved else { return };
    let rect = (x0, y0 + top, x1 - x0, bottom - top);
    let (Some(mut sub), Some(sub_mask)) = (copy_pixels(px, rect), copy_mask(mask, rect)) else {
        px.fill_path_fit(path, paint, rule, ts, clip.0);
        return;
    };
    sub.fill_path(&dev, paint, rule, Transform::identity(), Some(&sub_mask));
    put_pixels(px, &sub, rect);
}

/// Whether a test turned the clip-restricted routes off on this thread.
pub(crate) fn disabled() -> bool {
    #[cfg(test)]
    if DISABLED.with(std::cell::Cell::get) {
        return true;
    }
    false
}

fn eligible(mask: &Mask, paint: &Paint, w: u32, h: u32) -> bool {
    if disabled() {
        return false;
    }
    matches!(paint.shader, Shader::SolidColor(_))
        && mask.width() == w
        && mask.height() == h
        && w <= MAX_EDGE
        && h <= MAX_EDGE
        && row_origin() == 0
}

/// `(x0, y0, x1, y1)` holding every non-zero pixel of a clip with device
/// bounds `bbox`, rows on the lattice, or `None` when it would not help.
fn window(bbox: (f32, f32, f32, f32), w: u32, h: u32) -> Option<(u32, u32, u32, u32)> {
    let (l, t, r, b) = bbox;
    if !(l < r && t < b) || ![l, t, r, b].iter().all(|v| v.is_finite()) {
        return None;
    }
    let lat = f64::from(ROW_LATTICE);
    let shift = lattice_offset().1;
    // Spare pixels each side: anti-aliasing tints the boundary pixel.
    let y0 = (((f64::from(t) - 1.0 + shift) / lat).floor() * lat - shift).max(0.0);
    let y1 = (((f64::from(b) + 1.0 + shift) / lat).ceil() * lat - shift).min(f64::from(h));
    let x0 = (f64::from(l) - 2.0).floor().max(0.0);
    let x1 = (f64::from(r) + 2.0).ceil().min(f64::from(w));
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped to the target
    let (x0, y0, x1, y1) = (x0 as u32, y0 as u32, x1 as u32, y1 as u32);
    let small = (y1 - y0.min(y1)) * MAX_SHARE <= h;
    (x0 < x1 && y0 < y1 && small).then_some((x0, y0, x1, y1))
}

/// The part of `span` that `lo..hi` reaches, with two spare pixels each
/// side, or `None` when it reaches none of it.
///
/// Cutting a raster here moves no edge: what is left out holds no point of
/// the path, and a whole-pixel shift towards zero is exact in `f32`.
fn reached(span: (u32, u32), lo: f32, hi: f32) -> Option<(u32, u32)> {
    #[cfg(test)]
    if UNTRIMMED.with(std::cell::Cell::get) {
        return Some(span);
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // saturating, clamped
    let (from, to) = ((lo.floor() - 2.0) as u32, (hi.ceil() + 2.0) as u32);
    let (from, to) = (span.0.max(from), span.1.min(to));
    (from < to).then_some((from, to))
}

/// Whether a slanted edge of `dev`, closing edges included, crosses
/// column `x0` or `x1`; a curve counts as crossing.
fn straddles(dev: &Path, x0: u32, x1: u32) -> bool {
    #[allow(clippy::cast_precision_loss)] // below `MAX_EDGE`
    let sides = [x0 as f32, x1 as f32];
    let cuts = |a: (f32, f32), b: (f32, f32)| {
        a.1 != b.1 && sides.iter().any(|&s| a.0.min(b.0) < s && s < a.0.max(b.0))
    };
    let (mut start, mut pen) = ((0.0, 0.0), (0.0, 0.0));
    for seg in dev.segments() {
        match seg {
            PathSegment::MoveTo(p) => {
                if cuts(pen, start) {
                    return true;
                }
                (start, pen) = ((p.x, p.y), (p.x, p.y));
            }
            PathSegment::LineTo(p) => {
                if cuts(pen, (p.x, p.y)) {
                    return true;
                }
                pen = (p.x, p.y);
            }
            PathSegment::Close => {
                if cuts(pen, start) {
                    return true;
                }
                pen = start;
            }
            PathSegment::QuadTo(..) | PathSegment::CubicTo(..) => return true,
        }
    }
    cuts(pen, start)
}

type Rect = (u32, u32, u32, u32);

/// `rect`'s rows of a `width`-wide raster of `bpp`-byte pixels.
fn rows(data: &[u8], width: u32, bpp: usize, (x, y, w, h): Rect) -> impl Iterator<Item = &[u8]> {
    let span = x as usize * bpp..(x + w) as usize * bpp;
    let all = data.chunks_exact(width as usize * bpp);
    all.skip(y as usize)
        .take(h as usize)
        .filter_map(move |r| r.get(span.clone()))
}

fn copy_pixels(px: &Pixmap, rect: Rect) -> Option<Pixmap> {
    let mut out = Pixmap::new(rect.2, rect.3)?;
    let dst = out.data_mut().chunks_exact_mut(rect.2 as usize * 4);
    for (d, s) in dst.zip(rows(px.data(), px.width(), 4, rect)) {
        d.copy_from_slice(s);
    }
    Some(out)
}

fn put_pixels(px: &mut Pixmap, sub: &Pixmap, (x, y, w, h): Rect) {
    let span = x as usize * 4..(x + w) as usize * 4;
    let width = px.width() as usize * 4;
    let dst = px
        .data_mut()
        .chunks_exact_mut(width)
        .skip(y as usize)
        .take(h as usize);
    for (d, s) in dst.zip(sub.data().chunks_exact(w as usize * 4)) {
        if let Some(d) = d.get_mut(span.clone()) {
            d.copy_from_slice(s);
        }
    }
}

fn copy_mask(mask: &Mask, rect: Rect) -> Option<Mask> {
    let mut data = Vec::with_capacity(rect.2 as usize * rect.3 as usize);
    for row in rows(mask.data(), mask.width(), 1, rect) {
        data.extend_from_slice(row);
    }
    Mask::from_vec(data, IntSize::from_wh(rect.2, rect.3)?)
}

/// [`fill`] for a stroke: its outline, filled.
pub(crate) fn stroke(
    px: &mut Pixmap,
    path: &Path,
    paint: &Paint,
    stroke: &tiny_skia::Stroke,
    ts: Transform,
    clip: Clip<'_>,
) {
    if let Some(outline) = crate::device_clip::stroke_outline(path, stroke, ts) {
        fill(px, &outline, paint, FillRule::Winding, ts, clip);
    }
}

#[cfg(test)]
#[path = "clip_band_tests.rs"]
mod clip_band_tests;
