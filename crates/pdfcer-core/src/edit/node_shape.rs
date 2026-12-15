//! Insert a node, and convert a node's or a segment's kind, on the page and
//! inside a form XObject (pdfcer-gui request G154).

use super::NodesMut;
use super::{EditError, FormSurgeryOutcome};
use crate::vector::{NodeKind, Segment, SegmentKind};

impl NodesMut<'_> {
    /// **Add a node** on the segment leaving node `node_index` of the path
    /// object at paint-order `object_index`, at Bézier parameter `t`
    /// (`0 < t < 1`), as one [`super::CommandKind::InsertNode`].
    ///
    /// The shape is unchanged (see [`crate::vector::plan_insert_node`]); the new
    /// node is `node_index + 1` and later node indices in the object shift up
    /// by one. Only the split operator is rewritten.
    ///
    /// # Errors
    ///
    /// [`EditError::VectorEdit`] wrapping `InvalidSegmentParameter`,
    /// `NodeOutOfRange`, `NoSegmentHere`, `ObjectOutOfRange`, `NotAPath`,
    /// `DegenerateCtm` or `MalformedOperand`; plus the page, contents,
    /// encryption and certification guards. Nothing changes on an error.
    ///
    /// # Returns
    ///
    /// The plan's disclosures (a rectangle rewritten as lines), which the
    /// caller must surface.
    pub fn insert_node(
        &mut self,
        page_index: usize,
        object_index: usize,
        node_index: usize,
        t: f64,
    ) -> Result<Vec<String>, EditError> {
        pdfcer_vector::verbs::nodes::insert_node(
            &mut *self.session,
            page_index,
            object_index,
            node_index,
            t,
        )
        .map_err(EditError::from)
    }

    /// **Make node `node_index` a corner, smooth or symmetric node** (see
    /// [`NodeKind`]), as one [`super::CommandKind::ConvertNode`]. The node does not
    /// move; its handles do.
    ///
    /// # Errors
    ///
    /// As [`Self::insert_node`], with `NodeHasOneSide` (smooth or symmetric on
    /// the end of an open path) in place of the segment refusals.
    ///
    /// # Returns
    ///
    /// Disclosures: straight sides turned into curves, a rectangle rewritten,
    /// a clipping path reshaped.
    pub fn convert_node(
        &mut self,
        page_index: usize,
        object_index: usize,
        node_index: usize,
        kind: NodeKind,
    ) -> Result<Vec<String>, EditError> {
        pdfcer_vector::verbs::nodes::convert_node(
            &mut *self.session,
            page_index,
            object_index,
            node_index,
            kind,
        )
        .map_err(EditError::from)
    }

    /// **Make the segment leaving node `node_index` a line or a curve** (see
    /// [`SegmentKind`]), as one [`super::CommandKind::ConvertSegment`].
    ///
    /// # Errors
    ///
    /// As [`Self::insert_node`], without `InvalidSegmentParameter`.
    ///
    /// # Returns
    ///
    /// Disclosures: a rectangle rewritten, a clipping path reshaped.
    pub fn convert_segment(
        &mut self,
        page_index: usize,
        object_index: usize,
        node_index: usize,
        kind: SegmentKind,
    ) -> Result<Vec<String>, EditError> {
        pdfcer_vector::verbs::nodes::convert_segment(
            &mut *self.session,
            page_index,
            object_index,
            node_index,
            kind,
        )
        .map_err(EditError::from)
    }

    /// [`Self::insert_node`] for a path inside a form XObject, addressed by
    /// [`crate::vector::PageObjects::leaves`] index. The form is edited in
    /// place, so every placement of it changes (decision 076); the outcome
    /// says how many.
    ///
    /// # Errors
    ///
    /// As [`Self::insert_node`], with [`EditError::FormLeafOutOfRange`] for
    /// the leaf.
    pub fn insert_node_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        node_index: usize,
        t: f64,
    ) -> Result<FormSurgeryOutcome, EditError> {
        pdfcer_vector::verbs::nodes::insert_node_in_form(
            &mut *self.session,
            page_index,
            leaf_index,
            node_index,
            t,
        )
        .map_err(EditError::from)
    }

    /// [`Self::convert_node`] for a path inside a form XObject; as
    /// [`Self::insert_node_in_form`].
    ///
    /// # Errors
    ///
    /// As [`Self::convert_node`], with [`EditError::FormLeafOutOfRange`].
    pub fn convert_node_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        node_index: usize,
        kind: NodeKind,
    ) -> Result<FormSurgeryOutcome, EditError> {
        pdfcer_vector::verbs::nodes::convert_node_in_form(
            &mut *self.session,
            page_index,
            leaf_index,
            node_index,
            kind,
        )
        .map_err(EditError::from)
    }

    /// [`Self::convert_segment`] for a path inside a form XObject; as
    /// [`Self::insert_node_in_form`].
    ///
    /// # Errors
    ///
    /// As [`Self::convert_segment`], with [`EditError::FormLeafOutOfRange`].
    pub fn convert_segment_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        node_index: usize,
        kind: SegmentKind,
    ) -> Result<FormSurgeryOutcome, EditError> {
        pdfcer_vector::verbs::nodes::convert_segment_in_form(
            &mut *self.session,
            page_index,
            leaf_index,
            node_index,
            kind,
        )
        .map_err(EditError::from)
    }

    /// **Continue an open path**: draw `segments`, in order and in page
    /// space, onward from node `node_index`, which must be the first or last
    /// node of an open subpath, as one [`super::CommandKind::ExtendPath`].
    ///
    /// From the last node the new nodes follow it; from the first node the
    /// far end of the new segments becomes the subpath's first node. Either
    /// way later node indices in the object shift up by `segments.len()`
    /// (see [`crate::vector::plan_extend_path`]).
    ///
    /// # Errors
    ///
    /// [`EditError::VectorEdit`] wrapping `NoSegmentsGiven`, `NonFinitePoint`,
    /// `SubpathClosed`, `NotAnEndNode`, `SubpathStartsImplicitly`,
    /// `NodeOutOfRange`, `ObjectOutOfRange`, `NotAPath`, `DegenerateCtm` or
    /// `MalformedOperand`; plus the page, contents, encryption and
    /// certification guards. Nothing changes on an error.
    ///
    /// # Returns
    ///
    /// The plan's disclosures (a clipping path extended), which the caller
    /// must surface.
    pub fn extend_path(
        &mut self,
        page_index: usize,
        object_index: usize,
        node_index: usize,
        segments: &[Segment],
    ) -> Result<Vec<String>, EditError> {
        pdfcer_vector::verbs::nodes::extend_path(
            &mut *self.session,
            page_index,
            object_index,
            node_index,
            segments,
        )
        .map_err(EditError::from)
    }

    /// **Open a closed path** at node `node_index`, as one
    /// [`super::CommandKind::OpenSubpath`]. The shape drawn is unchanged; the node
    /// becomes both ends of its subpath (see
    /// [`crate::vector::plan_open_subpath`] for the renumbering).
    ///
    /// # Errors
    ///
    /// As [`Self::extend_path`], with `SubpathAlreadyOpen` in place of the
    /// segment and end-node refusals.
    ///
    /// # Returns
    ///
    /// Disclosures: a rectangle rewritten as lines.
    pub fn open_subpath(
        &mut self,
        page_index: usize,
        object_index: usize,
        node_index: usize,
    ) -> Result<Vec<String>, EditError> {
        pdfcer_vector::verbs::nodes::open_subpath(
            &mut *self.session,
            page_index,
            object_index,
            node_index,
        )
        .map_err(EditError::from)
    }

    /// [`Self::extend_path`] for a path inside a form XObject; as
    /// [`Self::insert_node_in_form`]. `segments` stay in page space.
    ///
    /// # Errors
    ///
    /// As [`Self::extend_path`], with [`EditError::FormLeafOutOfRange`].
    pub fn extend_path_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        node_index: usize,
        segments: &[Segment],
    ) -> Result<FormSurgeryOutcome, EditError> {
        pdfcer_vector::verbs::nodes::extend_path_in_form(
            &mut *self.session,
            page_index,
            leaf_index,
            node_index,
            segments,
        )
        .map_err(EditError::from)
    }

    /// [`Self::open_subpath`] for a path inside a form XObject; as
    /// [`Self::insert_node_in_form`].
    ///
    /// # Errors
    ///
    /// As [`Self::open_subpath`], with [`EditError::FormLeafOutOfRange`].
    pub fn open_subpath_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        node_index: usize,
    ) -> Result<FormSurgeryOutcome, EditError> {
        pdfcer_vector::verbs::nodes::open_subpath_in_form(
            &mut *self.session,
            page_index,
            leaf_index,
            node_index,
        )
        .map_err(EditError::from)
    }

    /// **Whether [`Self::extend_path`] would accept node `node_index`**, asked
    /// before the operator draws (pdfcer-gui request G295). Stages nothing.
    ///
    /// # Errors
    ///
    /// The refusal [`Self::extend_path`] would return for this node:
    /// `SubpathClosed`, `NotAnEndNode`, `SubpathStartsImplicitly`,
    /// `NodeOutOfRange`, `ObjectOutOfRange`, `NotAPath`, `DegenerateCtm` or
    /// `MalformedOperand` inside [`EditError::VectorEdit`], or a page,
    /// contents, encryption or certification guard. The segment refusals
    /// (`NoSegmentsGiven`, `NonFinitePoint`) are about the run, not the node,
    /// and are never returned.
    pub fn can_extend_path(
        &mut self,
        page_index: usize,
        object_index: usize,
        node_index: usize,
    ) -> Result<(), EditError> {
        pdfcer_vector::verbs::nodes::can_extend_path(
            &mut *self.session,
            page_index,
            object_index,
            node_index,
        )
        .map_err(EditError::from)
    }

    /// **Whether [`Self::open_subpath`] would accept node `node_index`**.
    /// Stages nothing.
    ///
    /// # Errors
    ///
    /// The refusal [`Self::open_subpath`] would return, `SubpathAlreadyOpen`
    /// included.
    pub fn can_open_subpath(
        &mut self,
        page_index: usize,
        object_index: usize,
        node_index: usize,
    ) -> Result<(), EditError> {
        pdfcer_vector::verbs::nodes::can_open_subpath(
            &mut *self.session,
            page_index,
            object_index,
            node_index,
        )
        .map_err(EditError::from)
    }

    /// [`Self::can_extend_path`] for a path inside a form XObject.
    ///
    /// # Errors
    ///
    /// As [`Self::can_extend_path`], with [`EditError::FormLeafOutOfRange`].
    pub fn can_extend_path_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        node_index: usize,
    ) -> Result<(), EditError> {
        pdfcer_vector::verbs::nodes::can_extend_path_in_form(
            &mut *self.session,
            page_index,
            leaf_index,
            node_index,
        )
        .map_err(EditError::from)
    }

    /// [`Self::can_open_subpath`] for a path inside a form XObject.
    ///
    /// # Errors
    ///
    /// As [`Self::can_open_subpath`], with [`EditError::FormLeafOutOfRange`].
    pub fn can_open_subpath_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        node_index: usize,
    ) -> Result<(), EditError> {
        pdfcer_vector::verbs::nodes::can_open_subpath_in_form(
            &mut *self.session,
            page_index,
            leaf_index,
            node_index,
        )
        .map_err(EditError::from)
    }
}
