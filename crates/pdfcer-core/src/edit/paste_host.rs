//! The session's side of [`pdfcer_vector::verbs::paste`]: the ce-dimension
//! steps of a paste, which need the dimension model, and the error mapping.

use super::{EditError, EditSession};
use pdfcer_annot::options::QuadPointOrder;
use pdfcer_vector::verbs::paste::{PasteError, PasteHost, PastedAnchors};

impl From<PasteError<EditError>> for EditError {
    fn from(e: PasteError<EditError>) -> Self {
        match e {
            PasteError::Object(e) => e.into(),
            PasteError::Annot(e) => e.into(),
            PasteError::Host(e) => e,
        }
    }
}

impl PasteHost for EditSession {
    type Refusal = EditError;

    fn quad_point_order(&self) -> QuadPointOrder {
        self.quad_point_order
    }

    fn paste_clip_dimension(
        &mut self,
        page_index: usize,
        annotation: &crate::vector::ClipAnnotation,
        at: crate::vector::Matrix,
        disclosures: &mut Vec<String>,
        pasted_ids: &mut std::collections::BTreeMap<
            crate::dimension::DimensionId,
            crate::dimension::DimensionId,
        >,
        anchored: &mut PastedAnchors,
    ) -> Result<(), EditError> {
        EditSession::paste_clip_dimension(
            self,
            page_index,
            annotation,
            at,
            disclosures,
            pasted_ids,
            anchored,
        )
    }

    fn attach_pasted_anchors(
        &mut self,
        pasted: &std::collections::BTreeMap<
            crate::dimension::DimensionId,
            crate::dimension::DimensionId,
        >,
        anchored: &PastedAnchors,
        disclosures: &mut Vec<String>,
    ) -> Result<Vec<crate::dimension::Resolved>, EditError> {
        EditSession::attach_pasted_anchors(self, pasted, anchored, disclosures)
    }
}
