//! Content import for pdfcer (decision 230): the `/DCTDecode` encoder
//! ([`jpeg_write`]), raster images ([`image_import`]), EMF ([`emf_import`])
//! and, behind the `svg` feature, SVG (`svg_import`). Each importer turns
//! file bytes into PDF objects as a pure value; [`verbs`] places them on a
//! page over a session host, and `pdfcer-core` re-exports each module at its
//! old path. Depends on the model, session, codec and font crates only.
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
#[doc(hidden)]
pub mod verbs;

// The outcomes of the import handle's placement verbs: `verbs` is host
// plumbing and hidden, so these root paths are their documented home.
pub use verbs::place_artwork::{PlacedPageContent, StampedPage};
pub use verbs::place_emf::PlacedEmf;
#[cfg(feature = "svg")]
pub use verbs::place_svg::PlacedSvg;
