//! Preflight: the checks, profiles and reports live in `pdfcer-preflight`
//! and are re-exported here; PDF/A conversion stays because it plans font
//! embedding, which is core's.

mod pdfa_conversion;

pub use pdfa_conversion::{PdfaConversion, PdfaConversionReport, PdfaEngines, RemovedAction};
pub use pdfcer_preflight::*;
