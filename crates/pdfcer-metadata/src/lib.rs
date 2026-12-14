//! Document metadata for pdfcer: `/Info` editing (ISO 32000-1 §14.3.3) and
//! the XMP packet rewrite (§14.3.2) that keeps `/Metadata` in step with it.
//!
//! The value types live in [`info`], the packet rewriter in [`xmp_rewrite`],
//! and the session verb bodies in [`verbs`]. `pdfcer-core` re-exports the
//! types at `pdfcer_core::edit` and keeps the `EditSession` methods as
//! one-line delegators.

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

pub mod info;
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub mod verbs;
pub mod xmp_rewrite;

pub use info::{
    AltLanguages, AuthorItems, InfoEditOutcome, InfoEntry, InfoKeyProblem, InfoText, InfoValue,
    ReservedInfoKey, SignedPacket, XmpMirror, XmpSkip, XmpSync, XmpSyncOptions,
};
