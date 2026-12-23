//! The path node editing handle, reached as `session.nodes_mut()`: moving,
//! inserting, converting and deleting nodes, control handles, segments and
//! subpaths. Every verb edits, so there is no read handle.
//! The verbs live on the generic handle in `pdfcer_vector::verbs::node_handle`.
//! Behaviour is that of the session verbs replaced, whose `#[deprecated]`
//! forwarders go when `pdfcer-gui` reports the migration (decision 234 item 3a).

use crate::edit::*;
use crate::vector::{NodeKind, Segment, SegmentKind};
use pdfcer_vector::verbs::node_handle as handle;

/// Edits, from [`EditSession::nodes_mut`].
pub type NodesMut<'a> = handle::NodesMut<'a, EditSession>;

impl handle::NodeHost for EditSession {
    type Error = EditError;
}

impl EditSession {
    /// The nodes edits of this session.
    pub const fn nodes_mut(&mut self) -> NodesMut<'_> {
        handle::NodesMut::new(self)
    }
}

// Deprecated forwarders: counted by `tools/check-forwarders.py`, not by the
// type-size gate.
impl EditSession {
    /// Forwarder for [`NodesMut::delete_node`].
    #[deprecated(
        since = "0.194.0",
        note = "use `nodes_mut().delete_node`; forwarder: gui"
    )]
    pub fn delete_node(
        &mut self,
        page_index: usize,
        object_index: usize,
        node_index: usize,
    ) -> Result<Vec<String>, EditError> {
        self.nodes_mut()
            .delete_node(page_index, object_index, node_index)
    }

    /// Forwarder for [`NodesMut::delete_subpath`].
    #[deprecated(
        since = "0.194.0",
        note = "use `nodes_mut().delete_subpath`; forwarder: gui"
    )]
    pub fn delete_subpath(
        &mut self,
        page_index: usize,
        object_index: usize,
        subpath_index: usize,
    ) -> Result<Vec<String>, EditError> {
        self.nodes_mut()
            .delete_subpath(page_index, object_index, subpath_index)
    }

    /// Forwarder for [`NodesMut::move_subpath`].
    #[deprecated(
        since = "0.194.0",
        note = "use `nodes_mut().move_subpath`; forwarder: gui"
    )]
    pub fn move_subpath(
        &mut self,
        page_index: usize,
        object_index: usize,
        subpath_index: usize,
        dx: f64,
        dy: f64,
    ) -> Result<Vec<String>, EditError> {
        self.nodes_mut()
            .move_subpath(page_index, object_index, subpath_index, dx, dy)
    }

    /// Forwarder for [`NodesMut::move_node`].
    #[deprecated(
        since = "0.194.0",
        note = "use `nodes_mut().move_node`; forwarder: gui"
    )]
    pub fn move_node(
        &mut self,
        page_index: usize,
        object_index: usize,
        node_index: usize,
        to: crate::vector::Point,
    ) -> Result<Vec<String>, EditError> {
        self.nodes_mut()
            .move_node(page_index, object_index, node_index, to)
    }

    /// Forwarder for [`NodesMut::move_nodes`].
    #[deprecated(
        since = "0.194.0",
        note = "use `nodes_mut().move_nodes`; forwarder: gui"
    )]
    pub fn move_nodes(
        &mut self,
        page_index: usize,
        object_index: usize,
        moves: &[(usize, crate::vector::Point)],
    ) -> Result<Vec<String>, EditError> {
        self.nodes_mut().move_nodes(page_index, object_index, moves)
    }

    /// Forwarder for [`NodesMut::move_handle`].
    #[deprecated(
        since = "0.194.0",
        note = "use `nodes_mut().move_handle`; forwarder: gui"
    )]
    pub fn move_handle(
        &mut self,
        page_index: usize,
        object_index: usize,
        node_index: usize,
        handle: crate::vector::Handle,
        to: crate::vector::Point,
    ) -> Result<Vec<String>, EditError> {
        self.nodes_mut()
            .move_handle(page_index, object_index, node_index, handle, to)
    }

    /// Forwarder for [`NodesMut::move_node_in_form`].
    #[deprecated(
        since = "0.194.0",
        note = "use `nodes_mut().move_node_in_form`; forwarder: gui"
    )]
    pub fn move_node_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        node_index: usize,
        to: crate::vector::Point,
    ) -> Result<FormSurgeryOutcome, EditError> {
        self.nodes_mut()
            .move_node_in_form(page_index, leaf_index, node_index, to)
    }

    /// Forwarder for [`NodesMut::move_nodes_in_form`].
    #[deprecated(
        since = "0.194.0",
        note = "use `nodes_mut().move_nodes_in_form`; forwarder: gui"
    )]
    pub fn move_nodes_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        moves: &[(usize, crate::vector::Point)],
    ) -> Result<FormSurgeryOutcome, EditError> {
        self.nodes_mut()
            .move_nodes_in_form(page_index, leaf_index, moves)
    }

    /// Forwarder for [`NodesMut::move_handle_in_form`].
    #[deprecated(
        since = "0.194.0",
        note = "use `nodes_mut().move_handle_in_form`; forwarder: gui"
    )]
    pub fn move_handle_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        node_index: usize,
        handle: crate::vector::Handle,
        to: crate::vector::Point,
    ) -> Result<FormSurgeryOutcome, EditError> {
        self.nodes_mut()
            .move_handle_in_form(page_index, leaf_index, node_index, handle, to)
    }

    /// Forwarder for [`NodesMut::move_subpath_in_form`].
    #[deprecated(
        since = "0.194.0",
        note = "use `nodes_mut().move_subpath_in_form`; forwarder: gui"
    )]
    pub fn move_subpath_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        subpath_index: usize,
        dx: f64,
        dy: f64,
    ) -> Result<FormSurgeryOutcome, EditError> {
        self.nodes_mut()
            .move_subpath_in_form(page_index, leaf_index, subpath_index, dx, dy)
    }

    /// Forwarder for [`NodesMut::delete_subpath_in_form`].
    #[deprecated(
        since = "0.194.0",
        note = "use `nodes_mut().delete_subpath_in_form`; forwarder: gui"
    )]
    pub fn delete_subpath_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        subpath_index: usize,
    ) -> Result<FormSurgeryOutcome, EditError> {
        self.nodes_mut()
            .delete_subpath_in_form(page_index, leaf_index, subpath_index)
    }

    /// Forwarder for [`NodesMut::delete_node_in_form`].
    #[deprecated(
        since = "0.194.0",
        note = "use `nodes_mut().delete_node_in_form`; forwarder: gui"
    )]
    pub fn delete_node_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        node_index: usize,
    ) -> Result<FormSurgeryOutcome, EditError> {
        self.nodes_mut()
            .delete_node_in_form(page_index, leaf_index, node_index)
    }

    /// Forwarder for [`NodesMut::insert_node`].
    #[deprecated(
        since = "0.194.0",
        note = "use `nodes_mut().insert_node`; forwarder: gui"
    )]
    pub fn insert_node(
        &mut self,
        page_index: usize,
        object_index: usize,
        node_index: usize,
        t: f64,
    ) -> Result<Vec<String>, EditError> {
        self.nodes_mut()
            .insert_node(page_index, object_index, node_index, t)
    }

    /// Forwarder for [`NodesMut::convert_node`].
    #[deprecated(
        since = "0.194.0",
        note = "use `nodes_mut().convert_node`; forwarder: gui"
    )]
    pub fn convert_node(
        &mut self,
        page_index: usize,
        object_index: usize,
        node_index: usize,
        kind: NodeKind,
    ) -> Result<Vec<String>, EditError> {
        self.nodes_mut()
            .convert_node(page_index, object_index, node_index, kind)
    }

    /// Forwarder for [`NodesMut::convert_segment`].
    #[deprecated(
        since = "0.194.0",
        note = "use `nodes_mut().convert_segment`; forwarder: gui"
    )]
    pub fn convert_segment(
        &mut self,
        page_index: usize,
        object_index: usize,
        node_index: usize,
        kind: SegmentKind,
    ) -> Result<Vec<String>, EditError> {
        self.nodes_mut()
            .convert_segment(page_index, object_index, node_index, kind)
    }

    /// Forwarder for [`NodesMut::insert_node_in_form`].
    #[deprecated(
        since = "0.194.0",
        note = "use `nodes_mut().insert_node_in_form`; forwarder: gui"
    )]
    pub fn insert_node_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        node_index: usize,
        t: f64,
    ) -> Result<FormSurgeryOutcome, EditError> {
        self.nodes_mut()
            .insert_node_in_form(page_index, leaf_index, node_index, t)
    }

    /// Forwarder for [`NodesMut::convert_node_in_form`].
    #[deprecated(
        since = "0.194.0",
        note = "use `nodes_mut().convert_node_in_form`; forwarder: gui"
    )]
    pub fn convert_node_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        node_index: usize,
        kind: NodeKind,
    ) -> Result<FormSurgeryOutcome, EditError> {
        self.nodes_mut()
            .convert_node_in_form(page_index, leaf_index, node_index, kind)
    }

    /// Forwarder for [`NodesMut::convert_segment_in_form`].
    #[deprecated(
        since = "0.194.0",
        note = "use `nodes_mut().convert_segment_in_form`; forwarder: gui"
    )]
    pub fn convert_segment_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        node_index: usize,
        kind: SegmentKind,
    ) -> Result<FormSurgeryOutcome, EditError> {
        self.nodes_mut()
            .convert_segment_in_form(page_index, leaf_index, node_index, kind)
    }

    /// Forwarder for [`NodesMut::extend_path`].
    #[deprecated(
        since = "0.194.0",
        note = "use `nodes_mut().extend_path`; forwarder: gui"
    )]
    pub fn extend_path(
        &mut self,
        page_index: usize,
        object_index: usize,
        node_index: usize,
        segments: &[Segment],
    ) -> Result<Vec<String>, EditError> {
        self.nodes_mut()
            .extend_path(page_index, object_index, node_index, segments)
    }

    /// Forwarder for [`NodesMut::open_subpath`].
    #[deprecated(
        since = "0.194.0",
        note = "use `nodes_mut().open_subpath`; forwarder: gui"
    )]
    pub fn open_subpath(
        &mut self,
        page_index: usize,
        object_index: usize,
        node_index: usize,
    ) -> Result<Vec<String>, EditError> {
        self.nodes_mut()
            .open_subpath(page_index, object_index, node_index)
    }

    /// Forwarder for [`NodesMut::extend_path_in_form`].
    #[deprecated(
        since = "0.194.0",
        note = "use `nodes_mut().extend_path_in_form`; forwarder: gui"
    )]
    pub fn extend_path_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        node_index: usize,
        segments: &[Segment],
    ) -> Result<FormSurgeryOutcome, EditError> {
        self.nodes_mut()
            .extend_path_in_form(page_index, leaf_index, node_index, segments)
    }

    /// Forwarder for [`NodesMut::open_subpath_in_form`].
    #[deprecated(
        since = "0.194.0",
        note = "use `nodes_mut().open_subpath_in_form`; forwarder: gui"
    )]
    pub fn open_subpath_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        node_index: usize,
    ) -> Result<FormSurgeryOutcome, EditError> {
        self.nodes_mut()
            .open_subpath_in_form(page_index, leaf_index, node_index)
    }

    /// Forwarder for [`NodesMut::can_extend_path`].
    #[deprecated(
        since = "0.194.0",
        note = "use `nodes_mut().can_extend_path`; forwarder: gui"
    )]
    pub fn can_extend_path(
        &mut self,
        page_index: usize,
        object_index: usize,
        node_index: usize,
    ) -> Result<(), EditError> {
        self.nodes_mut()
            .can_extend_path(page_index, object_index, node_index)
    }

    /// Forwarder for [`NodesMut::can_open_subpath`].
    #[deprecated(
        since = "0.194.0",
        note = "use `nodes_mut().can_open_subpath`; forwarder: gui"
    )]
    pub fn can_open_subpath(
        &mut self,
        page_index: usize,
        object_index: usize,
        node_index: usize,
    ) -> Result<(), EditError> {
        self.nodes_mut()
            .can_open_subpath(page_index, object_index, node_index)
    }

    /// Forwarder for [`NodesMut::can_extend_path_in_form`].
    #[deprecated(
        since = "0.194.0",
        note = "use `nodes_mut().can_extend_path_in_form`; forwarder: gui"
    )]
    pub fn can_extend_path_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        node_index: usize,
    ) -> Result<(), EditError> {
        self.nodes_mut()
            .can_extend_path_in_form(page_index, leaf_index, node_index)
    }

    /// Forwarder for [`NodesMut::can_open_subpath_in_form`].
    #[deprecated(
        since = "0.194.0",
        note = "use `nodes_mut().can_open_subpath_in_form`; forwarder: gui"
    )]
    pub fn can_open_subpath_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        node_index: usize,
    ) -> Result<(), EditError> {
        self.nodes_mut()
            .can_open_subpath_in_form(page_index, leaf_index, node_index)
    }
}
