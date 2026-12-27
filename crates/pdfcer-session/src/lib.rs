//! The edit-session base of pdfcer (decision 230): what every feature crate
//! shares about an edit — the overlay ([`session`]), the command log
//! ([`history`], [`kind`], [`history_codec`]), commit/undo/redo ([`apply`],
//! [`fold`]),
//! [`checkpoint`], the save-time diff ([`save`]) and the signature census
//! ([`signature_status`]). Depends on `pdfcer-model` only; `pdfcer-core`'s
//! `EditSession` wraps it and re-exports its types at their old paths.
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

pub mod apply;
pub mod batch;
#[doc(hidden)]
pub mod carry;
pub mod checkpoint;
pub mod clip;
pub mod fold;
pub mod history;
pub mod history_codec;
pub mod history_kind;
pub mod history_transfer;
pub mod import_editable;
pub mod kind;
pub mod materialize;
pub mod page_overlay;
pub mod pending;
pub mod save;
pub mod session;
pub mod signature_status;
