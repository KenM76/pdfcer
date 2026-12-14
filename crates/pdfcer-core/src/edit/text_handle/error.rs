//! `SpliceError` → [`EditError`], variant for variant: the content-splice
//! body in `pdfcer_text_edit::verbs::splice` refuses with the twin, and the
//! public surface reports the original.

use crate::edit::EditError;
use pdfcer_text_edit::verbs::splice::SpliceError as S;

impl From<S> for EditError {
    fn from(e: S) -> Self {
        match e {
            S::PageTree(e) => EditError::PageTree(e),
            S::ObjectNumbersExhausted => EditError::ObjectNumbersExhausted,
            S::NotADictionary { id, key } => EditError::NotADictionary { id, key },
        }
    }
}
