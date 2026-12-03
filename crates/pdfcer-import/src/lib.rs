//! Content import for pdfcer (decision 230): the `/DCTDecode` encoder
//! ([`jpeg_write`]) and, as the X161 split proceeds, the raster, EMF and
//! SVG importers. Depends on the model and codec crates, never on an edit
//! session; `pdfcer-core` re-exports each module at its old path.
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
pub mod image_import;
pub mod jpeg_write;
#[cfg(feature = "svg")]
pub mod svg_import;
