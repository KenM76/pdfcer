//! `SignEditError` → [`EditError`], variant for variant: the signature verb
//! bodies in `pdfcer_sign::verbs` refuse with the twin, and the public
//! surface reports the original.

use crate::EditError;
use pdfcer_sign::sign::apply::SignApplyError;
use pdfcer_sign::verbs::{SignEditError as S, SignVerbError};

impl From<S> for EditError {
    fn from(e: S) -> Self {
        match e {
            S::NotADictionary { id, key } => Self::NotADictionary { id, key },
            S::ObjectNumbersExhausted => Self::ObjectNumbersExhausted,
            S::PageTree(e) => Self::PageTree(e),
            S::DocumentEncrypted => Self::DocumentEncrypted,
            S::ObjectCreationWouldExposeHiddenObjects { count } => {
                Self::ObjectCreationWouldExposeHiddenObjects { count }
            }
            S::NoSignatureToValidate => Self::NoSignatureToValidate,
            S::DssUnderNoChangesCertification => Self::DssUnderNoChangesCertification,
            S::ValidationMaterialUnreadable {
                kind,
                index,
                reason,
            } => Self::ValidationMaterialUnreadable {
                kind,
                index,
                reason,
            },
            S::FieldAuthoring(e) => Self::FieldAuthoring(e),
            S::Annot(e) => e.into(),
        }
    }
}

/// A signing verb's refusal as the public [`SignApplyError`]: a session-level
/// refusal is the [`EditError`] boxed in `SignApplyError::Edit`.
pub fn apply_error(e: SignVerbError) -> SignApplyError {
    match e {
        SignVerbError::Apply(a) => a,
        SignVerbError::Edit(e) => EditError::from(e).into(),
    }
}

/// Lets `?` carry an edit-layer error out of a sign verb; the variant boxes
/// it because `SignApplyError` lives below the edit session (pdfcer-sign).
impl From<EditError> for pdfcer_sign::sign::apply::SignApplyError {
    fn from(e: EditError) -> Self {
        Self::Edit(Box::new(e))
    }
}
