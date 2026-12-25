//! # pdfcer-core — the GUI-agnostic PDF engine's editing layer
//!
//! The editing layer ([`edit::EditSession`] and every verb behind it) lives
//! here, in the `pub mod` facades below. The layers under it are separate
//! crates a consumer names directly (`pdfcer_model::page_tree`,
//! `pdfcer_forms::annot_author`, `pdfcer_redact`, ...); this crate does not
//! re-export them (`docs/ARCHITECTURE.md` §3).
//!
//! Items marked `#[doc(hidden)]` with a "workspace-internal" comment are
//! `pub` only so a sibling crate can call them. They are not API.
//!
//! ## Load-bearing invariants
//!
//! No GUI/windowing dependency (egui, eframe, winit, wgpu) and no network
//! client, in this crate or any it depends on; every one builds for
//! `wasm32-unknown-unknown`. CI checks `cargo tree` and the wasm32 build.

// Panic-free library policy (docs/decisions/001-oxidize-pdf-adopt-vs-build.md
// §6.1 item 5, serving docs/ARCHITECTURE.md §10's adversarial-input posture):
// pdfcer-core parses untrusted input, so a panic reachable from library code is
// a denial-of-service bug, not a style issue. `unwrap`/`expect`/`panic!` and
// unchecked indexing/slicing are DENIED crate-wide; fallible paths must return
// `Result` and bounds-dependent accesses must use `.get(..)`-style checked
// forms. Tests are exempt (a panicking test is just a failing test) via an
// `#[allow]` on each `tests` module.
#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented
)]

/// Build provenance — what this binary is and when it was made
/// (`Pass 101.0`; see the module's own docs for the `icccer` question).
pub mod build;
// The timestamp formatter this crate's build script `include!`s; not API.
pub mod compare;
pub mod deskew;
pub mod edit;
mod encryption_gate;
pub mod export;
pub mod formclip;
#[cfg(test)]
use pdfcer_import::jpeg_write;
pub mod layers;
pub mod optimize;
pub mod pageops;
pub mod preflight;
pub mod prepress;
/// Acrobat-compatible stamp collection files -- one file per category,
/// one page per stamp, names in the catalog's `/Names` -> `/Pages` tree.
pub mod stamp_file;
#[cfg(test)]
mod test_pdf;
pub mod text_edit;
pub mod vector;
pub mod xcut;
