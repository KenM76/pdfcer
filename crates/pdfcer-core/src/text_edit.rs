//! The editable text model, its planners and the one-shot text saves.
//! Implemented in `pdfcer-text-edit` and re-exported here, plus
//! [`set_format`], whose decoration branch runs an
//! [`EditSession`](crate::edit::EditSession).

pub use crate::edit::set_format;
pub use pdfcer_text_edit::*;
