//! PDF/A conversion: the options, engines and report of converting a
//! document to a PDF/A level, and the run over a [`PdfaHost`].
//!
//! `pdfcer-core`'s edit session re-exports these at their old
//! `pdfcer_core::preflight` paths.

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

mod conversion;
mod convert;
mod handle;
mod steps;

pub use conversion::{PdfaConversion, PdfaConversionReport, PdfaEngines, RemovedAction};
pub use convert::{PdfaHost, convert_to_pdfa_using};
pub use handle::PdfaMut;
pub use steps::PageAnnotation;
