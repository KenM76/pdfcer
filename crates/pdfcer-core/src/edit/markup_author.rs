//! `EditSession`'s side of markup authoring: the host the verbs in
//! `pdfcer_forms::verbs::markup_author` run over, and the thin methods that
//! forward to them.

use pdfcer_forms::verbs::markup_author::{
    self as ma, FreeTextRebake, MarkupAuthorFault, MarkupAuthorHost,
};

use super::*;

impl MarkupAuthorHost for EditSession {
    fn quad_point_order(&self) -> QuadPointOrder {
        self.quad_point_order
    }

    fn is_ce_dimension(&self, annot_id: ObjId, dict: &Dict) -> bool {
        markup_style::is_ce_dimension(&self.core, annot_id, dict)
    }

    fn belongs_to_dimension_verb(
        &self,
        annot_id: ObjId,
        target: &pdfcer_annot::annot::Annotation,
    ) -> bool {
        matches!(
            crate::edit::authoring::delegated_route_for(self, annot_id, target),
            Some(AnnotationDeletionRoute::Dimension)
        )
    }

    fn rebake_free_text(
        &mut self,
        annot_id: ObjId,
        before: &Dict,
        after: &Dict,
        new_text: &str,
    ) -> Option<FreeTextRebake> {
        let regen = crate::edit::authoring::rebake_free_text_appearance(
            self, annot_id, before, after, new_text,
        )?;
        Some(FreeTextRebake {
            updated: regen.updated,
            ap_id: regen.ap_id,
            ap_stream: regen.ap_stream,
        })
    }
}

impl EditSession {}

/// [`ma::validate_geometry`] in `EditError` terms.
pub(super) fn validate_geometry(spec: &MarkupSpec) -> Result<(), EditError> {
    ma::validate_geometry(spec).map_err(|e: MarkupAuthorFault| EditError::from(e))
}
