//! `AttachEditError` → [`EditError`], variant for variant: the attachment verb
//! bodies in `pdfcer_attach::verbs` refuse with the twin, and the public
//! surface reports the original.

use crate::edit::EditError;
use pdfcer_attach::verbs::AttachEditError as A;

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
            A::LayerInMembership { layer, ocmd } => Self::LayerInMembership { layer, ocmd },
            A::LayerHasWidget { layer, annot } => Self::LayerHasWidget { layer, annot },
            A::LayerContentNotRewritable { stream, reason } => {
                Self::LayerContentNotRewritable { stream, reason }
            }
            A::LayerNotFound { id } => Self::LayerNotFound { id },
            A::EmptyLayerName => Self::EmptyLayerName,
            A::LayerOrderPathNotFound { path } => Self::LayerOrderPathNotFound { path },
            A::NotALayerFolder { path } => Self::NotALayerFolder { path },
            A::LayerOrderInexpressible => Self::LayerOrderInexpressible,
            A::LayerOrderNotEditable { reason } => Self::LayerOrderNotEditable { reason },
            A::HiddenLayersNeedPolicy { layers } => Self::HiddenLayersNeedPolicy { layers },
        }
    }
}
