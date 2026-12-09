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

pub mod annot_author;
#[doc(hidden)]
pub mod dr_fonts;
pub mod fdf;
pub mod field_action;
pub mod field_display;
pub mod form_script;
pub mod formclip;
pub mod formcsv;
pub mod forms;
pub mod forms_author;
pub mod richtext;
#[cfg(any(test, feature = "test-support"))]
#[doc(hidden)] // fixture builder for this crate's and pdfcer-xfa's tests
pub mod test_support;
/// Workspace-internal form verb bodies; the public surface is `pdfcer_core::edit::FormsMut`.
#[doc(hidden)]
pub mod verbs;
pub mod widget_draw;
