//! PIL's separable-convolution kernels and their per-axis weights.

/// Every convolution kernel the resamplers take: PIL's bicubic and
/// three-lobe Lanczos plus the area average PIL calls `BOX` (support one
/// half, weight 1), which shrinking widens into a mean over each output
/// pixel's footprint.
#[doc(hidden)] // workspace-internal: pdfcer-core
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kernel {
    /// PIL `BOX`.
    Average,
    /// PIL `BICUBIC`.
    Bicubic,
    /// PIL `LANCZOS`.
    Lanczos,
}

impl Kernel {
    const fn support(self) -> f64 {
        match self {
            Self::Average => 0.5,
            Self::Bicubic => 2.0,
            Self::Lanczos => 3.0,
        }
    }

    fn weight(self, x: f64) -> f64 {
        match self {
            Self::Average => {
                if x > -0.5 && x <= 0.5 {
                    1.0
                } else {
                    0.0
                }
            }
            Self::Bicubic => cubic(x),
            Self::Lanczos => lanczos3(x),
        }
    }
}

/// PIL's bicubic kernel (a = -0.5).
fn cubic(x: f64) -> f64 {
    let a = -0.5;
    let x = x.abs();
    if x < 1.0 {
        ((a + 2.0) * x - (a + 3.0)) * x * x + 1.0
    } else if x < 2.0 {
        (((x - 5.0) * x + 8.0) * x - 4.0) * a
    } else {
        0.0
    }
}

fn sinc(x: f64) -> f64 {
    if x == 0.0 {
        1.0
    } else {
        let px = x * std::f64::consts::PI;
        px.sin() / px
    }
}

/// PIL's Lanczos kernel, three lobes.
fn lanczos3(x: f64) -> f64 {
    if (-3.0..3.0).contains(&x) {
        sinc(x) * sinc(x / 3.0)
    } else {
        0.0
    }
}

/// Per output index: the first input index and the normalised weights, as
/// PIL's `precompute_coeffs` builds them (support widens when shrinking).
// Casts are safe: sizes are bounded by MAX_OUTPUT_PIXELS.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
#[doc(hidden)] // workspace-internal: pdfcer-core
pub fn coeffs(in_len: usize, out_len: usize, filter: Kernel) -> Vec<(usize, Vec<f64>)> {
    let scale = in_len as f64 / out_len as f64;
    let fscale = scale.max(1.0);
    let support = filter.support() * fscale;
    (0..out_len)
        .map(|i| {
            let center = (i as f64 + 0.5) * scale;
            let lo = (center - support + 0.5).floor().max(0.0) as usize;
            let hi = ((center + support + 0.5).floor() as usize).min(in_len);
            let mut w: Vec<f64> = (lo..hi)
                .map(|j| filter.weight((j as f64 - center + 0.5) / fscale))
                .collect();
            let sum: f64 = w.iter().sum();
            if sum != 0.0 {
                w.iter_mut().for_each(|v| *v /= sum);
            }
            (lo, w)
        })
        .collect()
}
