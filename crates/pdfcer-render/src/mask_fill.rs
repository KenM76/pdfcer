//! Alpha planes built from decoded mask samples.

use crate::image::read_sample;
use crate::mask::MaskRefusal;

/// A zeroed alpha plane, allocated fallibly.
fn zeroed_alpha(width: u32, height: u32) -> Result<Vec<u8>, MaskRefusal> {
    let len = (width as usize).saturating_mul(height as usize);
    let mut alpha = Vec::new();
    alpha
        .try_reserve_exact(len)
        .map_err(|_| MaskRefusal::AllocationFailed(len as u64))?;
    alpha.resize(len, 0);
    Ok(alpha)
}

/// A `width × height` alpha plane whose texel `(x, y)` is `alpha_of` the
/// `bits`-deep sample at that position of `samples` (rows `stride` bytes
/// apart), asking `cancelled` before each row. A sample the data does not
/// reach reads as 0.
pub(crate) fn fill_alpha(
    (width, height): (u32, u32),
    samples: &[u8],
    (stride, bits): (usize, u32),
    cancelled: &dyn Fn() -> bool,
    alpha_of: impl Fn(u32) -> u8,
) -> Result<Vec<u8>, MaskRefusal> {
    let mut alpha = zeroed_alpha(width, height)?;
    let width = width as usize;
    if width == 0 {
        return Ok(alpha);
    }
    let table = ByteTable::new(bits, &alpha_of);
    let row_bytes = width.saturating_mul(bits as usize).div_ceil(8);
    for (y, out) in alpha.chunks_exact_mut(width).enumerate() {
        if cancelled() {
            return Err(MaskRefusal::Cancelled);
        }
        let base = y.saturating_mul(stride);
        let row = base
            .checked_add(row_bytes)
            .and_then(|end| samples.get(base..end));
        match (row, &table) {
            (Some(row), Some(table)) => table.fill_row(out, row),
            _ => {
                let row_bit_base = base.saturating_mul(8);
                for (x, slot) in out.iter_mut().enumerate() {
                    *slot = alpha_of(read_sample(samples, row_bit_base + x * bits as usize, bits));
                }
            }
        }
    }
    Ok(alpha)
}

/// `alpha_of` every value a sample of at most 8 bits can take.
struct ByteTable {
    alpha: [u8; 256],
    bits: u32,
}

impl ByteTable {
    fn new(bits: u32, alpha_of: &impl Fn(u32) -> u8) -> Option<Self> {
        matches!(bits, 1 | 2 | 4 | 8).then(|| Self {
            alpha: std::array::from_fn(|raw| {
                if raw >> bits == 0 {
                    alpha_of(raw as u32)
                } else {
                    0
                }
            }),
            bits,
        })
    }

    fn of(&self, raw: u8) -> u8 {
        self.alpha.get(usize::from(raw)).copied().unwrap_or(0)
    }

    /// One row of alpha from the row's packed bytes, high-order sample first.
    fn fill_row(&self, out: &mut [u8], row: &[u8]) {
        if self.bits == 8 {
            for (slot, &raw) in out.iter_mut().zip(row) {
                *slot = self.of(raw);
            }
            return;
        }
        let per_byte = (8 / self.bits) as usize;
        let mask = (1u8 << self.bits) - 1;
        for (slots, &byte) in out.chunks_mut(per_byte).zip(row) {
            let mut shift = 8;
            for slot in slots {
                shift -= self.bits;
                *slot = self.of((byte >> shift) & mask);
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    /// The plane read one sample at a time.
    fn sample_by_sample(
        (width, height): (u32, u32),
        samples: &[u8],
        (stride, bits): (usize, u32),
        alpha_of: impl Fn(u32) -> u8,
    ) -> Vec<u8> {
        let mut alpha = Vec::new();
        for y in 0..height as usize {
            for x in 0..width as usize {
                let at = y * stride * 8 + x * bits as usize;
                alpha.push(alpha_of(read_sample(samples, at, bits)));
            }
        }
        alpha
    }

    fn noise(len: usize) -> Vec<u8> {
        let mut seed = 0x9E37_79B9u32;
        (0..len)
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                seed.to_le_bytes()[1]
            })
            .collect()
    }

    fn soft(max: f32) -> impl Fn(u32) -> u8 {
        move |raw| ((0.1 + raw as f32 * (0.8 / max)).clamp(0.0, 1.0) * 255.0).round() as u8
    }

    #[test]
    fn every_depth_matches_the_sample_by_sample_plane() {
        // Widths that end a row mid-byte, and strides wider than the row.
        for bits in [1u32, 2, 4, 8, 16] {
            for (width, height, pad) in [(1u32, 3u32, 0usize), (13, 5, 0), (16, 4, 2), (37, 3, 1)] {
                let stride = (width as usize * bits as usize).div_ceil(8) + pad;
                let samples = noise(stride * height as usize);
                let max = ((1u32 << bits) - 1) as f32;
                let shape = ((width, height), (stride, bits));
                assert_eq!(
                    fill_alpha(shape.0, &samples, shape.1, &|| false, soft(max)).unwrap(),
                    sample_by_sample(shape.0, &samples, shape.1, soft(max)),
                    "bits {bits} width {width} stride {stride}"
                );
                let stencil = |raw: u32| if raw != 0 { 0 } else { 255 };
                assert_eq!(
                    fill_alpha(shape.0, &samples, shape.1, &|| false, stencil).unwrap(),
                    sample_by_sample(shape.0, &samples, shape.1, stencil),
                );
            }
        }
    }

    #[test]
    fn samples_past_the_end_of_the_data_read_as_zero() {
        for bits in [1u32, 4, 8, 16] {
            let (width, height) = (11u32, 6u32);
            let stride = (width as usize * bits as usize).div_ceil(8);
            let full = noise(stride * height as usize);
            // Cut inside a row, at a row boundary, and to nothing.
            for keep in [stride * 3 + stride / 2, stride * 2, 0] {
                let samples = &full[..keep];
                assert_eq!(
                    fill_alpha(
                        (width, height),
                        samples,
                        (stride, bits),
                        &|| false,
                        soft(7.0)
                    )
                    .unwrap(),
                    sample_by_sample((width, height), samples, (stride, bits), soft(7.0)),
                    "bits {bits} keep {keep}"
                );
            }
        }
    }

    #[test]
    fn a_cancel_is_reported_before_any_row() {
        let got = fill_alpha((4, 4), &[0; 16], (4, 8), &|| true, |raw| raw as u8);
        assert!(matches!(got, Err(MaskRefusal::Cancelled)));
    }
}
