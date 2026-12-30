//! Stencil-mask texels from packed sample rows.

use tiny_skia::PremultipliedColorU8;

use super::super::{ImageError, check_cancel, read_sample};
use crate::cancel::RenderCancel;

/// Fill `texels`, rows of `width`, from `bits`-deep samples in rows `stride`
/// bytes apart: `paint[0]` where the sample is zero, `paint[1]` where it is
/// not. A sample the data does not reach reads as zero; `cancel` is asked
/// before each row.
pub(in crate::image) fn stencil_rows(
    texels: &mut [PremultipliedColorU8],
    width: usize,
    data: &[u8],
    (stride, bits): (usize, u32),
    [zero, one]: [PremultipliedColorU8; 2],
    cancel: Option<&RenderCancel>,
) -> Result<(), ImageError> {
    let row_bytes = width.saturating_mul(bits as usize).div_ceil(8);
    for (y, row) in texels.chunks_mut(width.max(1)).enumerate() {
        check_cancel(cancel)?;
        let base = y.saturating_mul(stride);
        let src = base
            .checked_add(row_bytes)
            .and_then(|end| data.get(base..end));
        match (src, bits) {
            (Some(src), 1) => {
                for (pixels, &byte) in row.chunks_mut(8).zip(src) {
                    let mut bit = 0x80u8;
                    for px in pixels {
                        *px = if byte & bit != 0 { one } else { zero };
                        bit >>= 1;
                    }
                }
            }
            (Some(src), 8) => {
                for (px, &byte) in row.iter_mut().zip(src) {
                    *px = if byte != 0 { one } else { zero };
                }
            }
            _ => {
                let row_bit_base = base.saturating_mul(8);
                for (x, px) in row.iter_mut().enumerate() {
                    let raw = read_sample(data, row_bit_base + x * bits as usize, bits);
                    *px = if raw != 0 { one } else { zero };
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    fn colour(v: u8) -> PremultipliedColorU8 {
        PremultipliedColorU8::from_rgba(v, v, v, 255).unwrap()
    }

    /// The fill read one sample at a time.
    fn sample_by_sample(
        (width, height): (usize, usize),
        data: &[u8],
        (stride, bits): (usize, u32),
        [zero, one]: [PremultipliedColorU8; 2],
    ) -> Vec<PremultipliedColorU8> {
        let mut out = Vec::new();
        for y in 0..height {
            for x in 0..width {
                let raw = read_sample(data, y * stride * 8 + x * bits as usize, bits);
                out.push(if raw != 0 { one } else { zero });
            }
        }
        out
    }

    fn noise(len: usize) -> Vec<u8> {
        let mut seed = 0x9E37_79B9u32;
        (0..len)
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                // Zero bytes often enough for the 8-bit case to see both paints.
                let byte = seed.to_le_bytes()[1];
                if byte & 3 == 0 { 0 } else { byte }
            })
            .collect()
    }

    #[test]
    fn every_depth_matches_sample_by_sample_whole_and_truncated() {
        let paint = [colour(10), colour(200)];
        for bits in [1u32, 2, 4, 8, 16] {
            for (width, height, pad) in
                [(1usize, 3usize, 0usize), (13, 5, 0), (16, 4, 2), (37, 6, 1)]
            {
                let stride = (width * bits as usize).div_ceil(8) + pad;
                let full = noise(stride * height);
                for keep in [full.len(), stride * 2 + stride / 2, stride, 0] {
                    let data = &full[..keep.min(full.len())];
                    let mut texels = vec![colour(99); width * height];
                    stencil_rows(&mut texels, width, data, (stride, bits), paint, None).unwrap();
                    assert!(
                        texels == sample_by_sample((width, height), data, (stride, bits), paint),
                        "bits {bits} width {width} stride {stride} keep {keep}"
                    );
                }
            }
        }
    }
}
