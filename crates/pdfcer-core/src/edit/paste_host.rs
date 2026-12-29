//! The session's side of [`pdfcer_vector::verbs::paste`]: the ce-dimension
//! steps of a paste, which need the dimension model, and the error mapping.

use super::{EditError, EditSession};
use pdfcer_annot::options::QuadPointOrder;
use pdfcer_vector::verbs::paste::{PasteHost, PastedAnchors};

impl PasteHost for EditSession {
    type Refusal = EditError;

    fn quad_point_order(&self) -> QuadPointOrder {
        self.quad_point_order
    }

    fn paste_clip_dimension(
        &mut self,
        page_index: usize,
        annotation: &pdfcer_vector::ClipAnnotation,
        at: pdfcer_vector::Matrix,
        disclosures: &mut Vec<String>,
        pasted_ids: &mut std::collections::BTreeMap<
            pdfcer_dimension::DimensionId,
            pdfcer_dimension::DimensionId,
        >,
        anchored: &mut PastedAnchors,
    ) -> Result<(), EditError> {
        pdfcer_vector::verbs::paste_dimension::paste_clip_dimension(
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
            pdfcer_dimension::DimensionId,
            pdfcer_dimension::DimensionId,
        >,
        anchored: &PastedAnchors,
        disclosures: &mut Vec<String>,
    ) -> Result<Vec<pdfcer_dimension::Resolved>, EditError> {
        crate::edit::dimension_anchor_paste::attach_pasted_anchors(
            self,
            pasted,
            anchored,
            disclosures,
        )
    }
}
