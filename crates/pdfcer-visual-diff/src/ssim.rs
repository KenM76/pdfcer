//! Structural similarity (SSIM) of two 8-bit images.
//!
//! SSIM is Wang, Bovik, Sheikh and Simoncelli, "Image Quality Assessment:
//! From Error Visibility to Structural Similarity", IEEE TIP 13(4), 2004:
//! an 11 x 11 Gaussian window (sigma 1.5), K1 0.01, K2 0.03, L 255, the
//! mean over every window wholly inside the image. A side shorter than 11
//! uses one window over the whole image with equal weights.
//!
//! What is measured: one component directly; three as BT.601 luma; any
//! other count as the lowest per-component score, so a CMYK image passes
//! only if every ink does.
//!
//! `pdfcer-optimize` and `pdfcer-core` re-export [`structural_similarity`].

#![deny(clippy::arithmetic_side_effects)]

/// SSIM of `b` against the reference `a` (module docs: the window and
/// constants): 8-bit interleaved samples, `width` x `height` x
/// `components`. One component is scored directly, three as BT.601 luma,
/// any other count as the lowest per-component score. `None` when either
/// length disagrees with the shape or the shape is empty.
///
/// ```
/// use pdfcer_visual_diff::ssim::structural_similarity;
///
/// let grey = vec![128_u8; 16 * 16];
/// assert_eq!(structural_similarity(&grey, &grey, 16, 16, 1), Some(1.0));
/// assert_eq!(structural_similarity(&grey, &grey, 16, 15, 1), None);
/// ```
#[must_use]
pub fn structural_similarity(
    a: &[u8],
    b: &[u8],
    width: u32,
    height: u32,
    components: u32,
) -> Option<f64> {
    let (w, h, n) = (width as usize, height as usize, components as usize);
    let len = w.checked_mul(h)?.checked_mul(n)?;
    if a.len() != len || b.len() != len || len == 0 {
        return None;
    }
    if n == 3 {
        return Some(plane_ssim(&luma(a), &luma(b), w, h));
    }
    (0..n)
        .map(|c| {
            let pick = |s: &[u8]| s.iter().skip(c).step_by(n).copied().collect::<Vec<_>>();
            plane_ssim(&pick(a), &pick(b), w, h)
        })
        .reduce(f64::min)
}

/// BT.601 luma of interleaved RGB.
fn luma(rgb: &[u8]) -> Vec<u8> {
    rgb.as_chunks::<3>()
        .0
        .iter()
        .map(|p| {
            let [r, g, b] = [0, 1, 2].map(|i| p.get(i).copied().map_or(0.0, f64::from));
            let y = 0.299 * r + 0.587 * g + 0.114 * b;
            // 0 to 255 by construction.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let y = y.round() as u8;
            y
        })
        .collect()
}

const WINDOW: usize = 11;
const C1: f64 = (0.01 * 255.0) * (0.01 * 255.0);
const C2: f64 = (0.03 * 255.0) * (0.03 * 255.0);

/// The normalised 11-tap Gaussian, sigma 1.5.
fn kernel() -> [f64; WINDOW] {
    let mut k = [0.0; WINDOW];
    let mut sum = 0.0;
    for (i, v) in k.iter_mut().enumerate() {
        #[allow(clippy::cast_precision_loss)] // i < 11
        let d = i as f64 - 5.0;
        *v = (-(d * d) / (2.0 * 1.5 * 1.5)).exp();
        sum += *v;
    }
    k.iter_mut().for_each(|v| *v /= sum);
    k
}

/// The five windowed moments: x, y, x^2, y^2, xy.
type Moments = [f64; 5];

fn index_of(m: Moments) -> f64 {
    let (mx, my) = (m[0], m[1]);
    let vx = m[2] - mx * mx;
    let vy = m[3] - my * my;
    let cxy = m[4] - mx * my;
    ((2.0 * mx * my + C1) * (2.0 * cxy + C2)) / ((mx * mx + my * my + C1) * (vx + vy + C2))
}

/// SSIM of one plane: separable Gaussian, valid windows only, streaming
/// one row of horizontal moments at a time so memory is 11 rows.
fn plane_ssim(a: &[u8], b: &[u8], w: usize, h: usize) -> f64 {
    if w < WINDOW || h < WINDOW {
        return global_ssim(a, b);
    }
    let k = kernel();
    // w, h >= WINDOW (checked above); a window count fits a usize.
    let ow = w.saturating_sub(WINDOW).saturating_add(1);
    let horizontal = |(ra, rb): (&[u8], &[u8])| -> Vec<Moments> {
        ra.windows(WINDOW)
            .zip(rb.windows(WINDOW))
            .map(|(wa, wb)| {
                let mut m = [0.0; 5];
                for ((kt, p), q) in k.iter().zip(wa).zip(wb) {
                    let (p, q) = (f64::from(*p), f64::from(*q));
                    m[0] += kt * p;
                    m[1] += kt * q;
                    m[2] += kt * p * p;
                    m[3] += kt * q * q;
                    m[4] += kt * p * q;
                }
                m
            })
            .collect()
    };
    let mut lines = a.chunks_exact(w).zip(b.chunks_exact(w)).take(h);
    let mut rows: std::collections::VecDeque<Vec<Moments>> =
        lines.by_ref().take(WINDOW).map(horizontal).collect();
    let mut total = 0.0;
    loop {
        let mut acc = vec![[0.0; 5]; ow];
        for (row, kt) in rows.iter().zip(k.iter()) {
            for (sum, m) in acc.iter_mut().zip(row) {
                for (s, v) in sum.iter_mut().zip(m) {
                    *s += kt * v;
                }
            }
        }
        total += acc.into_iter().map(index_of).sum::<f64>();
        let Some(next) = lines.next() else { break };
        rows.pop_front();
        rows.push_back(horizontal(next));
    }
    #[allow(clippy::cast_precision_loss)] // window counts fit an f64 exactly
    let count = ow.saturating_mul(h.saturating_sub(WINDOW).saturating_add(1)) as f64;
    total / count
}

/// One equal-weight window over the whole plane.
fn global_ssim(a: &[u8], b: &[u8]) -> f64 {
    let mut m = [0.0; 5];
    for (&p, &q) in a.iter().zip(b) {
        let (p, q) = (f64::from(p), f64::from(q));
        m[0] += p;
        m[1] += q;
        m[2] += p * p;
        m[3] += q * q;
        m[4] += p * q;
    }
    #[allow(clippy::cast_precision_loss)] // sample counts fit an f64 exactly
    let n = a.len() as f64;
    m.iter_mut().for_each(|v| *v /= n);
    index_of(m)
}

#[cfg(test)]
// Test code: fixed small shapes, and a panic is a failing test.
#[allow(clippy::arithmetic_side_effects, clippy::unwrap_used)]
mod tests {
    use super::*;

    fn gradient(w: u32, h: u32, n: u32) -> Vec<u8> {
        (0..w * h * n)
            .map(|i| u8::try_from((i * 7 + (i / n / w) * 13) % 256).unwrap_or(0))
            .collect()
    }

    #[test]
    fn identical_images_score_one() {
        for (w, h, n) in [(32, 24, 1), (32, 24, 3), (16, 16, 4), (5, 7, 3)] {
            let a = gradient(w, h, n);
            let s = structural_similarity(&a, &a, w, h, n).unwrap_or(0.0);
            assert!((s - 1.0).abs() < 1e-12, "{w}x{h}x{n}: {s}");
        }
    }

    #[test]
    fn noise_lowers_the_score_and_more_noise_lowers_it_more() {
        let a = gradient(40, 30, 1);
        let noisy = |amp: u8| -> Vec<u8> {
            a.iter()
                .enumerate()
                .map(|(i, &v)| {
                    if i % 2 == 0 {
                        v.saturating_add(amp)
                    } else {
                        v.saturating_sub(amp)
                    }
                })
                .collect()
        };
        let s4 = structural_similarity(&a, &noisy(4), 40, 30, 1).unwrap_or(1.0);
        let s40 = structural_similarity(&a, &noisy(40), 40, 30, 1).unwrap_or(1.0);
        assert!(s4 < 1.0 && s40 < s4, "{s4} {s40}");
    }

    #[test]
    fn a_damaged_ink_fails_a_cmyk_image() {
        let a = gradient(20, 20, 4);
        let mut b = a.clone();
        b.iter_mut().skip(3).step_by(4).for_each(|v| *v = 255 - *v);
        let s = structural_similarity(&a, &b, 20, 20, 4).unwrap_or(1.0);
        assert!(s < 0.5, "{s}");
    }

    #[test]
    fn a_shape_mismatch_has_no_score() {
        assert_eq!(structural_similarity(&[1, 2, 3], &[1, 2], 3, 1, 1), None);
        assert_eq!(structural_similarity(&[], &[], 0, 0, 1), None);
    }
}
