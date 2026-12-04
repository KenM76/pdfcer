//! The signature reader for pdfcer (ISO 32000-1 §12.8).
//!
//! [`signature`] lists signatures and classifies what each covers;
//! [`signature_verify`] checks the CMS, chain and revocation evidence.
//! Depends on `pdfcer-model`, `pdfcer-pkix`, `pdfcer-fonts`, `pdfcer-forms`
//! and `pdfcer-session`; `pdfcer-core` re-exports both modules at their old
//! paths.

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

pub mod signature;
pub mod signature_verify;
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub mod tst_info;
