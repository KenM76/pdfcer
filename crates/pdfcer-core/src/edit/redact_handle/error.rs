//! `MarkError` → [`EditError`], variant for variant: the mark verb bodies in
//! `pdfcer_redact::verbs` refuse with the twin, and the public surface
//! reports the original.

use crate::edit::EditError;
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
