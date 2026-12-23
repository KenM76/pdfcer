//! `AnnotEditError` → [`EditError`], variant for variant: the annotation verb
//! bodies in `pdfcer_annot::verbs` refuse with the twin, and the public
//! surface reports the original.

use crate::EditError;
use pdfcer_annot::verbs::AnnotEditError as A;

impl From<A> for EditError {
    fn from(e: A) -> Self {
        match e {
            A::DocumentEncrypted => Self::DocumentEncrypted,
            A::ObjectNumbersExhausted => Self::ObjectNumbersExhausted,
            A::PageTree(e) => Self::PageTree(e),
            A::PageOutOfRange { index, count } => Self::PageOutOfRange { index, count },
            A::NotADictionary { id, key } => Self::NotADictionary { id, key },
            A::CertificationForbidsChange { permission } => {
                Self::CertificationForbidsChange { permission }
            }
            A::ObjectCreationWouldExposeHiddenObjects { count } => {
                Self::ObjectCreationWouldExposeHiddenObjects { count }
            }
            A::AnnotationNotFound { id } => Self::AnnotationNotFound { id },
            A::AnnotationLocked { id, subtype } => Self::AnnotationLocked { id, subtype },
            A::AnnotationMoveWrongVerb {
                subtype,
                use_instead,
                why,
            } => Self::AnnotationMoveWrongVerb {
                subtype,
                use_instead,
                why,
            },
            A::AnnotationRectMissing { subtype } => Self::AnnotationRectMissing { subtype },
            A::AnnotationRotationUnreadable { subtype, why } => {
                Self::AnnotationRotationUnreadable { subtype, why }
            }
            A::ResizeFactorInvalid { axis, value } => Self::ResizeFactorInvalid { axis, value },
            A::LayerNotFound { id } => Self::LayerNotFound { id },
            A::ObjectInPageTree { name, object } => Self::FieldObjectIsInPageTree { name, object },
            A::AnnotsNotAnArray { page } => Self::AnnotsNotAnArray { page },
            A::AnnotsDuplicateReference { page_index, id } => {
                Self::AnnotsDuplicateReference { page_index, id }
            }
            A::TrapNetMustStayLast { page_index, id } => {
                Self::TrapNetMustStayLast { page_index, id }
            }
            A::AnnotsNotAPermutation {
                page_index,
                expected,
                listed,
                missing,
                unknown,
                repeated,
            } => Self::AnnotsNotAPermutation {
                page_index,
                expected,
                listed,
                missing,
                unknown,
                repeated,
            },
            A::AnnotStatesMismatch {
                page_index,
                expected,
                got,
            } => Self::AnnotStatesMismatch {
                page_index,
                expected,
                got,
            },
            A::AppearanceHasStates { id } => Self::AppearanceHasStates { id },
            A::AnnotationNotFlattenable { id, reason } => {
                Self::AnnotationNotFlattenable { id, reason }
            }
        }
    }
}
