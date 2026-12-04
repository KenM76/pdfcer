//! Rich-media annotation content for pdfcer.
//!
//! [`sound`] reads and writes sound objects (ISO 32000-1 §13.3) and imports
//! WAV files. Depends on `pdfcer-model` only; `pdfcer-core` re-exports
//! [`sound`] at its old path.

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

pub mod sound;
