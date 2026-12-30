//! `DeviceCMYK` texels with their ink planes.
//!
//! The colour is the general loop's `Space::to_rgb` on its tabled, clamped
//! components; a texel repeating its predecessor's four samples reuses that
//! answer, which a pure conversion makes exact. The ink planes store each
//! authored component premultiplied, which is a [`byte_tables`] lookup.

use tiny_skia::Pixmap;

use super::super::{CmykTexels, ImageError, check_cancel, premultiplied};
use super::plain_texels::{byte_tables, raw_at, stored};
use super::{ByAlpha, Texels, byte_row};
use crate::color::ColorDiagnostics;
use crate::gstate::Rgb;

/// Fill `pixmap` and `ink` from a four-component image.
pub(super) fn rows(
    t: &Texels<'_>,
    values: &[Vec<f32>],
    pixmap: &mut Pixmap,
    ink: &mut CmykTexels,
    diag: &mut ColorDiagnostics,
) -> Result<(), ImageError> {
    let mut by_alpha = ByAlpha::<[[u8; 256]; 4]>::new();
    let width = (t.width as usize).max(1);
    let value = |c: usize, raw: usize| values.get(c).and_then(|v| v.get(raw)).copied();
    let planes = pixmap
        .pixels_mut()
        .chunks_mut(width)
        .zip(ink.cmy.pixels_mut().chunks_mut(width))
        .zip(ink.k.pixels_mut().chunks_mut(width));
    let mut last: Option<([usize; 4], Rgb)> = None;
    for (y, ((row, cmy_row), k_row)) in planes.enumerate() {
        check_cancel(t.cancel)?;
        let base = y.saturating_mul(t.stride).saturating_mul(8);
        let bytes = byte_row(t, y);
        let texels = row.iter_mut().zip(cmy_row).zip(k_row).enumerate();
        for (x, ((px, cmy), k)) in texels {
            let first = x.saturating_mul(t.step);
            let raw: [usize; 4] = std::array::from_fn(|c| raw_at(t, bytes, base, first + c));
            let rgb = match last {
                Some((seen, rgb)) if seen == raw => rgb,
                _ => {
                    let comps: [f32; 4] = std::array::from_fn(|c| {
                        value(c, raw.get(c).copied().unwrap_or(0)).unwrap_or(0.0)
                    });
                    let rgb = t.space.to_rgb(t.intent, &comps, diag);
                    last = Some((raw, rgb));
                    rgb
                }
            };
            let a = t.alpha.map_or(255u8, |p| {
                p.at(x as u32, y as u32, t.width, t.height, t.resample)
            });
            *px = premultiplied(rgb, a);
            let Some(tables) = by_alpha.row(a, |a| byte_tables(values, a)) else {
                continue;
            };
            let [c, m, y, k_ink] = std::array::from_fn(|i| {
                let raw = raw.get(i).copied().unwrap_or(0);
                tables.get(i).and_then(|t| t.get(raw)).copied().unwrap_or(0)
            });
            *cmy = stored(c, m, y, a);
            *k = stored(k_ink, k_ink, k_ink, a);
        }
    }
    Ok(())
}
