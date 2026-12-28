//! The texel loop for the common image shape: no palette, colour key,
//! matte, ink, overprint or spot planes, at most 4 components of at most
//! 8 bits.
//!
//! The output must be byte-identical to `decode_sampled`'s general loop.
//! So the per-component value is read from a table that the general loop's
//! own expression builds (`(dmin + raw * slope).clamp(lo, hi)`), and colour
//! goes through the same `Space::to_rgb`, `TintCache::lookup` and
//! `premultiplied`. The time saved is the general loop's per-texel
//! bookkeeping, plus, for untagged `DeviceGray`/`DeviceRGB` without a soft
//! mask, a direct byte table.

use pdfcer_color::color::CmykIntent;
use pdfcer_image_codec::sampling::MaskResample;
use tiny_skia::{Pixmap, PremultipliedColorU8};

use super::{ImageError, Space, TintCache, check_cancel, premultiplied, read_sample};
use crate::cancel::RenderCancel;
use crate::color::ColorDiagnostics;
use crate::mask::AlphaPlane;

/// The widest texel this loop takes. Wider spaces keep the general loop.
const MAX_FAST_COMPONENTS: usize = 4;

/// One image's sample geometry and colour inputs, as `decode_sampled`
/// resolved them.
pub(super) struct Texels<'a> {
    pub data: &'a [u8],
    pub stride: usize,
    pub bits: u32,
    /// Samples per texel in the data (the layout's count).
    pub step: usize,
    /// Samples per texel that are read (the space's count, here equal).
    pub comps: usize,
    pub width: u32,
    pub height: u32,
    pub ramp: &'a [(f32, f32)],
    pub clamp: &'a [(f32, f32)],
    pub space: &'a Space,
    pub intent: CmykIntent,
    pub alpha: Option<&'a AlphaPlane>,
    pub resample: MaskResample,
    pub cancel: Option<&'a RenderCancel>,
}

/// Fill `pixmap` when the image fits this loop. `Ok(false)` means it does
/// not, and nothing was written.
pub(super) fn fill(
    t: &Texels<'_>,
    pixmap: &mut Pixmap,
    tint: &mut Option<TintCache>,
    diag: &mut ColorDiagnostics,
) -> Result<bool, ImageError> {
    let plain = matches!(t.space, Space::Gray | Space::Rgb);
    if t.bits > 8
        || t.comps == 0
        || t.comps > MAX_FAST_COMPONENTS
        || t.comps != t.step
        || (!plain && tint.is_none())
    {
        return Ok(false);
    }
    let values = value_tables(t);
    if plain && t.alpha.is_none() {
        byte_rows(t, &values, pixmap)?;
    } else {
        colour_rows(t, &values, pixmap, tint, diag)?;
    }
    Ok(true)
}

/// Per component, the general loop's clamped value for every raw sample.
fn value_tables(t: &Texels<'_>) -> Vec<Vec<f32>> {
    (0..t.comps)
        .map(|c| {
            let (dmin, slope) = t.ramp.get(c).copied().unwrap_or((0.0, 1.0));
            let (lo, hi) = t.clamp.get(c).copied().unwrap_or((0.0, 1.0));
            (0..1u32 << t.bits)
                .map(|raw| (dmin + raw as f32 * slope).clamp(lo, hi))
                .collect()
        })
        .collect()
}

fn sample(t: &Texels<'_>, row_bit_base: usize, index: usize) -> u32 {
    if t.bits == 8 {
        let at = row_bit_base / 8 + index;
        u32::from(t.data.get(at).copied().unwrap_or(0))
    } else {
        read_sample(t.data, row_bit_base + index * t.bits as usize, t.bits)
    }
}

/// Opaque `DeviceGray`/`DeviceRGB`: each channel's output byte depends on
/// one raw sample, so it is tabled through the exact general-loop chain.
fn byte_rows(t: &Texels<'_>, values: &[Vec<f32>], pixmap: &mut Pixmap) -> Result<(), ImageError> {
    let bytes: Vec<Vec<u8>> = values
        .iter()
        .map(|table| {
            table
                .iter()
                .map(|&v| {
                    let rgb = crate::gstate::Rgb::from_gray(v);
                    premultiplied(rgb, 255).red()
                })
                .collect()
        })
        .collect();
    let width = t.width as usize;
    let gray = t.comps == 1;
    for (y, row) in pixmap.pixels_mut().chunks_mut(width.max(1)).enumerate() {
        check_cancel(t.cancel)?;
        let base = y.saturating_mul(t.stride).saturating_mul(8);
        for (x, px) in row.iter_mut().enumerate() {
            let first = x.saturating_mul(t.step);
            let byte = |c: usize| {
                let raw = sample(t, base, first + c) as usize;
                bytes.get(c).and_then(|b| b.get(raw)).copied().unwrap_or(0)
            };
            let (r, g, b) = if gray {
                let v = byte(0);
                (v, v, v)
            } else {
                (byte(0), byte(1), byte(2))
            };
            *px = PremultipliedColorU8::from_rgba(r, g, b, 255)
                .unwrap_or(PremultipliedColorU8::TRANSPARENT);
        }
    }
    Ok(())
}

/// Every other eligible image: tabled values, then the general loop's own
/// colour conversion and premultiplication.
fn colour_rows(
    t: &Texels<'_>,
    values: &[Vec<f32>],
    pixmap: &mut Pixmap,
    tint: &mut Option<TintCache>,
    diag: &mut ColorDiagnostics,
) -> Result<(), ImageError> {
    let width = t.width as usize;
    let n = t.comps;
    let mut raw = [0u32; MAX_FAST_COMPONENTS];
    let mut comps = [0.0f32; MAX_FAST_COMPONENTS];
    let (Some(raw), Some(comps)) = (raw.get_mut(..n), comps.get_mut(..n)) else {
        return Ok(());
    };
    for (y, row) in pixmap.pixels_mut().chunks_mut(width.max(1)).enumerate() {
        check_cancel(t.cancel)?;
        let base = y.saturating_mul(t.stride).saturating_mul(8);
        for (x, px) in row.iter_mut().enumerate() {
            let first = x.saturating_mul(t.step);
            for (c, ((r, v), table)) in raw.iter_mut().zip(comps.iter_mut()).zip(values).enumerate()
            {
                *r = sample(t, base, first + c);
                *v = table.get(*r as usize).copied().unwrap_or(0.0);
            }
            let rgb = match tint.as_mut() {
                Some(cache) => cache.lookup(t.space, t.intent, raw, comps).0,
                None => t.space.to_rgb(t.intent, comps, diag),
            };
            let a = t.alpha.map_or(255u8, |p| {
                p.at(x as u32, y as u32, t.width, t.height, t.resample)
            });
            *px = premultiplied(rgb, a);
        }
    }
    Ok(())
}
