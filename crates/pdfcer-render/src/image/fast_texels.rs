//! The texel loop for the common image shape: no colour key, matte,
//! overprint or spot planes, at most 4 components of at most 8 bits, or an
//! `/Indexed` palette ([`indexed_texels`]). Ink planes are filled for
//! `DeviceCMYK` only ([`cmyk_texels`]).
//!
//! The output must be byte-identical to `decode_sampled`'s general loop.
//! So the per-component value is read from a table that the general loop's
//! own expression builds (`(dmin + raw * slope).clamp(lo, hi)`), and colour
//! goes through the same `Space::to_rgb`, `TintCache::lookup` and
//! `premultiplied`. The time saved is the general loop's per-texel
//! bookkeeping, plus, for untagged `DeviceGray`/`DeviceRGB`, the byte
//! tables of [`super::plain_texels`].

use colour_memo::ColourMemo;
use pdfcer_color::color::CmykIntent;
use pdfcer_image_codec::sampling::MaskResample;
use tiny_skia::Pixmap;

use super::{CmykTexels, ImageError, Space, TintCache, check_cancel, premultiplied, read_sample};

#[path = "cmyk_texels.rs"]
mod cmyk_texels;
#[path = "colour_memo.rs"]
mod colour_memo;
#[path = "indexed_texels.rs"]
mod indexed_texels;
#[path = "plain_texels.rs"]
mod plain_texels;
#[path = "stencil_texels.rs"]
mod stencil_texels;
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

/// A table per alpha value, each built the first time a texel needs it.
struct ByAlpha<T> {
    rows: Vec<Option<Box<T>>>,
}

impl<T> ByAlpha<T> {
    fn new() -> Self {
        Self {
            rows: std::iter::repeat_with(|| None).take(256).collect(),
        }
    }

    fn row(&mut self, alpha: u8, make: impl FnOnce(u8) -> T) -> Option<&T> {
        let slot = self.rows.get_mut(usize::from(alpha))?;
        Some(slot.get_or_insert_with(|| Box::new(make(alpha))))
    }
}

impl Texels<'_> {
    /// Fill `pixmap`, and `ink` when the image carries ink planes, if the
    /// image fits this loop. `Ok(None)` means it does not, and nothing was
    /// written; otherwise the answer is whether a palette index fell past
    /// the palette's end.
    pub(super) fn fill(
        &self,
        pixmap: &mut Pixmap,
        ink: &mut Option<CmykTexels>,
        tint: &mut Option<TintCache>,
        diag: &mut ColorDiagnostics,
    ) -> Result<Option<bool>, ImageError> {
        match ink {
            None => fill(self, pixmap, tint, diag),
            Some(ink) => fill_with_ink(self, pixmap, ink, tint.is_some(), diag),
        }
    }
}

fn fits(t: &Texels<'_>) -> bool {
    #[cfg(test)]
    if tests::general_only() {
        return false;
    }
    t.bits <= 8 && t.comps == t.step
}

fn fill_with_ink(
    t: &Texels<'_>,
    pixmap: &mut Pixmap,
    ink: &mut CmykTexels,
    tinted: bool,
    diag: &mut ColorDiagnostics,
) -> Result<Option<bool>, ImageError> {
    if !fits(t) || tinted || t.comps != 4 || !matches!(t.space, Space::Cmyk) {
        return Ok(None);
    }
    cmyk_texels::rows(t, &value_tables(t), pixmap, ink, diag)?;
    Ok(Some(false))
}

fn fill(
    t: &Texels<'_>,
    pixmap: &mut Pixmap,
    tint: &mut Option<TintCache>,
    diag: &mut ColorDiagnostics,
) -> Result<Option<bool>, ImageError> {
    if !fits(t) {
        return Ok(None);
    }
    if let Some(palette) = t.space.palette() {
        if t.comps != 1 {
            return Ok(None);
        }
        return indexed_texels::rows(t, palette, pixmap).map(Some);
    }
    let plain = matches!(t.space, Space::Gray | Space::Rgb);
    if t.comps == 0 || t.comps > MAX_FAST_COMPONENTS || (!plain && tint.is_none()) {
        return Ok(None);
    }
    let values = value_tables(t);
    match t.alpha {
        None if plain => plain_texels::opaque_rows(t, &values, pixmap)?,
        Some(alpha) if plain => plain_texels::alpha_rows(t, alpha, &values, pixmap)?,
        _ => colour_rows(t, &values, pixmap, tint, diag)?,
    }
    Ok(Some(false))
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

/// Row `y`'s samples when they are whole bytes and every one is present:
/// byte `x * step + c` is what [`sample`] reads for texel `x`, component `c`.
fn byte_row<'a>(t: &Texels<'a>, y: usize) -> Option<&'a [u8]> {
    if t.bits != 8 {
        return None;
    }
    let start = y.checked_mul(t.stride)?;
    let len = (t.width as usize).checked_mul(t.step)?;
    t.data.get(start..start.checked_add(len)?)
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
    let texels = width.saturating_mul(t.height as usize);
    // An opaque texel's pixel is a function of its samples, so the pixel
    // itself is what is remembered.
    let mut opaque = ColourMemo::new(texels);
    let mut memo = ColourMemo::new(texels);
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
            let key = raw.iter().fold(0, |k, &r| k << 8 | r);
            if let (None, Some(cache)) = (t.alpha, tint.as_mut()) {
                *px = opaque.get(key, || {
                    premultiplied(cache.lookup(t.space, t.intent, raw, comps).0, 255)
                });
                continue;
            }
            let rgb = match tint.as_mut() {
                Some(cache) => memo.get(key, || cache.lookup(t.space, t.intent, raw, comps).0),
                // May report on every texel, so it is asked for every texel.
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

pub(super) use stencil_texels::stencil_rows;
#[cfg(test)]
#[path = "fast_texels_tests.rs"]
mod tests;
