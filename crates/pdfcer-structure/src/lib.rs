//! Document-structure readers for pdfcer.
//!
//! [`structure`] inspects the object graph and file layout; `struct_page`
//! resolves a structure destination to its page (ISO 32000-2 §12.3.2.3).
//! Depends on `pdfcer-model` only; `pdfcer-core` re-exports [`structure`] at
//! its old path.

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

#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub mod export;
pub mod struct_page;
pub mod structure;
pub mod table_detect;
