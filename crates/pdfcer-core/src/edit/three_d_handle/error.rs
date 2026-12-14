//! `ThreeDEditError` → [`EditError`], variant for variant: the 3D verb bodies
//! in `pdfcer_threed::verbs` refuse with the twin, and the public surface
//! reports the original.

use crate::edit::EditError;
use pdfcer_threed::verbs::ThreeDEditError as T;

impl From<T> for EditError {
    fn from(e: T) -> Self {
        match e {
            T::Annot(e) => e.into(),
            T::ThreeD(e) => Self::ThreeD(e),
        }
    }
}
