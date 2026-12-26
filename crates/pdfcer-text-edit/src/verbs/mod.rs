//! Text-edit verb bodies over the session base (decision 230).
//!
//! Workspace-internal: `pdfcer_core::edit::TextEdits` and `TextEditsMut` are
//! the public surface (aliases of the generic handles in [`handle`]). A
//! verb takes the [`SessionCore`](pdfcer_session::session::SessionCore) (read
//! only) or any [`SessionHost`](pdfcer_session::apply::SessionHost), so the
//! wrapper's commit hooks run exactly as when the body lived in core.

pub mod add;
pub mod block;
pub mod content_mark;
pub mod decoration_refresh;
pub mod fontwrites;
pub mod format;
pub mod format_batch;
pub mod handle;
pub mod host;
pub mod preview;
pub mod redact_handle;
pub mod redact_mark;
pub mod replace;
pub mod run_format;
pub mod splice;
