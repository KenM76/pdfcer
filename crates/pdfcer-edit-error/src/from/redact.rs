//! `MarkError` → [`EditError`], variant for variant: the mark verb bodies in
//! `pdfcer_redact::verbs` refuse with the twin, and the public surface
//! reports the original.

use crate::EditError;
use pdfcer_redact::verbs::MarkError as M;

impl From<M> for EditError {
    fn from(e: M) -> Self {
        match e {
            M::Annot(e) => e.into(),
            M::EmptyGeometry => Self::EmptyGeometry,
            M::NotARedactionMark { id } => Self::NotARedactionMark { id },
        }
    }
}

impl From<pdfcer_text_edit::verbs::redact_mark::RedactMarkError> for EditError {
    fn from(e: pdfcer_text_edit::verbs::redact_mark::RedactMarkError) -> Self {
        use pdfcer_text_edit::verbs::redact_mark::RedactMarkError as R;
        match e {
            R::Annot(e) => e.into(),
            R::Scan(e) => e.into(),
            R::Mark(e) => e.into(),
        }
    }
}
