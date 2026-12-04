//! The AcroForm reader for pdfcer (ISO 32000-1 §12.7).
//!
//! [`forms`] parses the interactive form: [`forms::parse_acroform`] walks the
//! field tree and returns every terminal field with its widgets. Depends on
//! `pdfcer-model`, `pdfcer-fonts`, `pdfcer-annot` and `pdfcer-geom`; an edit
//! session is never needed to read. `pdfcer-core` re-exports [`forms`] at its
//! old path.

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

pub mod fdf;
pub mod field_display;
pub mod form_script;
pub mod formcsv;
pub mod forms;
#[cfg(test)]
mod test_support;
