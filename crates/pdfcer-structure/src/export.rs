//! Word (`.docx`), Excel (`.xlsx`) and OpenDocument (`.ods`) writers over
//! pdfcer's recovered layout and detected tables. Write paths out to a
//! foreign format: the round-trip invariant (`ARCHITECTURE.md` §5) has no
//! meaning here. Re-exported unchanged as `pdfcer_core::export`.

// Moved from pdfcer-core unchanged (decision 230); its arithmetic predates
// the lint and is baselined debt in tools/panic-allows-baseline.txt.
#![allow(clippy::arithmetic_side_effects)]

pub mod docx;
pub mod dxf;
pub mod ods;
mod ooxml_zip;
pub mod xlsx;

pub use ooxml_zip::PackageError;
