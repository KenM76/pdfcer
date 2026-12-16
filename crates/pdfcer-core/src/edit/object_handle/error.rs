//! `ObjectEditError` → [`EditError`], variant for variant: the object verb
//! bodies in `pdfcer_vector::verbs` refuse with the twin, and the public
//! surface reports the original.

use crate::edit::EditError;
use pdfcer_vector::verbs::ObjectEditError as O;

impl From<O> for EditError {
    fn from(e: O) -> Self {
        match e {
            O::DocumentEncrypted => EditError::DocumentEncrypted,
            O::CertificationForbidsChange { permission } => {
                EditError::CertificationForbidsChange { permission }
            }
            O::PageTree(e) => EditError::PageTree(e),
            O::PageOutOfRange { index, count } => EditError::PageOutOfRange { index, count },
            O::VectorEditNoContents { page_index } => {
                EditError::VectorEditNoContents { page_index }
            }
            O::VectorEditContent(e) => EditError::VectorEditContent(e),
            O::VectorEdit(e) => EditError::VectorEdit(e),
            O::Clip(e) => EditError::Clip(e),
            O::FormLeafOutOfRange { index, count } => {
                EditError::FormLeafOutOfRange { index, count }
            }
            O::FormLeafSelectionSpansForms { first, other } => {
                EditError::FormLeafSelectionSpansForms { first, other }
            }
            O::NotADictionary { id, key } => EditError::NotADictionary { id, key },
            O::Group(e) => EditError::Group(e),
            O::FormInheritsResources { form } => EditError::FormInheritsResources { form },
            O::ObjectNumbersExhausted => EditError::ObjectNumbersExhausted,
            O::ObjectCreationWouldExposeHiddenObjects { count } => {
                EditError::ObjectCreationWouldExposeHiddenObjects { count }
            }
            O::FormNotOnPage { form, page_index } => EditError::FormNotOnPage { form, page_index },
            O::FormNestedInAnotherForm { form } => EditError::FormNestedInAnotherForm { form },
            O::LayerNotFound { id } => EditError::LayerNotFound { id },
            O::LayerContentNotRewritable { stream, reason } => {
                EditError::LayerContentNotRewritable { stream, reason }
            }
        }
    }
}

impl From<pdfcer_vector::verbs::paste_annot::PasteAnnotError> for EditError {
    fn from(e: pdfcer_vector::verbs::paste_annot::PasteAnnotError) -> Self {
        use pdfcer_vector::verbs::paste_annot::PasteAnnotError as P;
        match e {
            P::Object(e) => e.into(),
            P::Annot(e) => e.into(),
        }
    }
}
