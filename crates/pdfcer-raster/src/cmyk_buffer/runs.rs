//! Blocks of identical pixels treated as one.
//!
//! Every per-pixel formula here is a pure function of the pixel's own
//! planes, so a block whose pixels match bit for bit has one answer. Flat
//! artwork on a large page is mostly such blocks.

use super::{
    Blend, Chan, CmykBuffer, PixelCmyk, SpotSource, composite_element_cmyk, process_at, read_spots,
};
use std::ops::Range;

/// Pixels in a whole block.
const RUN: usize = 16;

/// The pixel indices of `region`'s rows in a raster `width` wide, in blocks
/// of [`RUN`] with a shorter one ending each row.
pub(super) fn blocks(
    region: (u32, u32, u32, u32),
    width: u32,
) -> impl Iterator<Item = Range<usize>> {
    let (x0, y0, x1, y1) = region;
    (y0..y1).flat_map(move |y| {
        let row = y.saturating_mul(width);
        let (first, end) = (row.saturating_add(x0), row.saturating_add(x1));
        (first as usize..end as usize)
            .step_by(RUN)
            .map(move |at| at..at.saturating_add(RUN).min(end as usize))
    })
}

/// The value all of `span` holds, bit for bit; `None` for a short block.
#[inline]
fn flat(plane: &[Chan], span: &Range<usize>) -> Option<Chan> {
    let block: &[Chan; RUN] = plane.get(span.clone())?.try_into().ok()?;
    let first = block[0].to_bits();
    (block.iter().fold(0, |acc, v| acc | (v.to_bits() ^ first)) == 0).then_some(block[0])
}

/// The byte all of `span` holds; `None` for a short block.
#[inline]
pub(super) fn flat_byte(bytes: &[u8], span: &Range<usize>) -> Option<u8> {
    let block: &[u8; RUN] = bytes.get(span.clone())?.try_into().ok()?;
    (*block == [block[0]; RUN]).then_some(block[0])
}

/// The pixel all of `span` holds, or `None` when they differ or the
/// block is a short one.
#[inline]
pub(super) fn flat_pixel(buffer: &CmykBuffer, span: &Range<usize>) -> Option<PixelCmyk> {
    let a = flat(&buffer.alpha, span)?;
    for plane in &buffer.planes {
        flat(plane, span)?;
    }
    for plane in &buffer.spots {
        flat(&plane.tint, span)?;
    }
    Some(PixelCmyk {
        c: process_at(buffer, span.start),
        s: read_spots(buffer, span.start),
        a,
    })
}

/// Replace a flat block by `formula` of its pixel. Returns how many
/// pixels changed, or `None`, having done nothing, where the block must
/// be taken a pixel at a time: it is not flat, or this buffer is a
/// knockout group, whose pixels also answer to planes of its own.
#[inline]
pub(super) fn map_flat(
    buffer: &mut CmykBuffer,
    span: &Range<usize>,
    formula: impl FnOnce(&PixelCmyk) -> PixelCmyk,
) -> Option<u32> {
    if buffer.knockout.is_some() {
        return None;
    }
    let before = flat_pixel(buffer, span)?;
    let after = formula(&before);
    let fill = |plane: &mut [Chan], v: Chan| {
        if let Some(block) = plane.get_mut(span.clone()) {
            block.fill(v.clamp(0.0, 1.0));
        }
    };
    for (plane, v) in buffer.planes.iter_mut().zip(after.c) {
        fill(plane, v);
    }
    for (plane, &v) in buffer.spots.iter_mut().zip(after.s.iter()) {
        fill(&mut plane.tint, v);
    }
    fill(&mut buffer.alpha, after.a);
    Some(if after != before { RUN as u32 } else { 0 })
}

/// [`CmykBuffer::composite_at`] over a flat block under one `source`; `None`
/// as in [`map_flat`].
#[inline]
pub(super) fn composite_flat(
    buffer: &mut CmykBuffer,
    span: &Range<usize>,
    source: &PixelCmyk,
    blend: Blend,
) -> Option<u32> {
    let mut last = std::mem::take(&mut buffer.last);
    let changed = map_flat(buffer, span, |before| {
        last.get(before, source, (blend, SpotSource::Paint), || {
            composite_element_cmyk(*before, *source, blend)
        })
    });
    buffer.last = last;
    changed
}
#[cfg(test)]
#[path = "runs_tests.rs"]
mod tests;
