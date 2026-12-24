//! Deprecated forwarders of the ce dimension verbs' old session names.

use crate::dimension::{
    Anchor, AnchorOutcome, CentreMarkSpec, DimensionPreview, MeasurementDisplay,
};
use crate::edit::*;

impl EditSession {
    /// Forwarder for [`Dimensions::dimension_model`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions().dimension_model`; forwarder: gui"
    )]
    pub fn dimension_model(&self) -> DimensionModel {
        self.dimensions().dimension_model()
    }

    /// Forwarder for [`Dimensions::dimension_preview`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions().dimension_preview`; forwarder: gui"
    )]
    pub fn dimension_preview(
        &self,
        id: DimensionId,
        moved: &DimensionKind,
    ) -> Result<crate::dimension::DimensionPreview, EditError> {
        self.dimensions().dimension_preview(id, moved)
    }

    /// Forwarder for [`DimensionsMut::add_dimension`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions_mut().add_dimension`; forwarder: gui"
    )]
    pub fn add_dimension(
        &mut self,
        page_index: usize,
        group: GroupId,
        kind: DimensionKind,
    ) -> Result<(ObjId, DimensionId), EditError> {
        self.dimensions_mut().add_dimension(page_index, group, kind)
    }

    /// Forwarder for [`DimensionsMut::add_dimension_group`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions_mut().add_dimension_group`; forwarder: gui"
    )]
    pub fn add_dimension_group(&mut self, name: &str, unit: Unit) -> Result<GroupId, EditError> {
        self.dimensions_mut().add_dimension_group(name, unit)
    }

    /// Forwarder for [`DimensionsMut::rename_dimension_group`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions_mut().rename_dimension_group`; forwarder: gui"
    )]
    pub fn rename_dimension_group(
        &mut self,
        group: crate::dimension::GroupId,
        name: &str,
    ) -> Result<(), EditError> {
        self.dimensions_mut().rename_dimension_group(group, name)
    }

    /// Forwarder for [`DimensionsMut::delete_dimension_group_with`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions_mut().delete_dimension_group_with`; forwarder: gui"
    )]
    pub fn delete_dimension_group_with(
        &mut self,
        group: crate::dimension::GroupId,
        policy: GroupDeletion,
    ) -> Result<usize, EditError> {
        self.dimensions_mut()
            .delete_dimension_group_with(group, policy)
    }

    /// Forwarder for [`DimensionsMut::set_dimension_group`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions_mut().set_dimension_group`; forwarder: gui"
    )]
    pub fn set_dimension_group(
        &mut self,
        dimension: crate::dimension::DimensionId,
        group: crate::dimension::GroupId,
    ) -> Result<(), EditError> {
        self.dimensions_mut().set_dimension_group(dimension, group)
    }

    /// Forwarder for [`DimensionsMut::set_group_scale`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions_mut().set_group_scale`; forwarder: gui"
    )]
    pub fn set_group_scale(
        &mut self,
        group: GroupId,
        scale: ScaleState,
        format: NumberFormat,
    ) -> Result<usize, EditError> {
        self.dimensions_mut().set_group_scale(group, scale, format)
    }

    /// Forwarder for [`DimensionsMut::toggle_dimension_layer`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions_mut().toggle_dimension_layer`; forwarder: gui"
    )]
    pub fn toggle_dimension_layer(
        &mut self,
        group: GroupId,
        visible: bool,
    ) -> Result<bool, EditError> {
        self.dimensions_mut().toggle_dimension_layer(group, visible)
    }

    /// Forwarder for [`DimensionsMut::place_dimension`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions_mut().place_dimension`; forwarder: gui"
    )]
    pub fn place_dimension(
        &mut self,
        dimension: DimensionId,
        offset: f64,
        text_along: f64,
    ) -> Result<(), EditError> {
        self.dimensions_mut()
            .place_dimension(dimension, offset, text_along)
    }

    /// Forwarder for [`DimensionsMut::set_dimension_extension_gap`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions_mut().set_dimension_extension_gap`; forwarder: gui"
    )]
    pub fn set_dimension_extension_gap(
        &mut self,
        dimension: DimensionId,
        end: crate::dimension::DimensionEnd,
        gap: Option<f64>,
    ) -> Result<(), EditError> {
        self.dimensions_mut()
            .set_dimension_extension_gap(dimension, end, gap)
    }

    /// Forwarder for [`DimensionsMut::set_dimension_display`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions_mut().set_dimension_display`; forwarder: gui"
    )]
    pub fn set_dimension_display(
        &mut self,
        dimension: DimensionId,
        show_diameter: bool,
    ) -> Result<(), EditError> {
        self.dimensions_mut()
            .set_dimension_display(dimension, show_diameter)
    }

    /// Forwarder for [`DimensionsMut::set_dimension_area`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions_mut().set_dimension_area`; forwarder: gui"
    )]
    pub fn set_dimension_area(
        &mut self,
        dimension: DimensionId,
        area: bool,
    ) -> Result<(), EditError> {
        self.dimensions_mut().set_dimension_area(dimension, area)
    }

    /// Forwarder for [`DimensionsMut::set_group_standard`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions_mut().set_group_standard`; forwarder: gui"
    )]
    pub fn set_group_standard(
        &mut self,
        group: GroupId,
        standard: DimStandard,
    ) -> Result<usize, EditError> {
        self.dimensions_mut().set_group_standard(group, standard)
    }

    /// Forwarder for [`DimensionsMut::set_group_style`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions_mut().set_group_style`; forwarder: gui"
    )]
    pub fn set_group_style(
        &mut self,
        group: GroupId,
        style: crate::dimension::GroupStyle,
    ) -> Result<usize, EditError> {
        self.dimensions_mut().set_group_style(group, style)
    }

    /// Forwarder for [`DimensionsMut::set_dimension_style`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions_mut().set_dimension_style`; forwarder: gui"
    )]
    pub fn set_dimension_style(
        &mut self,
        dimension: DimensionId,
        style: crate::dimension::StyleOverrides,
    ) -> Result<usize, EditError> {
        self.dimensions_mut().set_dimension_style(dimension, style)
    }

    /// Forwarder for [`DimensionsMut::rotate_dimension`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions_mut().rotate_dimension`; forwarder: gui"
    )]
    pub fn rotate_dimension(
        &mut self,
        dimension: DimensionId,
        pivot: (f64, f64),
        degrees: f64,
    ) -> Result<DimensionRotate, EditError> {
        self.dimensions_mut()
            .rotate_dimension(dimension, pivot, degrees)
    }

    /// Forwarder for [`DimensionsMut::move_dimension_vertex`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions_mut().move_dimension_vertex`; forwarder: gui"
    )]
    pub fn move_dimension_vertex(
        &mut self,
        dimension: DimensionId,
        index: usize,
        dx: f64,
        dy: f64,
    ) -> Result<VertexOutcome, EditError> {
        self.dimensions_mut()
            .move_dimension_vertex(dimension, index, dx, dy)
    }

    /// Forwarder for [`DimensionsMut::insert_dimension_vertex`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions_mut().insert_dimension_vertex`; forwarder: gui"
    )]
    pub fn insert_dimension_vertex(
        &mut self,
        dimension: DimensionId,
        after: usize,
        at: Point,
    ) -> Result<VertexOutcome, EditError> {
        self.dimensions_mut()
            .insert_dimension_vertex(dimension, after, at)
    }

    /// Forwarder for [`DimensionsMut::remove_dimension_vertex`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions_mut().remove_dimension_vertex`; forwarder: gui"
    )]
    pub fn remove_dimension_vertex(
        &mut self,
        dimension: DimensionId,
        index: usize,
    ) -> Result<VertexOutcome, EditError> {
        self.dimensions_mut()
            .remove_dimension_vertex(dimension, index)
    }

    /// Forwarder for [`DimensionsMut::set_dimension_anchor`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions_mut().set_dimension_anchor`; forwarder: gui"
    )]
    pub fn set_dimension_anchor(
        &mut self,
        dimension: DimensionId,
        point: usize,
        anchor: Option<Anchor>,
    ) -> Result<AnchorOutcome, EditError> {
        self.dimensions_mut()
            .set_dimension_anchor(dimension, point, anchor)
    }

    /// Forwarder for [`DimensionsMut::set_centre_mark`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions_mut().set_centre_mark`; forwarder: gui"
    )]
    pub fn set_centre_mark(
        &mut self,
        dimension: DimensionId,
        mark: Option<CentreMarkSpec>,
    ) -> Result<CentreMarkOutcome, EditError> {
        self.dimensions_mut().set_centre_mark(dimension, mark)
    }

    /// Forwarder for [`DimensionsMut::set_circular_circle_shown`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions_mut().set_circular_circle_shown`; forwarder: gui"
    )]
    pub fn set_circular_circle_shown(
        &mut self,
        dimension: DimensionId,
        shown: bool,
    ) -> Result<(), EditError> {
        self.dimensions_mut()
            .set_circular_circle_shown(dimension, shown)
    }

    /// Forwarder for [`Dimensions::dimension_display`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions().dimension_display`; forwarder: gui"
    )]
    pub fn dimension_display(&self, id: DimensionId) -> Option<MeasurementDisplay> {
        self.dimensions().dimension_display(id)
    }

    /// Forwarder for [`Dimensions::new_dimension_preview_on`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions().new_dimension_preview_on`; forwarder: gui"
    )]
    pub fn new_dimension_preview_on(
        &self,
        page_index: usize,
        group: GroupId,
        kind: &DimensionKind,
    ) -> Result<DimensionPreview, EditError> {
        self.dimensions()
            .new_dimension_preview_on(page_index, group, kind)
    }

    /// Forwarder for [`DimensionsMut::set_group_unit`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions_mut().set_group_unit`; forwarder: gui"
    )]
    pub fn set_group_unit(&mut self, group: GroupId, unit: Unit) -> Result<usize, EditError> {
        self.dimensions_mut().set_group_unit(group, unit)
    }

    /// Forwarder for [`DimensionsMut::add_dimension_group_with_format`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions_mut().add_dimension_group_with_format`; forwarder: gui"
    )]
    pub fn add_dimension_group_with_format(
        &mut self,
        name: &str,
        format: NumberFormat,
    ) -> Result<GroupId, EditError> {
        self.dimensions_mut()
            .add_dimension_group_with_format(name, format)
    }

    /// Forwarder for [`DimensionsMut::add_dimension_group_with_scale`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions_mut().add_dimension_group_with_scale`; forwarder: gui"
    )]
    pub fn add_dimension_group_with_scale(
        &mut self,
        name: &str,
        scale: ScaleState,
        format: NumberFormat,
    ) -> Result<GroupId, EditError> {
        self.dimensions_mut()
            .add_dimension_group_with_scale(name, scale, format)
    }

    /// Forwarder for [`DimensionsMut::add_dimension_group_like`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions_mut().add_dimension_group_like`; forwarder: gui"
    )]
    pub fn add_dimension_group_like(
        &mut self,
        name: &str,
        template: GroupId,
    ) -> Result<GroupId, EditError> {
        self.dimensions_mut()
            .add_dimension_group_like(name, template)
    }
}
