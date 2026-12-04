//! Content decomposition for pdfcer.
//!
//! [`decompose`] reads a content stream into path, image and text objects;
//! [`stroke`] holds the dash pattern and stroke-scale measures those objects
//! carry. Depends on `pdfcer-model` and the foundation crates only;
//! `pdfcer-core` re-exports both under `pdfcer_core::vector`.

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

pub mod decompose;
pub mod lines;
pub mod stroke;
#[doc(hidden)] // workspace-internal: used by pdfcer-core's vector module, not API
pub mod text_inherited;
