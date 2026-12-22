//! `MarkupAuthorFault` → [`EditError`], variant for variant: the markup
//! authoring verbs in `pdfcer_forms::verbs::markup_author` refuse with the
//! twin, and the public surface reports the original.

use crate::EditError;
use pdfcer_forms::verbs::markup_author::MarkupAuthorFault as M;

impl From<M> for EditError {
    fn from(e: M) -> Self {
        match e {
            M::Annot(e) => Self::from(e),
            M::PageTree(e) => Self::PageTree(e),
            M::Date(e) => Self::from(e),
            M::VarText(e) => Self::from(e),
            M::BorderEffectIntensityOutOfRange { given } => {
                Self::BorderEffectIntensityOutOfRange { given }
            }
            M::EmptyGeometry => Self::EmptyGeometry,
            M::TooFewVertices {
                subtype,
                needed,
                given,
            } => Self::TooFewVertices {
                subtype,
                needed,
                given,
            },
            M::FreeTextNoteConflictsWithText {
                spec_text,
                note_text,
            } => Self::FreeTextNoteConflictsWithText {
                spec_text,
                note_text,
            },
            M::AnnotationIsCeDimension { id } => Self::AnnotationIsCeDimension { id },
            M::AnnotationContentsLocked { id, subtype } => {
                Self::AnnotationContentsLocked { id, subtype }
            }
        }
    }
}

impl From<pdfcer_forms::verbs::annot_delete_guard::AnnotDeleteFault> for EditError {
    fn from(e: pdfcer_forms::verbs::annot_delete_guard::AnnotDeleteFault) -> Self {
        use pdfcer_forms::verbs::annot_delete_guard::AnnotDeleteFault as D;
        match e {
            D::Annot(e) => Self::from(e),
            D::ObjectIsStructural { id, what } => Self::AnnotationObjectIsStructural { id, what },
            D::IsTrapNet { id } => Self::AnnotationIsTrapNet { id },
            D::IsWidget { id, name } => Self::AnnotationIsWidget { id, name },
        }
    }
}
