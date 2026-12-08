//! Moving and deleting path nodes, handles and subpaths inside a form XObject.

use super::NodesMut;
use crate::edit::*;

impl NodesMut<'_> {
    /// **Drag one node of a path INSIDE a form XObject** — the form-scoped
    /// twin of [`Self::move_node`] (`Pass 188.0`).
    ///
    /// `leaf_index` indexes
    /// [`PageObjects::leaves`](crate::vector::PageObjects::leaves) for
    /// `page_index`, which is what
    /// [`hit_test_point_deep`](crate::vector::hit_test_point_deep) already
    /// hands a shell. `to` is a **page-space** point, exactly as it is for the
    /// page verb — the conversion into the form's own coordinate space happens
    /// inside, from the leaf's recorded placement matrix.
    ///
    /// # Read [`FormSurgeryOutcome::invocations`] before showing success
    ///
    /// A form is one set of bytes and may be drawn many times. This edit
    /// changed all of them, and the outcome says how many. That is the
    /// disclosure decision 076 requires; [`EditSession::unshare_form`] is the option
    /// beside it, not a precondition.
    ///
    /// # Errors
    ///
    /// [`EditError::FormLeafOutOfRange`], [`EditError::DocumentEncrypted`], a
    /// certification refusal, or the planner's own refusal (a non-path object,
    /// a node index out of range, a degenerate CTM).
    pub fn move_node_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        node_index: usize,
        to: crate::vector::Point,
    ) -> Result<FormSurgeryOutcome, EditError> {
        let this = &mut *self.session;
        this.form_surgery_inner(
            CommandKind::MoveNode,
            page_index,
            leaf_index,
            |stream, model, object_index| {
                let path = EditSession::leaf_as_path(model, object_index)?;
                Ok(crate::vector::plan_move_node(stream, path, node_index, to)?)
            },
        )
    }

    /// **Drag a multi-node selection inside a form XObject** — the form-scoped
    /// twin of [`Self::move_nodes`] (`Pass 188.0`).
    ///
    /// One command, one undo entry, whatever the selection size (`R179`).
    ///
    /// # Errors
    ///
    /// As [`Self::move_node_in_form`], plus the planner's duplicate-node and
    /// empty-move refusals.
    pub fn move_nodes_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        moves: &[(usize, crate::vector::Point)],
    ) -> Result<FormSurgeryOutcome, EditError> {
        let this = &mut *self.session;
        this.form_surgery_inner(
            CommandKind::MoveNode,
            page_index,
            leaf_index,
            |stream, model, object_index| {
                let path = EditSession::leaf_as_path(model, object_index)?;
                Ok(crate::vector::plan_move_nodes(stream, path, moves)?)
            },
        )
    }

    /// **Drag a Bézier handle inside a form XObject** — the form-scoped twin
    /// of [`Self::move_handle`] (`Pass 188.0`).
    ///
    /// This is what makes a curve inside a title block or a CAD view actually
    /// reshapeable: [`Self::move_node_in_form`] can only move points the curve
    /// passes through.
    ///
    /// # Errors
    ///
    /// As [`Self::move_node_in_form`].
    pub fn move_handle_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        node_index: usize,
        handle: crate::vector::Handle,
        to: crate::vector::Point,
    ) -> Result<FormSurgeryOutcome, EditError> {
        let this = &mut *self.session;
        this.form_surgery_inner(
            CommandKind::MoveHandle,
            page_index,
            leaf_index,
            |stream, model, object_index| {
                let path = EditSession::leaf_as_path(model, object_index)?;
                Ok(crate::vector::plan_move_handle(
                    stream, path, node_index, handle, to,
                )?)
            },
        )
    }

    /// **Translate one subpath inside a form XObject** — the form-scoped twin
    /// of [`Self::move_subpath`] (`Pass 188.0`).
    ///
    /// The verb that matters most on CAD output, and the measurement says so:
    /// a SolidWorks view arrives as ONE path object holding 1,194 subpaths, so
    /// "move that line" is a subpath move and nothing else will do.
    ///
    /// `dx`/`dy` are a **page-space** delta.
    ///
    /// # Errors
    ///
    /// As [`Self::move_node_in_form`], plus a subpath index out of range.
    pub fn move_subpath_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        subpath_index: usize,
        dx: f64,
        dy: f64,
    ) -> Result<FormSurgeryOutcome, EditError> {
        let this = &mut *self.session;
        this.form_surgery_inner(
            CommandKind::MoveSubpath,
            page_index,
            leaf_index,
            |stream, model, object_index| {
                let path = EditSession::leaf_as_path(model, object_index)?;
                Ok(crate::vector::plan_move_subpath(
                    stream,
                    path,
                    subpath_index,
                    dx,
                    dy,
                )?)
            },
        )
    }

    /// **Delete one subpath inside a form XObject** — the form-scoped twin of
    /// [`Self::delete_subpath`] (`G017`, second row).
    ///
    /// The delete half of [`Self::move_subpath_in_form`]; see
    /// [`EditSession::delete_text_run_in_form`] for why the pair had to arrive
    /// together.
    ///
    /// # Errors
    ///
    /// As [`Self::move_subpath_in_form`], with the subpath-delete refusals in
    /// place of the move ones.
    pub fn delete_subpath_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        subpath_index: usize,
    ) -> Result<FormSurgeryOutcome, EditError> {
        let this = &mut *self.session;
        this.form_surgery_inner(
            CommandKind::DeleteSubpath,
            page_index,
            leaf_index,
            |stream, model, object_index| {
                let path = EditSession::leaf_as_path(model, object_index)?;
                Ok(crate::vector::plan_delete_subpath(
                    stream,
                    path,
                    subpath_index,
                )?)
            },
        )
    }

    /// **Delete one anchor inside a form XObject** — the form-scoped twin of
    /// [`Self::delete_node`] (`G017`, second row).
    ///
    /// The delete half of [`Self::move_node_in_form`]; see
    /// [`EditSession::delete_text_run_in_form`] for why the pair had to arrive
    /// together.
    ///
    /// # Errors
    ///
    /// As [`Self::move_node_in_form`], with the node-delete refusals in place
    /// of the move ones.
    pub fn delete_node_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        node_index: usize,
    ) -> Result<FormSurgeryOutcome, EditError> {
        let this = &mut *self.session;
        this.form_surgery_inner(
            CommandKind::DeleteNode,
            page_index,
            leaf_index,
            |stream, model, object_index| {
                let path = EditSession::leaf_as_path(model, object_index)?;
                Ok(crate::vector::plan_delete_node(stream, path, node_index)?)
            },
        )
    }
}
