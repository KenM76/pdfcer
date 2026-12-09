//! 2-D affine geometry for pdfcer (ISO 32000-1 §8.3, §8.5).
//!
//! [`geometry`] holds [`geometry::Point`], [`geometry::Matrix`],
//! [`geometry::Bounds`] and [`geometry::Rgb`]; [`lines`] the pure line
//! measurements (picked lines, axis-constrained lengths, polyline length,
//! polygon area) shared by vector picking and ce dimensions. Depends on
//! `pdfcer-color` and `pdfcer-model` (for `Rgb` into the device colour); `pdfcer-core` re-exports the module at `vector::geometry`.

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

pub mod geometry;
pub mod lines;
pub mod parallel;
