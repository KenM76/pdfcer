//! The session-error to `FormatError` mapping the form-text verbs use.

use super::EditError;
use crate::text_edit::FormatError as FmtError;

/// The `FormatError` a text verb reports for a session-level refusal.
pub(super) fn to_format_error(e: EditError) -> FmtError {
    match e {
        EditError::PageOutOfRange { index, .. } => FmtError::PageIndex(index),
        EditError::DocumentEncrypted => FmtError::Encrypted,
        EditError::VectorEditContent(c) => FmtError::Content(c),
        EditError::PageTree(t) => FmtError::PageTree(t),
        EditError::VectorEdit(v) => FmtError::TextRun(v),
        EditError::FormLeafOutOfRange { index, count } => {
            FmtError::FormLeafOutOfRange { index, count }
        }
        other => FmtError::Unsupported(other.to_string()),
    }
}

/// [`to_format_error`] over the shared verbs' refusal type.
pub(super) fn map_refusal(e: pdfcer_vector::verbs::ObjectEditError) -> FmtError {
    to_format_error(EditError::from(e))
}
