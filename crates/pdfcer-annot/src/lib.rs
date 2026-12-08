//! Annotation and outline readers for pdfcer (ISO 32000-1 §12.3, §12.5),
//! and the annotation value types shared by everything above them.
//!
//! - [`annot`] — the per-page annotation census: flags, appearance-stream
//!   selection, optional-content visibility.
//! - [`outline`] — the `/Outlines` tree and destination resolution.
//! - [`style`] — [`style::Color`], [`style::BorderDash`], [`style::Quad`] and
//!   the `/BS`, `/DA` and number-array readers.
//! - [`options`] — reader policies for two spec ambiguities.
//!
//! Depends only on `pdfcer-model`, `pdfcer-fonts` and `pdfcer-color`; an edit
//! session is never needed to read. `pdfcer-core` re-exports [`annot`] and
//! [`outline`] at their old paths, and [`style`] and [`options`] items at
//! `annot_author` and `settings`.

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

pub mod annot;
pub mod options;
pub mod outline;
pub mod region_mark;
pub mod style;
#[doc(hidden)]
pub mod widget_frame;
