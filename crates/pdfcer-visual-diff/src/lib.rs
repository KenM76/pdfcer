//! # pdfcer-visual-diff: visual comparison over plain pixel buffers
//!
//! The headless pixel logic behind page-by-page visual comparison, with no
//! page renderer in its dependency tree: the SSIM metric ([`ssim`]), a
//! per-page diff and heat-map ([`diff_pixels`], [`diff_heatmap_rgba`]),
//! changed-region grouping ([`changed_groups`]), page-matching signatures and
//! alignment ([`Signature`], [`align`]) and the white-margin finder
//! ([`margin_crop`]). `pdfcer-render` renders pages, wraps the pixels in a
//! [`PixelView`] and re-exports these at its original paths.
//!
//! Every input is a [`PixelView`], validated on construction; a buffer too
//! short for its stated shape is a [`PixelError`], never a panic. No GUI or
//! network dependency.

#![forbid(unsafe_code)]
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

mod diff;
mod margins;
mod matching;
mod pixels;
mod regions;
pub mod ssim;

pub use diff::{ChangedRegion, PageDiff, SizeChanged, diff_heatmap_rgba, diff_pixels};
pub use margins::{WHITE_MARGIN_SCALE, WHITE_MARGIN_THRESHOLD, WhiteMarginCrop, margin_crop};
pub use matching::{Pairing, SIGNATURE_THUMB, Signature, align, similarity};
pub use pixels::{PixelError, PixelFormat, PixelView};
pub use regions::{Group, changed_groups};
