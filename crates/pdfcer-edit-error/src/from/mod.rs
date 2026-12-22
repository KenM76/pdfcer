//! `From<feature-crate error> for EditError`, one module per feature.

mod annot;
mod attach;
mod dimension;
mod form;
mod markup_author;
mod misc;
mod object;
mod outline;
mod page;
mod redact;
#[cfg(feature = "signing")]
mod sign;
#[cfg(feature = "signing")]
pub use sign::apply_error;
mod text;
pub use text::session_error;
mod three_d;
