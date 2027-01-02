//! `DeviceCMYK` texels with their ink planes.
//!
//! The colour is the general loop's `Space::to_rgb` on its tabled, clamped
//! components, remembered by [`ColourMemo`], which a pure conversion makes
//! exact. The ink planes store each authored component premultiplied, which
//! is a [`byte_tables`] lookup.

use tiny_skia::{Pixmap, PremultipliedColorU8};

use super::super::{CmykTexels, ImageError, check_cancel, premultiplied};
use super::colour_memo::{ColourMemo, pack};
use super::plain_texels::{byte_tables, raw_at, stored};
use super::{ByAlpha, Texels, byte_row};
use crate::color::ColorDiagnostics;
use crate::gstate::Rgb;

/// The colour of four raw samples.
fn colour(t: &Texels<'_>, values: &[Vec<f32>], raw: [u8; 4], diag: &mut ColorDiagnostics) -> Rgb {
    let mut comps = [0.0_f32; 4];
    for ((comp, raw), table) in comps.iter_mut().zip(raw).zip(values) {
        *comp = table.get(usize::from(raw)).copied().unwrap_or(0.0);
    }
    t.space.to_rgb(t.intent, &comps, diag)
}

/// The ink planes' pixels for four raw samples.
fn inks(
    tables: &[[u8; 256]; 4],
    raw: [u8; 4],
    alpha: u8,
) -> (PremultipliedColorU8, PremultipliedColorU8) {
    let [tc, tm, ty, tk] = tables;
    let [c, m, y, k] = raw.map(usize::from);
    let at = |table: &[u8; 256], raw: usize| table.get(raw).copied().unwrap_or(0);
    let k = at(tk, k);
    (
        stored(at(tc, c), at(tm, m), at(ty, y), alpha),
        stored(k, k, k, alpha),
    )
}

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
    let texels = width.saturating_mul(t.height as usize);
    // An opaque texel's pixel is a function of its samples, so the pixel
    // itself is what is remembered.
    let mut opaque = ColourMemo::new(texels);
    let mut memo = ColourMemo::new(texels);
    let planes = pixmap
        .pixels_mut()
        .chunks_mut(width)
        .zip(ink.cmy.pixels_mut().chunks_mut(width))
        .zip(ink.k.pixels_mut().chunks_mut(width));
    for (y, ((row, cmy_row), k_row)) in planes.enumerate() {
        check_cancel(t.cancel)?;
        let base = y.saturating_mul(t.stride).saturating_mul(8);
        let bytes = byte_row(t, y);
        let row = row.iter_mut().zip(cmy_row).zip(k_row);
        if let (Some(bytes), None) = (bytes, t.alpha) {
            let Some(tables) = by_alpha.row(255, |a| byte_tables(values, a)) else {
                continue;
            };
            for (((px, cmy), k), &raw) in row.zip(bytes.as_chunks::<4>().0) {
                *px = opaque.get(pack(raw), || {
                    premultiplied(colour(t, values, raw, diag), 255)
                });
                (*cmy, *k) = inks(tables, raw, 255);
            }
            continue;
        }
        for (x, ((px, cmy), k)) in row.enumerate() {
            let first = x.saturating_mul(t.step);
            #[allow(clippy::cast_possible_truncation)] // at most 8 bits a sample
            let raw = std::array::from_fn(|c| raw_at(t, bytes, base, first + c) as u8);
            let a = t.alpha.map_or(255u8, |p| {
                p.at(x as u32, y as u32, t.width, t.height, t.resample)
            });
            *px = premultiplied(memo.get(pack(raw), || colour(t, values, raw, diag)), a);
            if let Some(tables) = by_alpha.row(a, |a| byte_tables(values, a)) {
                (*cmy, *k) = inks(tables, raw, a);
            }
        }
    }
    Ok(())
}
