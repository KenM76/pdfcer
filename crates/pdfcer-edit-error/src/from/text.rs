//! `SpliceError` → [`EditError`], variant for variant: the content-splice
//! body in `pdfcer_text_edit::verbs::splice` refuses with the twin, and the
//! public surface reports the original.

use crate::EditError;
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

impl From<pdfcer_text_edit::scan::TextScanFault> for EditError {
    fn from(e: pdfcer_text_edit::scan::TextScanFault) -> Self {
        match e {
            pdfcer_text_edit::scan::TextScanFault::TextExtraction(m) => {
                EditError::TextExtraction(m)
            }
        }
    }
}

/// `e` carried into a text-editing error, classified `NotFound` when it names
/// an unregistered layer and `Other` otherwise.
pub fn session_error(e: EditError) -> pdfcer_text_edit::SessionError {
    use pdfcer_text_edit::RefusalKind;
    let kind = if matches!(e, EditError::LayerNotFound { .. }) {
        RefusalKind::NotFound
    } else {
        RefusalKind::Other
    };
    pdfcer_text_edit::SessionError::new(e, kind)
}

impl From<EditError> for pdfcer_text_edit::PlaceTextError {
    fn from(e: EditError) -> Self {
        Self::Insert(session_error(e))
    }
}
