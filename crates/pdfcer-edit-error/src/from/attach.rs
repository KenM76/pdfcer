//! `AttachEditError` and `LayerEditError` → [`EditError`], variant for variant:
//! the verb bodies in `pdfcer_attach::verbs` and `pdfcer_layers::verbs` refuse
//! with the twin, and the public surface reports the original.

use crate::EditError;
use pdfcer_attach::verbs::AttachEditError as A;
use pdfcer_layers::LayerEditError as L;

impl From<A> for EditError {
    fn from(e: A) -> Self {
        match e {
            A::DocumentEncrypted => Self::DocumentEncrypted,
            A::ObjectNumbersExhausted => Self::ObjectNumbersExhausted,
            A::PageTree(e) => Self::PageTree(e),
            A::NotADictionary { id, key } => Self::NotADictionary { id, key },
            A::CertificationForbidsChange { permission } => {
                Self::CertificationForbidsChange { permission }
            }
            A::ObjectCreationWouldExposeHiddenObjects { count } => {
                Self::ObjectCreationWouldExposeHiddenObjects { count }
            }
            A::AttachmentTreeUnsupported => Self::AttachmentTreeUnsupported,
            A::AttachmentNotFound => Self::AttachmentNotFound,
            A::FieldObjectIsInPageTree { name, object } => {
                Self::FieldObjectIsInPageTree { name, object }
            }
            A::AttachmentKey(refusal) => Self::AttachmentKey(refusal),
        }
    }
}

impl From<L> for EditError {
    fn from(e: L) -> Self {
        match e {
            L::DocumentEncrypted => Self::DocumentEncrypted,
            L::ObjectNumbersExhausted => Self::ObjectNumbersExhausted,
            L::PageTree(e) => Self::PageTree(e),
            L::NotADictionary { id, key } => Self::NotADictionary { id, key },
            L::CertificationForbidsChange { permission } => {
                Self::CertificationForbidsChange { permission }
            }
            L::LayerInMembership { layer, ocmd } => Self::LayerInMembership { layer, ocmd },
            L::LayerHasWidget { layer, annot } => Self::LayerHasWidget { layer, annot },
            L::LayerContentNotRewritable { stream, reason } => {
                Self::LayerContentNotRewritable { stream, reason }
            }
            L::LayerNotFound { id } => Self::LayerNotFound { id },
            L::EmptyLayerName => Self::EmptyLayerName,
            L::LayerOrderPathNotFound { path } => Self::LayerOrderPathNotFound { path },
            L::NotALayerFolder { path } => Self::NotALayerFolder { path },
            L::LayerOrderInexpressible => Self::LayerOrderInexpressible,
            L::LayerOrderNotEditable { reason } => Self::LayerOrderNotEditable { reason },
            L::LayerDataNotEditable { entry, reason } => {
                Self::LayerDataNotEditable { entry, reason }
            }
            L::HiddenLayersNeedPolicy { layers } => Self::HiddenLayersNeedPolicy { layers },
        }
    }
}
