//! Packed PDF image samples (ISO 32000-2 §8.9.3): components interleaved,
//! each row padded to a byte boundary, most significant bit first, at 1, 2,
//! 4, 8 or 16 bits per component.
//!
//! - **Skew**: [`detect_skew`] measures the skew of a greyscale raster.
//!   `pdfcer-core` re-exports it, with its document-level verbs, as
//!   `pdfcer_core::deskew`.
//! - **Resampling**: PIL's separable convolution, shared by `pdfcer-core`'s
//!   image upscale and optimizer and `pdfcer-ocr`'s page upscaler.
//!
//! Items marked `#[doc(hidden)]` with a "workspace-internal" comment are
//! `pub` only so a sibling crate can call them. They are not API.
//!
//! No dependencies; builds for wasm32.

#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    clippy::arithmetic_side_effects
)]

mod kernel;
mod method;
mod raster;
mod resample;
mod skew;

pub use kernel::{Kernel, coeffs};
pub use method::{ResampleMethod, axis_ppi};
pub use raster::Raster;
pub use resample::resample_with;
pub use skew::{MAX_SKEW_DEGREES, SkewEstimate, detect_in_samples, detect_skew, rotate_samples};
