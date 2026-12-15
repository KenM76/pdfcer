//! Font embedding and unembedding plans.
//!
//! [`font_embed_missing`] plans embedding a supplied program for each font a
//! document references but does not carry; [`font_unembed`] plans removing
//! embedded programs. Both read a [`DocumentView`](pdfcer_model::view::DocumentView)
//! and the [`pdfcer_fonts::fontinfo`] inventory and change nothing:
//! `pdfcer-core`'s edit session executes a plan through its command log, and
//! re-exports both modules under their old `pdfcer_core::` paths.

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

pub mod font_embed_missing;
pub mod font_unembed;
#[doc(hidden)]
pub mod verbs;
