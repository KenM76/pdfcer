//! Untagged `DeviceGray`/`DeviceRGB` texels through byte tables.
//!
//! Each stored channel byte depends on one raw sample (and the texel's
//! alpha), so it is tabled through the general loop's own chain: the
//! clamped value, `Rgb::from_gray`, `premultiplied`.

use tiny_skia::{Pixmap, PremultipliedColorU8};

use super::super::{ImageError, check_cancel, premultiplied};
use super::{ByAlpha, Texels, byte_row, sample};
use crate::gstate::Rgb;
use crate::mask::AlphaPlane;

/// The stored byte for every raw sample of one component at `alpha`.
pub(super) fn byte_table(values: &[f32], alpha: u8) -> [u8; 256] {
    std::array::from_fn(|raw| {
        values
            .get(raw)
            .map_or(0, |&v| premultiplied(Rgb::from_gray(v), alpha).red())
    })
}

/// The stored texel for already-premultiplied channel bytes.
pub(super) fn stored(r: u8, g: u8, b: u8, alpha: u8) -> PremultipliedColorU8 {
    PremultipliedColorU8::from_rgba(r, g, b, alpha).unwrap_or(PremultipliedColorU8::TRANSPARENT)
}

fn opaque(r: u8, g: u8, b: u8) -> PremultipliedColorU8 {
    stored(r, g, b, 255)
}

/// Every component's [`byte_table`] at one alpha; absent components are zero.
pub(super) fn byte_tables<const N: usize>(values: &[Vec<f32>], alpha: u8) -> [[u8; 256]; N] {
    std::array::from_fn(|c| values.get(c).map_or([0; 256], |v| byte_table(v, alpha)))
}

/// The raw sample at index `at` of a row, from the row's bytes when it has
/// them.
pub(super) fn raw_at(t: &Texels<'_>, bytes: Option<&[u8]>, base: usize, at: usize) -> usize {
    match bytes.and_then(|b| b.get(at)) {
        Some(&byte) => usize::from(byte),
        None => sample(t, base, at) as usize,
    }
}

/// Fill `pixmap` from an image under an alpha plane.
pub(super) fn alpha_rows(
    t: &Texels<'_>,
    alpha: &AlphaPlane,
    values: &[Vec<f32>],
    pixmap: &mut Pixmap,
) -> Result<(), ImageError> {
    let mut by_alpha = ByAlpha::<[[u8; 256]; 3]>::new();
    let width = t.width as usize;
    let gray = t.comps == 1;
    for (y, row) in pixmap.pixels_mut().chunks_mut(width.max(1)).enumerate() {
        check_cancel(t.cancel)?;
        let base = y.saturating_mul(t.stride).saturating_mul(8);
        let bytes = byte_row(t, y);
        for (x, px) in row.iter_mut().enumerate() {
            let a = alpha.at(x as u32, y as u32, t.width, t.height, t.resample);
            let Some([t0, t1, t2]) = by_alpha.row(a, |a| byte_tables(values, a)) else {
                continue;
            };
            let first = x.saturating_mul(t.step);
            let byte = |table: &[u8; 256], c: usize| {
                let raw = raw_at(t, bytes, base, first + c);
                table.get(raw).copied().unwrap_or(0)
            };
            *px = if gray {
                let v = byte(t0, 0);
                stored(v, v, v, a)
            } else {
                stored(byte(t0, 0), byte(t1, 1), byte(t2, 2), a)
            };
        }
    }
    Ok(())
}

/// Fill `pixmap` from an image with no alpha plane.
pub(super) fn opaque_rows(
    t: &Texels<'_>,
    values: &[Vec<f32>],
    pixmap: &mut Pixmap,
) -> Result<(), ImageError> {
    let tables: Vec<[u8; 256]> = values.iter().map(|v| byte_table(v, 255)).collect();
    let zero = [0u8; 256];
    let table = |c: usize| tables.get(c).unwrap_or(&zero);
    let (t0, t1, t2) = (table(0), table(1), table(2));
    let at = |table: &[u8; 256], raw: usize| table.get(raw).copied().unwrap_or(0);
    let width = t.width as usize;
    let gray = t.comps == 1;
    for (y, row) in pixmap.pixels_mut().chunks_mut(width.max(1)).enumerate() {
        check_cancel(t.cancel)?;
        match byte_row(t, y) {
            Some(src) if gray => {
                for (px, &g) in row.iter_mut().zip(src) {
                    let v = at(t0, usize::from(g));
                    *px = opaque(v, v, v);
                }
            }
            Some(src) => {
                for (px, rgb) in row.iter_mut().zip(src.as_chunks::<3>().0) {
                    let [r, g, b] = rgb.map(usize::from);
                    *px = opaque(at(t0, r), at(t1, g), at(t2, b));
                }
            }
            None if gray
                && packed_row(t, y).is_some_and(|src| unpack_gray(row, src, t.bits, t0)) => {}
            None => {
                let base = y.saturating_mul(t.stride).saturating_mul(8);
                for (x, px) in row.iter_mut().enumerate() {
                    let first = x.saturating_mul(t.step);
                    let byte = |table, c| at(table, sample(t, base, first + c) as usize);
                    *px = if gray {
                        let v = byte(t0, 0);
                        opaque(v, v, v)
                    } else {
                        opaque(byte(t0, 0), byte(t1, 1), byte(t2, 2))
                    };
                }
            }
        }
    }
    Ok(())
}

/// Row `y`'s bytes when its samples are narrower than a byte and every one
/// is present.
fn packed_row<'a>(t: &Texels<'a>, y: usize) -> Option<&'a [u8]> {
    if !matches!(t.bits, 1 | 2 | 4) || t.step != 1 {
        return None;
    }
    let start = y.checked_mul(t.stride)?;
    let len = (t.width as usize).checked_mul(t.bits as usize)?.div_ceil(8);
    t.data.get(start..start.checked_add(len)?)
}

/// Fill a gray row from packed samples, high-order sample first. `false`,
/// with nothing written, for a depth that does not pack into a byte.
fn unpack_gray(row: &mut [PremultipliedColorU8], src: &[u8], bits: u32, table: &[u8; 256]) -> bool {
    let Some(per_byte) = 8u32.checked_div(bits).filter(|n| *n > 1) else {
        return false;
    };
    let mask = (1u8 << bits) - 1;
    for (pixels, &byte) in row.chunks_mut(per_byte as usize).zip(src) {
        let mut shift = 8;
        for px in pixels {
            shift -= bits;
            let v = table
                .get(usize::from((byte >> shift) & mask))
                .copied()
                .unwrap_or(0);
            *px = opaque(v, v, v);
        }
    }
    true
}
