//! OCR add-on folders: the `pdfcer-model.txt` manifest ([`addon_manifest`])
//! and discovery plus verification of the folders that carry one
//! ([`addons`]). Re-exported by `pdfcer-core` as `ocr::addon_manifest` and
//! `ocr::addons`; no engine code, so a shell can list add-ons without it.

#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    clippy::arithmetic_side_effects
)]

pub mod addon_manifest;

#[cfg(not(target_arch = "wasm32"))]
pub mod addons;

#[cfg(not(target_arch = "wasm32"))]
pub mod plain_open;

#[cfg(not(target_arch = "wasm32"))]
mod held;
