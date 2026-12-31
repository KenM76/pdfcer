//! Area-averaged image minification ([`MinifyFilter::AreaAverage`]).
//!
//! An image drawn at a k:1 reduction is box-filtered by `floor(k)` on each
//! axis, then sampled bilinearly: a one-level mipmap. Bilinear alone reads a
//! 2x2 neighbourhood at any scale, so at 4:1 it never reads 12 of every 16
//! source pixels and thin strokes break up. After the box step the source is
//! between 1x and 2x the device size, where bilinear's footprint covers it.
//!
//! The reduction is applied to the decoded image before any paint route
//! sees it, to the sRGB texels, the authored CMYK tints and every spot plane
//! alike, so all routes stay aligned. Image space is the unit square, so the
//! smaller pixmap needs no transform change; a partial last block stretches
//! the image by under one device pixel.
//!
//! [`MinifyFilter::AreaAverage`]: pdfcer_image_codec::sampling::MinifyFilter::AreaAverage

use tiny_skia::{Pixmap, Transform};

use crate::image::DecodedImage;

/// The box factors for a `w` x `h` image whose unit square `ctm` maps to
/// the device: `floor(texels / device pixels)` per axis, or 1 below 2:1.
pub(crate) fn factors(w: u32, h: u32, ctm: Transform) -> (u32, u32) {
    (axis(w, ctm.sx.hypot(ctm.ky)), axis(h, ctm.kx.hypot(ctm.sy)))
}

fn axis(texels: u32, device: f32) -> u32 {
    if !device.is_finite() || device <= 0.0 {
        return 1;
    }
    let k = (texels as f32 / device).floor();
    if k < 2.0 {
        1
    } else {
        // `k` is at most `texels`, a u32, and at least 2.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let k = k as u32;
        k.min(texels)
    }
}

/// `src` averaged over `fx` x `fy` blocks; the last row and column of
/// blocks average only the pixels that exist. Premultiplied channels are
/// averaged as stored, which is the correct average for alpha.
///
/// Separable: each band of `fy` rows is summed column-wise first (a flat,
/// vectorisable add), then across `fx` columns. Each block then divides by
/// a per-band constant through a reciprocal multiply instead of a hardware
/// divide, which was most of the cost.
///
/// `cancelled` is asked before each band; `None` once it answers `true`,
/// as for a failed allocation.
pub(crate) fn box_reduce(
    src: &Pixmap,
    fx: u32,
    fy: u32,
    cancelled: &dyn Fn() -> bool,
) -> Option<Pixmap> {
    let (w, h) = (src.width() as usize, src.height() as usize);
    let (fxu, fyu) = (fx as usize, fy as usize);
    let (rw, rh) = (w.div_ceil(fxu), h.div_ceil(fyu));
    let mut out = Pixmap::new(u32::try_from(rw).ok()?, u32::try_from(rh).ok()?)?;
    // A u16 column sum holds up to 257 rows of 255.
    let done = if fy <= 257 {
        reduce_bands::<u16>(src.data(), w, (fxu, fyu), out.data_mut(), cancelled)
    } else {
        reduce_bands::<u32>(src.data(), w, (fxu, fyu), out.data_mut(), cancelled)
    };
    done.then_some(out)
}

/// `false` when `cancelled` stopped it part-way.
fn reduce_bands<T>(
    src: &[u8],
    w: usize,
    (fx, fy): (usize, usize),
    out: &mut [u8],
    cancelled: &dyn Fn() -> bool,
) -> bool
where
    T: Copy + Default + core::ops::AddAssign + From<u8>,
    u64: From<T>,
{
    let stride = w * 4;
    let mut col = vec![T::default(); stride];
    let dst_stride = w.div_ceil(fx) * 4;
    for (band, dst_row) in src
        .chunks(stride * fy)
        .zip(out.chunks_exact_mut(dst_stride))
    {
        if cancelled() {
            return false;
        }
        col.fill(T::default());
        for row in band.chunks_exact(stride) {
            for (c, &v) in col.iter_mut().zip(row) {
                *c += T::from(v);
            }
        }
        let tall = (band.len() / stride) as u64;
        let full = Divisor::new(fx as u64 * tall);
        for (block, dst) in col.chunks(fx * 4).zip(dst_row.as_chunks_mut::<4>().0) {
            let mut sum = [0u64; 4];
            for px in block.as_chunks::<4>().0 {
                for (s, &v) in sum.iter_mut().zip(px) {
                    *s += u64::from(v);
                }
            }
            let n = (block.len() / 4) as u64 * tall;
            let div = if n == full.n { full } else { Divisor::new(n) };
            let [r, g, b, a] = sum.map(|s| u8::try_from(div.round(s)).unwrap_or(u8::MAX));
            // Rounding each channel separately keeps colour <= alpha: the
            // block sums already satisfy it and rounding is monotonic.
            dst.copy_from_slice(&[r.min(a), g.min(a), b.min(a), a]);
        }
    }
    true
}

/// Rounded division by a fixed `n`. For `n < 2^24` it multiplies by
/// `m = ceil(2^64 / n)`; with numerators below `256 n` the error term stays
/// under `1 / n`, so the quotient is exact (Granlund and Montgomery, 1994).
#[derive(Clone, Copy)]
struct Divisor {
    n: u64,
    m: Option<u128>,
}

impl Divisor {
    fn new(n: u64) -> Self {
        let n = n.max(1);
        let m = (n < 1 << 24).then(|| (1u128 << 64).div_ceil(u128::from(n)));
        Self { n, m }
    }

    /// `round(s / n)` with halves rounded up, for `s <= 255 n`.
    fn round(self, s: u64) -> u64 {
        let num = s + self.n / 2;
        match self.m {
            Some(m) => ((u128::from(num) * m) >> 64) as u64,
            None => num / self.n,
        }
    }
}

/// `decoded` with every pixmap box-reduced by `(fx, fy)`: all of them or,
/// if an allocation fails or `cancelled` answers `true` part-way, none, so
/// the routes never see mismatched grids.
pub(crate) fn reduce_decoded(
    mut decoded: DecodedImage,
    (fx, fy): (u32, u32),
    cancelled: &dyn Fn() -> bool,
) -> DecodedImage {
    if (fx, fy) == (1, 1) {
        return decoded;
    }
    let targets = planes(&mut decoded);
    let reduced: Option<Vec<Pixmap>> = targets
        .iter()
        .map(|p| box_reduce(p, fx, fy, cancelled))
        .collect();
    if let Some(reduced) = reduced {
        for (dst, px) in targets.into_iter().zip(reduced) {
            *dst = px;
        }
    }
    decoded
}

/// Every pixmap of `decoded`: the sRGB texels, the authored CMYK tints and
/// each spot plane, which every resampling step treats alike.
fn planes(decoded: &mut DecodedImage) -> Vec<&mut Pixmap> {
    let mut targets: Vec<&mut Pixmap> = vec![&mut decoded.pixmap];
    if let Some(ink) = decoded.ink.as_mut() {
        targets.extend([&mut ink.cmy, &mut ink.k]);
    }
    if let Some(op) = decoded.overprint.as_mut() {
        targets.extend([&mut op.tints.cmy, &mut op.tints.k]);
        targets.extend(op.spots.iter_mut().map(|s| &mut s.tint));
    }
    targets
}

/// The largest pixmap [`repeat_decoded`] builds; above it the image keeps
/// its grid and that axis is smoothed.
const MAX_REPEATED_PIXELS: u64 = 1 << 22;

/// Repeat counts for an image drawn smaller than its texels on one axis
/// and at least 2:1 larger on the other: `floor(device / texels)` on the
/// magnified axis, `1` on the other, `(1, 1)` otherwise.
///
/// The minified axis is sampled bilinearly, and the filter cannot differ
/// per axis. Repeating the magnified axis's texels first keeps that axis
/// point-sampled ([`MagnifyFilter::PointSample`]) but for a one-pixel
/// blend at each texel edge.
///
/// [`MagnifyFilter::PointSample`]: pdfcer_image_codec::sampling::MagnifyFilter::PointSample
pub(crate) fn repeats(w: u32, h: u32, ctm: Transform) -> (u32, u32) {
    let (dx, dy) = (ctm.sx.hypot(ctm.ky), ctm.kx.hypot(ctm.sy));
    let k = |texels: u32, device: f32| {
        let k = (device / texels as f32).floor();
        // `k` is checked to lie in 2..=2^22 before the cast.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let k = if k.is_finite() && (2.0..=4_194_304.0).contains(&k) {
            k as u32
        } else {
            1
        };
        k
    };
    let (rx, ry) = match (dx < w as f32, dy < h as f32) {
        (false, true) => (k(w, dx), 1),
        (true, false) => (1, k(h, dy)),
        _ => (1, 1),
    };
    let size = u64::from(w) * u64::from(rx) * u64::from(h) * u64::from(ry);
    if size > MAX_REPEATED_PIXELS {
        (1, 1)
    } else {
        (rx, ry)
    }
}

/// `decoded` with every pixmap's columns repeated `rx` times and rows `ry`
/// times; unchanged if an allocation fails, so the routes stay aligned.
pub(crate) fn repeat_decoded(mut decoded: DecodedImage, (rx, ry): (u32, u32)) -> DecodedImage {
    if (rx, ry) == (1, 1) {
        return decoded;
    }
    let targets = planes(&mut decoded);
    let grown: Option<Vec<Pixmap>> = targets.iter().map(|p| repeat(p, rx, ry)).collect();
    if let Some(grown) = grown {
        for (dst, px) in targets.into_iter().zip(grown) {
            *dst = px;
        }
    }
    decoded
}

fn repeat(src: &Pixmap, rx: u32, ry: u32) -> Option<Pixmap> {
    let mut out = Pixmap::new(src.width().checked_mul(rx)?, src.height().checked_mul(ry)?)?;
    let stride = out.width() as usize * 4;
    let rows = src.data().chunks_exact(src.width() as usize * 4);
    for (row, band) in rows.zip(out.data_mut().chunks_exact_mut(stride * ry as usize)) {
        let (first, rest) = band.split_at_mut(stride);
        for (px, dst) in row
            .as_chunks::<4>()
            .0
            .iter()
            .zip(first.chunks_exact_mut(4 * rx as usize))
        {
            for d in dst.as_chunks_mut::<4>().0 {
                d.copy_from_slice(px);
            }
        }
        for d in rest.chunks_exact_mut(stride) {
            d.copy_from_slice(first);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use tiny_skia::PremultipliedColorU8;

    fn pixmap(w: u32, h: u32, f: impl Fn(u32, u32) -> u8) -> Pixmap {
        let mut p = Pixmap::new(w, h).unwrap();
        for (i, px) in p.pixels_mut().iter_mut().enumerate() {
            let (x, y) = (i as u32 % w, i as u32 / w);
            let v = f(x, y);
            *px = PremultipliedColorU8::from_rgba(v, v, v, 255).unwrap();
        }
        p
    }

    /// The straightforward per-block average the fast path must reproduce.
    fn box_reduce_reference(src: &Pixmap, fx: u32, fy: u32) -> Option<Pixmap> {
        let (w, h) = (src.width() as usize, src.height() as usize);
        let (fx, fy) = (fx as usize, fy as usize);
        let (rw, rh) = (w.div_ceil(fx), h.div_ceil(fy));
        let mut out = Pixmap::new(u32::try_from(rw).ok()?, u32::try_from(rh).ok()?)?;
        let mut sums = vec![[0u64; 4]; rw];
        let rows = src.pixels().chunks_exact(w).collect::<Vec<_>>();
        for (band, dst_row) in rows.chunks(fy).zip(out.pixels_mut().chunks_exact_mut(rw)) {
            sums.fill([0; 4]);
            for row in band {
                for (block, sum) in row.chunks(fx).zip(sums.iter_mut()) {
                    for p in block {
                        sum[0] += u64::from(p.red());
                        sum[1] += u64::from(p.green());
                        sum[2] += u64::from(p.blue());
                        sum[3] += u64::from(p.alpha());
                    }
                }
            }
            let tall = band.len() as u64;
            for (x, (sum, dst)) in sums.iter().zip(dst_row.iter_mut()).enumerate() {
                let wide = (w - x * fx).min(fx) as u64;
                let n = wide * tall;
                let avg = |s: u64| u8::try_from((s + n / 2) / n).unwrap_or(u8::MAX);
                *dst = PremultipliedColorU8::from_rgba(
                    avg(sum[0]),
                    avg(sum[1]),
                    avg(sum[2]),
                    avg(sum[3]),
                )
                .unwrap_or(PremultipliedColorU8::TRANSPARENT);
            }
        }
        Some(out)
    }

    #[test]
    fn the_fast_reduction_matches_the_plain_average_exactly() {
        // Premultiplied texels with varied alpha, odd sizes and partial
        // last blocks on both axes, including a factor past the u16 limit.
        let (w, h) = (37, 301);
        let mut src = Pixmap::new(w, h).unwrap();
        for (i, px) in src.pixels_mut().iter_mut().enumerate() {
            let a = ((i * 97) % 256) as u8;
            let c = |k: usize| ((i * k) % 256) as u8 % a.saturating_add(1);
            *px = PremultipliedColorU8::from_rgba(c(31), c(57), c(13), a).unwrap();
        }
        for (fx, fy) in [(2, 2), (3, 3), (5, 7), (7, 1), (1, 9), (36, 300), (4, 260)] {
            let fast = box_reduce(&src, fx, fy, &|| false).unwrap();
            let plain = box_reduce_reference(&src, fx, fy).unwrap();
            assert_eq!(fast.data(), plain.data(), "{fx} x {fy}");
        }
    }

    #[test]
    fn a_reduction_stops_at_the_band_the_poll_fires_on() {
        let src = pixmap(64, 400, |x, y| ((x + y) % 256) as u8);
        let calls = std::cell::Cell::new(0u32);
        let poll = || {
            calls.set(calls.get() + 1);
            calls.get() >= 10
        };
        assert!(box_reduce(&src, 4, 4, &poll).is_none());
        assert_eq!(calls.get(), 10, "asked once per band, and not after");
    }

    #[test]
    fn the_reciprocal_divide_is_exact() {
        for n in [1u64, 2, 3, 7, 9, 255, 1000, 65_535, (1 << 24) - 1, 1 << 24] {
            let d = Divisor::new(n);
            for s in [0, 1, n / 2, n, 128 * n + n / 2, 255 * n] {
                assert_eq!(d.round(s), (s + n / 2) / n, "{s} / {n}");
            }
        }
    }

    #[test]
    fn every_source_pixel_counts_toward_its_block() {
        // One-pixel vertical hairline every 4 columns: bilinear at 4:1 can
        // miss it entirely; the box keeps a quarter of it in every block.
        let src = pixmap(16, 8, |x, _| if x % 4 == 1 { 0 } else { 255 });
        let out = box_reduce(&src, 4, 4, &|| false).unwrap();
        assert_eq!((out.width(), out.height()), (4, 2));
        for p in out.pixels() {
            assert_eq!(p.red(), 191);
        }
    }

    #[test]
    fn a_partial_last_block_averages_only_what_exists() {
        let src = pixmap(5, 1, |x, _| if x == 4 { 100 } else { 0 });
        let out = box_reduce(&src, 2, 1, &|| false).unwrap();
        assert_eq!(out.width(), 3);
        let reds: Vec<u8> = out.pixels().iter().map(|p| p.red()).collect();
        assert_eq!(reds, [0, 0, 100]);
    }

    #[test]
    fn only_the_magnified_axis_of_a_mixed_image_is_repeated() {
        // 1000 x 4 texels into 100 x 100: shrunk across, 25:1 tall.
        assert_eq!(
            repeats(1000, 4, Transform::from_scale(100.0, 100.0)),
            (1, 25)
        );
        assert_eq!(
            repeats(4, 1000, Transform::from_scale(100.0, 100.0)),
            (25, 1)
        );
        // Magnified or shrunk on both axes: nothing to repeat.
        assert_eq!(repeats(4, 4, Transform::from_scale(100.0, 100.0)), (1, 1));
        assert_eq!(
            repeats(1000, 1000, Transform::from_scale(100.0, 100.0)),
            (1, 1)
        );
        // Under 2:1 tall, and past the pixel ceiling.
        assert_eq!(
            repeats(1000, 60, Transform::from_scale(100.0, 100.0)),
            (1, 1)
        );
        assert_eq!(repeats(1000, 1, Transform::from_scale(100.0, 1e7)), (1, 1));
    }

    #[test]
    fn repeat_copies_each_texel_into_a_block() {
        let src = pixmap(2, 2, |x, y| if (x + y) % 2 == 0 { 0 } else { 255 });
        let out = repeat(&src, 2, 3).unwrap();
        assert_eq!((out.width(), out.height()), (4, 6));
        let reds: Vec<u8> = out.pixels().iter().map(|p| p.red()).collect();
        let rows: Vec<&[u8]> = reds.chunks(4).collect();
        let (even, odd): (&[u8], &[u8]) = (&[0, 0, 255, 255], &[255, 255, 0, 0]);
        assert_eq!(rows, [even, even, even, odd, odd, odd]);
    }

    #[test]
    fn factors_follow_the_device_extent_on_each_axis() {
        // 1000 x 400 texels into 100 x 100 device pixels: 10:1 and 4:1.
        assert_eq!(
            factors(1000, 400, Transform::from_scale(100.0, 100.0)),
            (10, 4)
        );
        // Rotated 90 degrees: the extents swap with the axes, not vanish.
        let rot = Transform::from_row(0.0, 100.0, -50.0, 0.0, 0.0, 0.0);
        assert_eq!(factors(1000, 400, rot), (10, 8));
        // Below 2:1 nothing is reduced.
        assert_eq!(
            factors(150, 150, Transform::from_scale(100.0, 100.0)),
            (1, 1)
        );
    }
}
