//! File-size tooling for pdfcer.
//!
//! [`space_audit`] attributes a file's bytes to content categories. Depends on
//! `pdfcer-model` only; `pdfcer-core` re-exports [`space_audit`] at its old
//! path.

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

mod resample;
pub mod space_audit;
pub mod ssim;

pub use resample::ResampleMethod;
