//! `/Indexed` texels: the palette entry and its premultiplication are
//! tabled per raw index, so a texel is one lookup.
//!
//! The index comes from the general loop's own expression
//! (`(dmin + raw * slope).round().max(0.0)`, §8.6.6.3 after §8.9.5.2), an
//! index past the palette paints black and is reported, and each stored
//! colour is `premultiplied` of the entry at the texel's alpha.

use tiny_skia::{Pixmap, PremultipliedColorU8};

use super::super::{ImageError, check_cancel, premultiplied};
use super::{ByAlpha, Texels, byte_row, sample};
use crate::gstate::Rgb;

type Row = [PremultipliedColorU8; 256];

/// Fill `pixmap`; the answer is whether any texel indexed past `palette`.
pub(super) fn rows(
    t: &Texels<'_>,
    palette: &[Rgb],
    pixmap: &mut Pixmap,
) -> Result<bool, ImageError> {
    let (dmin, slope) = t.ramp.first().copied().unwrap_or((0.0, 1.0));
    let entry = |raw: usize| {
        let index = (dmin + raw as f32 * slope).round().max(0.0) as usize;
        palette.get(index).copied()
    };
    let absent: [bool; 256] = std::array::from_fn(|raw| entry(raw).is_none());
    let colours = |alpha: u8| -> Row {
        std::array::from_fn(|raw| premultiplied(entry(raw).unwrap_or(Rgb::BLACK), alpha))
    };
    let mut by_alpha = ByAlpha::new();
    let mut missing = false;
    let width = t.width as usize;
    for (y, row) in pixmap.pixels_mut().chunks_mut(width.max(1)).enumerate() {
        check_cancel(t.cancel)?;
        let base = y.saturating_mul(t.stride).saturating_mul(8);
        let bytes = byte_row(t, y);
        for (x, px) in row.iter_mut().enumerate() {
            let raw = match bytes.and_then(|b| b.get(x)) {
                Some(&byte) => usize::from(byte),
                None => sample(t, base, x) as usize,
            };
            let a = t.alpha.map_or(255u8, |p| {
                p.at(x as u32, y as u32, t.width, t.height, t.resample)
            });
            missing |= absent.get(raw).copied().unwrap_or(true);
            let colour = by_alpha.row(a, colours).and_then(|r| r.get(raw));
            *px = colour.copied().unwrap_or(PremultipliedColorU8::TRANSPARENT);
        }
    }
    Ok(missing)
}
