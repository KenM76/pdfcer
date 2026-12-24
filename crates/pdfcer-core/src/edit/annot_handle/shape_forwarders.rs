//! Deprecated `EditSession` forwarders for the reshape verbs.

use crate::edit::*;

// Deprecated forwarders: counted by `tools/check-forwarders.py`, not by the
// type-size gate.
impl EditSession {
    /// Forwarder for [`AnnotationShapesMut::reshape_annotation`].
    #[deprecated(
        since = "0.194.0",
        note = "use `annotation_shapes_mut().reshape_annotation`; forwarder: gui"
    )]
    pub fn reshape_annotation(
        &mut self,
        annot_id: ObjId,
        edit: VertexEdit,
        modified: Option<&str>,
    ) -> Result<AnnotationReshape, EditError> {
        self.annotation_shapes_mut()
            .reshape_annotation(annot_id, edit, modified)
    }

    /// Forwarder for [`AnnotationShapes::reshape_annotation_preview`].
    #[deprecated(
        since = "0.194.0",
        note = "use `annotation_shapes().reshape_annotation_preview`; forwarder: gui"
    )]
    pub fn reshape_annotation_preview(
        &self,
        annot_id: ObjId,
        edit: VertexEdit,
    ) -> Result<ReshapeForecast, EditError> {
        self.annotation_shapes()
            .reshape_annotation_preview(annot_id, edit)
    }

    /// Forwarder for [`AnnotationShapesMut::reshape_ink`].
    #[deprecated(
        since = "0.194.0",
        note = "use `annotation_shapes_mut().reshape_ink`; forwarder: gui"
    )]
    pub fn reshape_ink(
        &mut self,
        annot_id: ObjId,
        edit: &InkEdit,
        modified: Option<&str>,
    ) -> Result<InkReshape, EditError> {
        self.annotation_shapes_mut()
            .reshape_ink(annot_id, edit, modified)
    }

    /// Forwarder for [`AnnotationShapes::reshape_ink_preview`].
    #[deprecated(
        since = "0.194.0",
        note = "use `annotation_shapes().reshape_ink_preview`; forwarder: gui"
    )]
    pub fn reshape_ink_preview(
        &self,
        annot_id: ObjId,
        edit: &InkEdit,
    ) -> Result<InkForecast, EditError> {
        self.annotation_shapes().reshape_ink_preview(annot_id, edit)
    }
}
