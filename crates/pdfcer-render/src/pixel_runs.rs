//! Blocks of identical pixels in a pixmap.

use std::ops::Range;

use tiny_skia::{Pixmap, PremultipliedColorU8};

/// Pixels in a whole block.
pub(crate) const RUN: usize = 16;

/// The pixel a whole block holds throughout; `None` if it holds several or
/// `at` is not a whole block.
#[inline]
pub(crate) fn flat(from: &Pixmap, at: &Range<usize>) -> Option<PremultipliedColorU8> {
    let bytes = from.data().get(at.start * 4..at.end * 4)?;
    let block: &[u8; RUN * 4] = bytes.try_into().ok()?;
    let [a, b, c, d, ..] = *block;
    let (pixels, _) = block.as_chunks::<4>();
    let first = u32::from_ne_bytes([a, b, c, d]);
    let differs = |acc, p: &[u8; 4]| acc | (u32::from_ne_bytes(*p) ^ first);
    (pixels.iter().fold(0, differs) == 0)
        .then(|| from.pixels().get(at.start).copied())
        .flatten()
}
