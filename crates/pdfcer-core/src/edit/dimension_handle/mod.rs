//! The ce dimension feature handle: every ce dimension verb, reached as
//! `session.dimensions()` (queries) or `session.dimensions_mut()` (edits).
//!
//! Each verb keeps a `#[deprecated]` forwarder of its old name on
//! [`EditSession`]. Its `note` ends `forwarder: gui` or `forwarder: engine`;
//! a `gui` forwarder is deleted only when `pdfcer-gui` reports the migration,
//! an `engine` one two releases after `since` (decision 234 item 3a).

mod author;
mod error;
mod geometry;
mod groups;
mod props;
mod read;

use crate::dimension::{
    Anchor, AnchorOutcome, AnchorState, CentreMarkSpec, DimensionPreview, MeasurementDisplay,
    Resolved,
};
use crate::edit::*;

/// Read-only ce dimension queries on an [`EditSession`].
///
/// A `Copy` borrow; obtain it with [`EditSession::dimensions`].
#[derive(Debug, Clone, Copy)]
pub struct Dimensions<'a> {
    pub(in crate::edit) session: &'a EditSession,
}

/// ce dimension edits on an [`EditSession`]: each verb commits one undoable
/// command, exactly as the session verb it replaced.
///
/// Obtain it with [`EditSession::dimensions_mut`].
#[derive(Debug)]
pub struct DimensionsMut<'a> {
    pub(in crate::edit) session: &'a mut EditSession,
}

impl EditSession {
    /// The ce dimension queries of this session.
    pub fn dimensions(&self) -> Dimensions<'_> {
        Dimensions { session: self }
    }

    /// The ce dimension edits of this session.
    pub fn dimensions_mut(&mut self) -> DimensionsMut<'_> {
        DimensionsMut { session: self }
    }
}

impl DimensionsMut<'_> {
    /// Keep the anchor report a verb returned beside its own outcome, for
    /// [`Dimensions::last_anchor_resolutions`].
    pub(in crate::edit) fn reported<T>(&mut self, (outcome, report): (T, Vec<Resolved>)) -> T {
        self.session.anchor_report = report;
        outcome
    }
}

// Deprecated forwarders: counted by `tools/check-forwarders.py`, not by the
// type-size gate.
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

    /// Forwarder for [`Dimensions::new_dimension_preview`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions().new_dimension_preview`; forwarder: gui"
    )]
    pub fn new_dimension_preview(
        &self,
        group: GroupId,
        kind: &DimensionKind,
    ) -> Result<crate::dimension::DimensionPreview, EditError> {
        self.dimensions().new_dimension_preview(group, kind)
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

    /// Forwarder for [`DimensionsMut::delete_dimension_group`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions_mut().delete_dimension_group`; forwarder: gui"
    )]
    pub fn delete_dimension_group(
        &mut self,
        group: crate::dimension::GroupId,
    ) -> Result<(), EditError> {
        self.dimensions_mut().delete_dimension_group(group)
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

    /// Forwarder for [`Dimensions::dimension_rects`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions().dimension_rects`; forwarder: gui"
    )]
    pub fn dimension_rects(&self, page_index: usize) -> Vec<(DimensionId, [f64; 4])> {
        self.dimensions().dimension_rects(page_index)
    }

    /// Forwarder for [`Dimensions::dimension_groups_on_page`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions().dimension_groups_on_page`; forwarder: gui"
    )]
    pub fn dimension_groups_on_page(&self, page_index: usize) -> Vec<GroupId> {
        self.dimensions().dimension_groups_on_page(page_index)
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

    /// Forwarder for [`DimensionsMut::set_dimension_label`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions_mut().set_dimension_label`; forwarder: gui"
    )]
    pub fn set_dimension_label(
        &mut self,
        dimension: DimensionId,
        label: Option<&str>,
    ) -> Result<DimensionLabelChange, EditError> {
        self.dimensions_mut().set_dimension_label(dimension, label)
    }

    /// Forwarder for [`DimensionsMut::delete_dimension`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions_mut().delete_dimension`; forwarder: gui"
    )]
    pub fn delete_dimension(&mut self, dimension: DimensionId) -> Result<(), EditError> {
        self.dimensions_mut().delete_dimension(dimension)
    }

    /// Forwarder for [`DimensionsMut::move_dimension`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions_mut().move_dimension`; forwarder: gui"
    )]
    pub fn move_dimension(
        &mut self,
        dimension: DimensionId,
        dx: f64,
        dy: f64,
    ) -> Result<(), EditError> {
        self.dimensions_mut().move_dimension(dimension, dx, dy)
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

    /// Forwarder for [`Dimensions::vertex_edit_preview`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions().vertex_edit_preview`; forwarder: gui"
    )]
    pub fn vertex_edit_preview(
        &self,
        dimension: DimensionId,
        edit: VertexEdit,
    ) -> Result<VertexOutcome, EditError> {
        self.dimensions().vertex_edit_preview(dimension, edit)
    }

    /// Forwarder for [`Dimensions::dimension_for_annotation`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions().dimension_for_annotation`; forwarder: gui"
    )]
    pub fn dimension_for_annotation(&self, annot: ObjId) -> Option<DimensionId> {
        self.dimensions().dimension_for_annotation(annot)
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

    /// Forwarder for [`DimensionsMut::add_dimension_anchored`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions_mut().add_dimension_anchored`; forwarder: gui"
    )]
    pub fn add_dimension_anchored(
        &mut self,
        page_index: usize,
        group: GroupId,
        kind: DimensionKind,
        anchors: &[(usize, Anchor)],
    ) -> Result<(ObjId, DimensionId), EditError> {
        self.dimensions_mut()
            .add_dimension_anchored(page_index, group, kind, anchors)
    }

    /// Forwarder for [`Dimensions::dimension_anchors`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions().dimension_anchors`; forwarder: gui"
    )]
    pub fn dimension_anchors(&self, dimension: DimensionId) -> Vec<(usize, Anchor, AnchorState)> {
        self.dimensions().dimension_anchors(dimension)
    }

    /// Forwarder for [`Dimensions::anchor_dependents`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions().anchor_dependents`; forwarder: gui"
    )]
    pub fn anchor_dependents(&self, target: DimensionId) -> Vec<DimensionId> {
        self.dimensions().anchor_dependents(target)
    }

    /// Forwarder for [`Dimensions::last_anchor_resolutions`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions().last_anchor_resolutions`; forwarder: gui"
    )]
    pub fn last_anchor_resolutions(&self) -> &[Resolved] {
        self.dimensions().last_anchor_resolutions()
    }

    /// Forwarder for [`Dimensions::centre_mark_host`].
    #[deprecated(
        since = "0.194.0",
        note = "use `dimensions().centre_mark_host`; forwarder: gui"
    )]
    pub fn centre_mark_host(&self, dimension: DimensionId) -> Option<CentreMarkHost> {
        self.dimensions().centre_mark_host(dimension)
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
