//! A mask finer than its image, kept at the mask's own resolution.
//!
//! ISO 32000-1 §11.6.5.3 / Table 145: an `/SMask`'s `Width` and `Height`
//! "need not be the same as" the parent's (absent `/Matte`), and §8.9.6.3
//! lets a stencil `/Mask` differ the same way; both are mapped onto the unit
//! square. Resampling the mask down to a coarse base grid erases its detail,
//! so the image is instead expanded to the finer grid: each output texel takes
//! the base texel whose area contains its centre — the point-sampling
//! §8.9.5.3 already gives an un-interpolated base — and its own mask sample.

use pdfcer_image_codec::peak::DecodeLimits;
use pdfcer_image_codec::sampling::MaskResample;
use tiny_skia::Pixmap;

use super::{DecodedImage, ImageError, ImageNotes, Transparency, premultiplied};
use crate::font::RenderPolicy;
use crate::gstate::Rgb;
use crate::mask::AlphaPlane;

/// The image decoded on its mask's finer grid, or `None` to decode as usual.
/// `sampled` decodes the image with the given notes and transparency; it is
/// called here with the alpha, colour key and `/Matte` all removed.
pub(super) fn decode(
    tr: &Transparency<'_>,
    size: (u32, u32),
    policy: RenderPolicy,
    notes: &ImageNotes,
    sampled: impl FnOnce(ImageNotes, &Transparency<'_>) -> Result<DecodedImage, ImageError>,
) -> Result<Option<DecodedImage>, ImageError> {
    let Some(plane) = tr.alpha.as_ref().filter(|_| tr.colour_key.is_none()) else {
        return Ok(None);
    };
    let Some(out) = grid(Some(plane), size, &policy.decode_limits) else {
        return Ok(None);
    };
    let notes = ImageNotes {
        mask_resampled: plane.dimensions() != out,
        ..notes.clone()
    };
    let bare = Transparency {
        alpha: None,
        colour_key: None,
        matte: None,
    };
    let opaque = sampled(notes, &bare)?;
    Ok(expand(opaque, plane, out, policy.mask_resample))
}

/// Note a mask whose size differs from the image's, and drop its `/Matte`.
///
/// Table 145's `Width` row: with a `Matte` entry the mask "shall be the same
/// as the `Width` value of the parent image". A mismatched `/Matte` mask is
/// therefore non-conformant, and un-premultiplying with a resampled alpha
/// would divide each sample by an alpha that is not its own. The ALPHA is
/// still honoured; only the colour correction is dropped, by name.
pub(super) fn drop_resampled_matte(
    tr: &mut Transparency<'_>,
    size: (u32, u32),
    notes: &mut ImageNotes,
) {
    if let Some(plane) = &tr.alpha
        && plane.dimensions() != size
    {
        notes.mask_resampled = true;
        if tr.matte.is_some() {
            tr.matte = None;
            notes.matte_not_undone = Some("matte/dimension-mismatch");
        }
    }
}

/// The output grid when `plane` is finer than `(width, height)` on some axis
/// and the larger buffer fits `limits`; `None` keeps the base grid.
pub(super) fn grid(
    plane: Option<&AlphaPlane>,
    (width, height): (u32, u32),
    limits: &DecodeLimits,
) -> Option<(u32, u32)> {
    let (mw, mh) = plane?.dimensions();
    let out = (width.max(mw), height.max(mh));
    if out == (width, height) {
        return None;
    }
    let pixels = u64::from(out.0) * u64::from(out.1);
    let within_count = limits.max_pixels.is_none_or(|max| pixels <= max);
    let bytes = pixels.saturating_mul(4 + limits.downstream_bytes_per_pixel);
    (within_count && bytes <= limits.memory_budget).then_some(out)
}

/// `decoded` (decoded opaque at its own grid) expanded to `out`, with
/// `plane`'s alpha. `None` when `decoded` carries per-texel ink or overprint
/// planes, which stay on the base grid; the caller then decodes as before.
pub(super) fn expand(
    decoded: DecodedImage,
    plane: &AlphaPlane,
    (ow, oh): (u32, u32),
    filter: MaskResample,
) -> Option<DecodedImage> {
    if decoded.ink.is_some() || decoded.overprint.is_some() {
        return None;
    }
    let base = &decoded.pixmap;
    let (bw, bh) = (base.width(), base.height());
    let mut out = Pixmap::new(ow, oh)?;
    let texels = base.pixels();
    for (y, row) in out.pixels_mut().chunks_exact_mut(ow as usize).enumerate() {
        let by = AlphaPlane::project(y as u32, oh, bh);
        for (x, slot) in row.iter_mut().enumerate() {
            let bx = AlphaPlane::project(x as u32, ow, bw);
            // A texel the decode itself suppressed stays transparent.
            let Some(src) = texels
                .get((by * bw + bx) as usize)
                .filter(|t| t.alpha() > 0)
            else {
                continue;
            };
            let c = src.demultiply();
            let rgb = Rgb {
                r: f32::from(c.red()) / 255.0,
                g: f32::from(c.green()) / 255.0,
                b: f32::from(c.blue()) / 255.0,
            };
            *slot = premultiplied(rgb, plane.at(x as u32, y as u32, ow, oh, filter));
        }
    }
    Some(DecodedImage {
        pixmap: out,
        ..decoded
    })
}
