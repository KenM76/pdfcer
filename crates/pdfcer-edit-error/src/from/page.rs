//! `PageEditError` → [`EditError`], variant for variant: the page verb
//! bodies in `pdfcer_pageops::verbs` refuse with the twin, and the public
//! surface reports the original.

use crate::EditError;
use pdfcer_pageops::verbs::PageEditError as P;

impl From<P> for EditError {
    fn from(e: P) -> Self {
        match e {
            P::DocumentEncrypted => Self::DocumentEncrypted,
            P::ObjectNumbersExhausted => Self::ObjectNumbersExhausted,
            P::PageTree(e) => Self::PageTree(e),
            P::PageOutOfRange { index, count } => Self::PageOutOfRange { index, count },
            P::NotADictionary { id, key } => Self::NotADictionary { id, key },
            P::CertificationForbidsChange { permission } => {
                Self::CertificationForbidsChange { permission }
            }
            P::RotationNotMultipleOf90 { degrees } => Self::RotationNotMultipleOf90 { degrees },
            P::MediaBoxDegenerate { w, h } => Self::MediaBoxDegenerate { w, h },
            P::CropBoxEmpty { page_index } => Self::CropBoxEmpty { page_index },
            P::PageBoxEmpty { page_index, target } => Self::PageBoxEmpty { page_index, target },
            P::PageBoxRepeated { page_index, target } => {
                Self::PageBoxRepeated { page_index, target }
            }
            P::InvertedPageRange { first, last } => Self::InvertedPageRange { first, last },
            P::NotAPermutation { expected, got } => Self::NotAPermutation { expected, got },
            P::WouldRemoveEveryPage { removing, total } => {
                Self::WouldRemoveEveryPage { removing, total }
            }
            P::SeparationSplit(e) => Self::SeparationSplit(e),
            P::AnnotsNotAnArray { page } => Self::AnnotsNotAnArray { page },
            P::TabsValueUndefined { value } => Self::TabsValueUndefined { value },
            P::TabsNeedPdf20 {
                page,
                value,
                version,
            } => Self::TabsNeedPdf20 {
                page,
                value,
                version,
            },
            P::TabsBreakPdfUa {
                page,
                value,
                part,
                permitted,
            } => Self::TabsBreakPdfUa {
                page,
                value,
                part,
                permitted,
            },
            P::ScaleRefusedCeDimensions { page_index, count } => {
                Self::ScaleRefusedCeDimensions { page_index, count }
            }
            P::ScaleRefused(e) => Self::ScaleRefused(e),
            P::Outline(e) => Self::from(e),
            P::ObjectCreationWouldExposeHiddenObjects { count } => {
                Self::ObjectCreationWouldExposeHiddenObjects { count }
            }
            P::Bates(e) => Self::Bates(e),
            P::RunningText(e) => Self::RunningText(e),
            P::PrinterMarks(e) => Self::PrinterMarks(e),
            P::PageOp(e) => Self::PageOp(e),
            P::ClipUnreadable(message) => Self::Clip(pdfcer_vector::ClipError::Content(message)),
        }
    }
}
