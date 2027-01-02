//! Source-over for images and group results, in the arithmetic of
//! tiny-skia's high-precision pipeline, without running the pipeline.
//!
//! A pattern shader always takes that pipeline: six to ten stages over
//! eight pixels at a time, whatever the pixels are. Most pixels of a group
//! result are transparent and most pixels of an image are opaque, and for
//! both the answer is known without arithmetic. The rest use the formulas of
//! `load`, `scale_1_float`, `source_over` and `store` in the same order, so
//! every result is the pipeline's, byte for byte; the tests compare the two.

use tiny_skia::{BlendMode, FilterQuality, IntRect, Mask, Pixmap, PixmapPaint, Transform};

/// One premultiplied RGBA pixel, as stored.
pub(crate) type Px = [u8; 4];

/// tiny-skia's byte to unit conversion.
pub(crate) const UNIT: f32 = 1.0 / 255.0;

/// How many pixels are classified together.
const BLOCK: usize = 8;

/// `v` stored as a byte: clamped, scaled and rounded half to even.
#[inline(always)]
fn store(v: f32) -> u8 {
    // Adding 1.5 * 2^23 leaves the integer, rounded half to even, in the
    // low mantissa bits; `round_ties_even` is a library call on baseline
    // x86-64.
    const SHIFT: f32 = 12_582_912.0;
    let v = if v > 0.0 { v } else { 0.0 };
    let v = if v < 1.0 { v } else { 1.0 };
    #[allow(clippy::cast_possible_truncation)] // the low byte is the value
    let byte = (v * 255.0 + SHIFT).to_bits() as u8;
    byte
}

/// `s` (unit-scaled, premultiplied) over the stored pixel `d`.
#[inline(always)]
pub(crate) fn over(d: Px, s: [f32; 4]) -> Px {
    let keep = 1.0 - s[3];
    [
        store(f32::from(d[0]) * UNIT * keep + s[0]),
        store(f32::from(d[1]) * UNIT * keep + s[1]),
        store(f32::from(d[2]) * UNIT * keep + s[2]),
        store(f32::from(d[3]) * UNIT * keep + s[3]),
    ]
}

/// The stored pixel `s` in unit scale.
#[inline(always)]
pub(crate) fn unit(s: Px) -> [f32; 4] {
    s.map(|v| f32::from(v) * UNIT)
}

/// `src` over `dst`, pixel by pixel, at a constant `opacity` in `0..=1`.
pub(crate) fn over_row(dst: &mut [Px], src: &[Px], opacity: f32) {
    let n = dst.len().min(src.len());
    let (Some(dst), Some(src)) = (dst.get_mut(..n), src.get(..n)) else {
        return;
    };
    for (d, s) in dst.chunks_mut(BLOCK).zip(src.chunks(BLOCK)) {
        let all = s
            .iter()
            .fold([0xff_u8, 0], |[and, or], p| [and & p[3], or | p[3]]);
        if all[1] == 0 {
            continue;
        }
        if all[0] == u8::MAX && opacity >= 1.0 {
            d.copy_from_slice(s);
            continue;
        }
        for (d, s) in d.iter_mut().zip(s) {
            *d = over(*d, unit(*s).map(|v| v * opacity));
        }
    }
}

/// `src`, masked by `mask`, source-over `dest` at the same coordinates
/// inside `rect` (everywhere when `None`), at a constant `opacity` in
/// `0..=1`.
///
/// Equal to [`crate::canvas::apply_mask`] on a copy of `src`, then
/// `dest.draw_pixmap(0, 0, copy, ..)` under `SourceOver`, restricted to
/// `rect`. All three must be one size.
pub(crate) fn composite(
    dest: &mut Pixmap,
    src: &Pixmap,
    mask: Option<&Mask>,
    rect: Option<IntRect>,
    opacity: f32,
) {
    let (w, h) = (
        dest.width().min(src.width()),
        dest.height().min(src.height()),
    );
    let side = |v: i32, max: u32| (v.max(0).unsigned_abs().min(max)) as usize;
    let (x0, y0, x1, y1) = rect.map_or((0, 0, w as usize, h as usize), |r| {
        (
            side(r.x(), w),
            side(r.y(), h),
            side(r.right(), w),
            side(r.bottom(), h),
        )
    });
    let (dest_w, src_w) = (dest.width() as usize, src.width() as usize);
    let rows = pixels_mut(dest)
        .chunks_exact_mut(dest_w)
        .zip(pixels(src).chunks_exact(src_w));
    let mut masked: Vec<Px> = Vec::new();
    for (y, (d, s)) in rows.enumerate().take(y1).skip(y0) {
        let (Some(d), Some(s)) = (d.get_mut(x0..x1), s.get(x0..x1)) else {
            continue;
        };
        let Some(mask) = mask else {
            over_row(d, s, opacity);
            continue;
        };
        let row = y * mask.width() as usize;
        let Some(m) = mask.data().get(row + x0..row + x1) else {
            continue;
        };
        masked.clear();
        masked.extend(s.iter().zip(m).map(|(s, m)| crate::canvas::mask_px(*s, *m)));
        over_row(d, &masked, opacity);
    }
}

/// A whole finished layer `src` onto `dest`, both one size, through `blend`.
pub(crate) fn layer(dest: &mut Pixmap, src: &Pixmap, blend: BlendMode, opacity: f32) {
    let opacity = opacity.clamp(0.0, 1.0);
    let one_size = (dest.width(), dest.height()) == (src.width(), src.height());
    if blend == BlendMode::SourceOver && one_size {
        composite(dest, src, None, None, opacity);
        return;
    }
    let paint = PixmapPaint {
        opacity,
        blend_mode: blend,
        quality: FilterQuality::Nearest,
    };
    dest.draw_pixmap(0, 0, src.as_ref(), &paint, Transform::identity(), None);
}

/// The stored pixels of `p`.
pub(crate) fn pixels(p: &Pixmap) -> &[Px] {
    p.data().as_chunks().0
}

/// The stored pixels of `p`, to write.
pub(crate) fn pixels_mut(p: &mut Pixmap) -> &mut [Px] {
    p.data_mut().as_chunks_mut().0
}

#[cfg(test)]
#[path = "exact_over_tests.rs"]
mod exact_over_tests;
