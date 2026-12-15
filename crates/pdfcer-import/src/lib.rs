//! Content import for pdfcer (decision 230): the `/DCTDecode` encoder
//! ([`jpeg_write`]), raster images ([`image_import`]), EMF ([`emf_import`])
//! and, behind the `svg` feature, SVG (`svg_import`). Each importer turns
//! file bytes into PDF objects as a pure value; placing them on a page is
//! `pdfcer-core`'s edit session, which re-exports each module at its old
//! path. Depends on the model, codec and font crates only.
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

pub mod emf_import;
pub mod image_author;
pub mod image_import;
pub mod jpeg_write;
#[cfg(feature = "svg")]
pub mod svg_import;
