//! The edit-session base of pdfcer (decision 230): what every feature crate
//! shares about an edit. Today that is [`kind`], the labels the command log
//! records; `pdfcer-core` re-exports them from `pdfcer_core::edit`.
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
pub mod checkpoint;
pub mod history;
pub mod history_codec;
pub mod history_kind;
pub mod kind;
pub mod save;
pub mod session;
pub mod signature_status;
