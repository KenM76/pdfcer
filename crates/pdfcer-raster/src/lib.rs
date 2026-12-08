//! # pdfcer-raster — the compositor and the colorant buffer
//!
//! The part of pdfcer's renderer that needs no PDF: ISO 32000-1 clause 11's
//! compositing arithmetic over single pixels ([`compositor`]) and the
//! subtractive CMYK + spot colorant buffer that paints, overprint and
//! transparency groups are composited into ([`cmyk_buffer`]).
//!
//! A caller sizes the buffer to its **target region** — a whole page, or
//! one band of it — and supplies device-space coverage as `tiny_skia`
//! pixmaps and masks. Nothing here reads a content stream or a colour
//! space; `pdfcer-render` resolves those and re-exports this crate at its
//! old paths.
//!
//! - [`compositor`]: §11.3.6 / §11.4.4 / §11.4.8 element compositing, the
//!   blend-mode mapping from `tiny_skia`, and backdrop removal.
//! - [`cmyk_buffer`]: the four process planes plus up to
//!   [`compositor::MAX_SPOTS`] spot planes, with a byte ceiling a caller
//!   can raise.
//! - [`process`]: the naive max-GCR sRGB / CMYK pair, exact inverses.

#![forbid(unsafe_code)]
// Panic-free: the buffer composites paints decoded from untrusted pages.
// Tests opt out per module.
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented
)]

pub mod cmyk_buffer;
pub mod compositor;
pub mod process;
