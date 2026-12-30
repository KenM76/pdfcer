//! Untagged `DeviceGray`/`DeviceRGB` texels through byte tables.
//!
//! Each stored channel byte depends on one raw sample (and the texel's
//! alpha), so it is tabled through the general loop's own chain: the
//! clamped value, `Rgb::from_gray`, `premultiplied`.

use tiny_skia::{Pixmap, PremultipliedColorU8};

use super::super::{ImageError, check_cancel, premultiplied};
use super::{Texels, byte_row, sample};
use crate::gstate::Rgb;

/// The stored byte for every raw sample of one component at `alpha`.
pub(super) fn byte_table(values: &[f32], alpha: u8) -> [u8; 256] {
    std::array::from_fn(|raw| {
        values
            .get(raw)
            .map_or(0, |&v| premultiplied(Rgb::from_gray(v), alpha).red())
    })
}

fn opaque(r: u8, g: u8, b: u8) -> PremultipliedColorU8 {
    PremultipliedColorU8::from_rgba(r, g, b, 255).unwrap_or(PremultipliedColorU8::TRANSPARENT)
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
