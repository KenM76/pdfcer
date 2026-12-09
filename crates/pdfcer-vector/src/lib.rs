//! Content decomposition for pdfcer.
//!
//! [`decompose`] reads a content stream into path, image and text objects;
//! [`stroke`] holds the dash pattern and stroke-scale measures those objects
//! carry; [`hand_sig`] finds the hand-signature marks a page paints.
//! Depends on `pdfcer-model` and the foundation crates only;
//! `pdfcer-core` re-exports `decompose` and `stroke` under
//! `pdfcer_core::vector`, and `hand_sig` as `pdfcer_core::hand_sig`.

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
pub mod hand_sig;
pub use pdfcer_geom::lines;
pub mod stroke;
#[doc(hidden)] // workspace-internal: used by pdfcer-core's vector module, not API
pub mod text_inherited;
