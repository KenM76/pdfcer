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

    /// Forwarder for [`AnnotationShapesMut::move_annotation_vertex`].
    #[deprecated(
        since = "0.194.0",
        note = "use `annotation_shapes_mut().move_annotation_vertex`; forwarder: gui"
    )]
    pub fn move_annotation_vertex(
        &mut self,
        annot_id: ObjId,
        index: usize,
        dx: f64,
        dy: f64,
    ) -> Result<AnnotationReshape, EditError> {
        self.annotation_shapes_mut()
            .move_annotation_vertex(annot_id, index, dx, dy)
    }

    /// Forwarder for [`AnnotationShapesMut::insert_annotation_vertex`].
    #[deprecated(
        since = "0.194.0",
        note = "use `annotation_shapes_mut().insert_annotation_vertex`; forwarder: gui"
    )]
    pub fn insert_annotation_vertex(
        &mut self,
        annot_id: ObjId,
        after: usize,
        at: Point,
    ) -> Result<AnnotationReshape, EditError> {
        self.annotation_shapes_mut()
            .insert_annotation_vertex(annot_id, after, at)
    }

    /// Forwarder for [`AnnotationShapesMut::remove_annotation_vertex`].
    #[deprecated(
        since = "0.194.0",
        note = "use `annotation_shapes_mut().remove_annotation_vertex`; forwarder: gui"
    )]
    pub fn remove_annotation_vertex(
        &mut self,
        annot_id: ObjId,
        index: usize,
    ) -> Result<AnnotationReshape, EditError> {
        self.annotation_shapes_mut()
            .remove_annotation_vertex(annot_id, index)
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

    /// Forwarder for [`AnnotationShapesMut::move_ink_point`].
    #[deprecated(
        since = "0.194.0",
        note = "use `annotation_shapes_mut().move_ink_point`; forwarder: gui"
    )]
    pub fn move_ink_point(
        &mut self,
        annot_id: ObjId,
        stroke: usize,
        point: usize,
        dx: f64,
        dy: f64,
    ) -> Result<InkReshape, EditError> {
        self.annotation_shapes_mut()
            .move_ink_point(annot_id, stroke, point, dx, dy)
    }

    /// Forwarder for [`AnnotationShapesMut::insert_ink_point`].
    #[deprecated(
        since = "0.194.0",
        note = "use `annotation_shapes_mut().insert_ink_point`; forwarder: gui"
    )]
    pub fn insert_ink_point(
        &mut self,
        annot_id: ObjId,
        stroke: usize,
        after: usize,
        at: Point,
    ) -> Result<InkReshape, EditError> {
        self.annotation_shapes_mut()
            .insert_ink_point(annot_id, stroke, after, at)
    }

    /// Forwarder for [`AnnotationShapesMut::remove_ink_point`].
    #[deprecated(
        since = "0.194.0",
        note = "use `annotation_shapes_mut().remove_ink_point`; forwarder: gui"
    )]
    pub fn remove_ink_point(
        &mut self,
        annot_id: ObjId,
        stroke: usize,
        point: usize,
    ) -> Result<InkReshape, EditError> {
        self.annotation_shapes_mut()
            .remove_ink_point(annot_id, stroke, point)
    }

    /// Forwarder for [`AnnotationShapesMut::replace_ink_stroke`].
    #[deprecated(
        since = "0.194.0",
        note = "use `annotation_shapes_mut().replace_ink_stroke`; forwarder: gui"
    )]
    pub fn replace_ink_stroke(
        &mut self,
        annot_id: ObjId,
        stroke: usize,
        points: Vec<(f64, f64)>,
    ) -> Result<InkReshape, EditError> {
        self.annotation_shapes_mut()
            .replace_ink_stroke(annot_id, stroke, points)
    }

    /// Forwarder for [`AnnotationShapesMut::move_ink_stroke`].
    #[deprecated(
        since = "0.194.0",
        note = "use `annotation_shapes_mut().move_ink_stroke`; forwarder: gui"
    )]
    pub fn move_ink_stroke(
        &mut self,
        annot_id: ObjId,
        stroke: usize,
        dx: f64,
        dy: f64,
    ) -> Result<InkReshape, EditError> {
        self.annotation_shapes_mut()
            .move_ink_stroke(annot_id, stroke, dx, dy)
    }

    /// Forwarder for [`AnnotationShapesMut::remove_ink_stroke`].
    #[deprecated(
        since = "0.194.0",
        note = "use `annotation_shapes_mut().remove_ink_stroke`; forwarder: gui"
    )]
    pub fn remove_ink_stroke(
        &mut self,
        annot_id: ObjId,
        stroke: usize,
    ) -> Result<InkReshape, EditError> {
        self.annotation_shapes_mut()
            .remove_ink_stroke(annot_id, stroke)
    }
}
