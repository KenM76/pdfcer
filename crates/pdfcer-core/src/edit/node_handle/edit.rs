//! Moving and deleting path nodes, control handles and subpaths.

use super::NodesMut;
use crate::edit::*;

impl NodesMut<'_> {
    /// **Delete one anchor** of the path object at paint-order `object_index`
    /// on page `page_index`, as one undoable command (Pass 36.1).
    ///
    /// Content-stream surgery via [`crate::vector::plan_delete_node`]: the one
    /// segment operator that produced the anchor is excised — or, when the
    /// anchor is its subpath's first, the following operator is rewritten into
    /// the new `m` — and every other object stays byte-verbatim (R46/§5.7
    /// named exception). Lands as one [`CommandKind::DeleteNode`]; undo
    /// restores the byte-identical pre-delete stream.
    ///
    /// `node_index` is the anchor's 0-based index in decomposition order, the
    /// same numbering [`Self::move_node`] takes.
    ///
    /// # Errors
    ///
    /// [`EditError::VectorEdit`] wrapping
    /// [`NodeOutOfRange`](crate::vector::VectorEditError::NodeOutOfRange),
    /// [`NodeDeleteWouldEmptySubpath`](crate::vector::VectorEditError::NodeDeleteWouldEmptySubpath),
    /// [`NodeDeleteRectangleCorner`](crate::vector::VectorEditError::NodeDeleteRectangleCorner),
    /// [`NodeDeleteImplicitStart`](crate::vector::VectorEditError::NodeDeleteImplicitStart)
    /// or [`ClippingPath`](crate::vector::VectorEditError::ClippingPath);
    /// `NotAPath` for a text/image target; plus
    /// [`EditError::PageOutOfRange`], [`EditError::VectorEditNoContents`],
    /// [`EditError::VectorEditContent`], [`EditError::DocumentEncrypted`], or
    /// [`EditError::CertificationForbidsChange`]. Every refusal happens before
    /// any mutation (rule 4).
    ///
    /// # Returns
    ///
    /// The operator-facing [disclosures](crate::vector::PlannedEdit::disclosures)
    /// the surgery owes — non-empty when a **curve** was discarded along with
    /// the point, which is a shape change the operator cannot reverse by
    /// re-adding a point. Rule 4 forbids letting them find that out from a
    /// diff, so the caller must surface these.
    pub fn delete_node(
        &mut self,
        page_index: usize,
        object_index: usize,
        node_index: usize,
    ) -> Result<Vec<String>, EditError> {
        let this = &mut *self.session;
        this.vector_surgery(CommandKind::DeleteNode, page_index, |stream, model| {
            let count = model.objects.len();
            let obj = model.objects.get(object_index).ok_or(
                crate::vector::VectorEditError::ObjectOutOfRange {
                    index: object_index,
                    count,
                },
            )?;
            let path = vector_object_as_path(obj, object_index)?;
            Ok(crate::vector::plan_delete_node(stream, path, node_index)?)
        })
    }

    /// **Delete one subpath** of the path object at paint-order `object_index`
    /// on page `page_index`, as one undoable command (Pass 25.2).
    ///
    /// # Why this is not just `delete_object` with a smaller target
    ///
    /// A CAD producer commonly emits an entire drawing view as a single path
    /// object — measured on a real SolidWorks export, one stroked path with
    /// 1194 subpaths covering a whole isometric view. On such a file
    /// [`EditSession::delete_object`] can only remove the entire view, and an
    /// operator asking to delete "this line" means one of its subpaths. This
    /// is that operation.
    ///
    /// `subpath_index` is into the object's subpaths in **decomposition
    /// order** — the same order [`crate::vector::hit_test_subpaths`] returns
    /// indices in, so a subpath picked by a click can be handed straight here.
    /// The planner re-derives the subpaths from the operator bytes and refuses
    /// if the counts disagree, so an index can never silently name a different
    /// line from the one that was picked.
    ///
    /// Content-stream surgery via [`crate::vector::plan_delete_subpath`]: only
    /// the edited stream is re-emitted; every other object in the file stays
    /// byte-verbatim (R46/§5.7 named exception). Lands as one
    /// [`CommandKind::DeleteSubpath`]; undo restores the byte-identical
    /// pre-delete stream.
    ///
    /// **Deleting the only subpath deletes the object**, because a painting
    /// operator with no path is not a smaller object — it is meaningless.
    ///
    /// # Errors
    ///
    /// [`EditError::VectorEdit`] wrapping
    /// [`SubpathOutOfRange`](crate::vector::VectorEditError::SubpathOutOfRange),
    /// [`ClippingPath`](crate::vector::VectorEditError::ClippingPath) (deleting
    /// part of a clip would change what OTHER content is visible — refused
    /// under rule 4), or
    /// [`SubpathStructureMismatch`](crate::vector::VectorEditError::SubpathStructureMismatch);
    /// [`EditError::VectorEdit`] with `NotAPath` for a text/image target; plus
    /// [`EditError::PageOutOfRange`], [`EditError::VectorEditNoContents`],
    /// [`EditError::VectorEditContent`],
    /// [`EditError::DocumentEncrypted`], or
    /// [`EditError::CertificationForbidsChange`]. Every refusal happens before
    /// any mutation (rule 4).
    ///
    /// # Returns
    ///
    /// The operator-facing [disclosures](crate::vector::PlannedEdit::disclosures)
    /// the surgery owes — **empty** unless it had to change the *form* of an
    /// operator to express the request (expanding an `re` rectangle whose
    /// corner was dragged out of square, materializing the `m` an
    /// implicitly-started subpath never had). The caller must surface them:
    /// the drawing is unchanged but the bytes are not recoverable by
    /// reversing the gesture, and rule 4 forbids letting the operator find
    /// that out from a diff.
    pub fn delete_subpath(
        &mut self,
        page_index: usize,
        object_index: usize,
        subpath_index: usize,
    ) -> Result<Vec<String>, EditError> {
        let this = &mut *self.session;
        this.vector_surgery(CommandKind::DeleteSubpath, page_index, |stream, model| {
            let count = model.objects.len();
            let obj = model.objects.get(object_index).ok_or(
                crate::vector::VectorEditError::ObjectOutOfRange {
                    index: object_index,
                    count,
                },
            )?;
            let path = vector_object_as_path(obj, object_index)?;
            Ok(crate::vector::plan_delete_subpath(
                stream,
                path,
                subpath_index,
            )?)
        })
    }

    /// **Move one subpath** of the path object at paint-order `object_index`
    /// on page `page_index` by a page-space `(dx, dy)`, as one undoable
    /// command (Pass 28.0).
    ///
    /// The companion to [`Self::delete_subpath`], and the operation the
    /// roadmap has owed since Pass 25.2: on a CAD export where one path object
    /// holds a whole drawing view, moving "this line" means moving one of its
    /// subpaths, not the view.
    ///
    /// `subpath_index` is into the object's subpaths in decomposition order —
    /// the order [`crate::vector::hit_test_subpaths`] returns.
    ///
    /// # Errors
    ///
    /// [`EditError::VectorEdit`] wrapping `SubpathOutOfRange`, `ImplicitNode`
    /// (a subpath whose start is inherited rather than written cannot be
    /// translated without tearing it), `MalformedOperand` or `DegenerateCtm`;
    /// plus the page/encryption/certification guards.
    ///
    /// # Returns
    ///
    /// The operator-facing [disclosures](crate::vector::PlannedEdit::disclosures)
    /// the surgery owes — **empty** unless it had to change the *form* of an
    /// operator to express the request (expanding an `re` rectangle whose
    /// corner was dragged out of square, materializing the `m` an
    /// implicitly-started subpath never had). The caller must surface them:
    /// the drawing is unchanged but the bytes are not recoverable by
    /// reversing the gesture, and rule 4 forbids letting the operator find
    /// that out from a diff.
    pub fn move_subpath(
        &mut self,
        page_index: usize,
        object_index: usize,
        subpath_index: usize,
        dx: f64,
        dy: f64,
    ) -> Result<Vec<String>, EditError> {
        let this = &mut *self.session;
        this.vector_surgery(CommandKind::MoveSubpath, page_index, |stream, model| {
            let count = model.objects.len();
            let obj = model.objects.get(object_index).ok_or(
                crate::vector::VectorEditError::ObjectOutOfRange {
                    index: object_index,
                    count,
                },
            )?;
            let path = vector_object_as_path(obj, object_index)?;
            Ok(crate::vector::plan_move_subpath(
                stream,
                path,
                subpath_index,
                dx,
                dy,
            )?)
        })
    }

    /// **Drag** the anchor node `node_index` of the path object at paint-order
    /// `object_index` on page `page_index` to the page-space point `to`, as
    /// one undoable command (decision 011 §2.5 operation 3).
    ///
    /// Content-stream surgery via [`crate::vector::plan_move_node`]: exactly
    /// one coordinate pair (the anchor of an `m`/`l`/`c`/`v`/`y` operator) is
    /// rewritten (the target is mapped from page space to the object's user
    /// space by its CTM's affine inverse); adjacent Bézier control points are
    /// left in place (handle editing is a named fast-follow). `node_index` is
    /// into the object's anchors in **decomposition order** (the order
    /// [`crate::vector::PathObject::page_subpaths`]'
    /// [`Subpath::anchors`](crate::vector::Subpath::anchors) flatten to, and
    /// the count [`crate::vector::anchor_count`] reports). Only the one edited
    /// operator's bytes change; every other object stays byte-verbatim. Lands
    /// as one [`CommandKind::MoveNode`]; undo restores the byte-identical
    /// pre-drag stream.
    ///
    /// # Errors
    ///
    /// [`EditError::VectorEdit`] (out-of-range object/node, non-path target,
    /// an `re`-rectangle corner or an implicit `h`-reopened start that cannot
    /// be node-edited, singular CTM), [`EditError::PageOutOfRange`],
    /// [`EditError::VectorEditNoContents`], [`EditError::VectorEditContent`],
    /// [`EditError::DocumentEncrypted`],
    /// or [`EditError::CertificationForbidsChange`]. Every refusal happens
    /// before any mutation (rule 4).
    ///
    /// # Returns
    ///
    /// The operator-facing [disclosures](crate::vector::PlannedEdit::disclosures)
    /// the surgery owes — **empty** unless it had to change the *form* of an
    /// operator to express the request (expanding an `re` rectangle whose
    /// corner was dragged out of square, materializing the `m` an
    /// implicitly-started subpath never had). The caller must surface them:
    /// the drawing is unchanged but the bytes are not recoverable by
    /// reversing the gesture, and rule 4 forbids letting the operator find
    /// that out from a diff.
    pub fn move_node(
        &mut self,
        page_index: usize,
        object_index: usize,
        node_index: usize,
        to: crate::vector::Point,
    ) -> Result<Vec<String>, EditError> {
        let this = &mut *self.session;
        this.vector_surgery(CommandKind::MoveNode, page_index, |stream, model| {
            let count = model.objects.len();
            let obj = model.objects.get(object_index).ok_or(
                crate::vector::VectorEditError::ObjectOutOfRange {
                    index: object_index,
                    count,
                },
            )?;
            let path = vector_object_as_path(obj, object_index)?;
            Ok(crate::vector::plan_move_node(stream, path, node_index, to)?)
        })
    }

    /// **Drag a multi-node SELECTION** — move every named anchor of one path
    /// object to its own target, as ONE undoable command.
    ///
    /// `moves` pairs an anchor index (decomposition order, same as
    /// [`Self::move_node`]) with its page-space destination. Typically a
    /// front end computes these as *"every selected node, plus the drag
    /// delta"*, but nothing here requires the targets be a rigid
    /// translation — each node goes exactly where it is told.
    ///
    /// # The obligation this discharges, and why a loop could not
    ///
    /// The GUI has had a multi-node selection set since `Pass 41.0` and no
    /// way to move it. `Pass 41.0`'s own note said an N-call
    /// [`Self::move_node`] loop was refused because it would break
    /// one-gesture-one-undo — N entries on the undo stack for one drag.
    ///
    /// That is the visible reason. The **correctness** reason is stronger:
    /// all four corners of an `re` rectangle are described by the same four
    /// operands of the same operator, so the second call of a loop would
    /// plan against byte offsets the first call had already replaced. Two
    /// corners of a rectangle is an ordinary selection. See
    /// [`crate::vector::plan_move_nodes`] for the bucket-by-operator
    /// mechanism that makes it correct.
    ///
    /// # Errors
    ///
    /// [`EditError::VectorEdit`] — including
    /// [`EmptyMove`](crate::vector::VectorEditError::EmptyMove) and
    /// [`DuplicateNodeInMove`](crate::vector::VectorEditError::DuplicateNodeInMove),
    /// both refused rather than absorbed — plus the object/node range,
    /// non-path-target and singular-CTM refusals [`Self::move_node`] raises,
    /// and [`EditError::PageOutOfRange`],
    /// [`EditError::VectorEditNoContents`], [`EditError::VectorEditContent`],
    /// [`EditError::DocumentEncrypted`],
    /// [`EditError::CertificationForbidsChange`]. Every refusal happens
    /// before any mutation (rule 4).
    ///
    /// # Returns
    ///
    /// The same [disclosures](crate::vector::PlannedEdit::disclosures)
    /// [`Self::move_node`] returns, **de-duplicated**: a drag that expands
    /// three rectangles says so once, not three times.
    pub fn move_nodes(
        &mut self,
        page_index: usize,
        object_index: usize,
        moves: &[(usize, crate::vector::Point)],
    ) -> Result<Vec<String>, EditError> {
        let this = &mut *self.session;
        this.vector_surgery(CommandKind::MoveNode, page_index, |stream, model| {
            let count = model.objects.len();
            let obj = model.objects.get(object_index).ok_or(
                crate::vector::VectorEditError::ObjectOutOfRange {
                    index: object_index,
                    count,
                },
            )?;
            let path = vector_object_as_path(obj, object_index)?;
            Ok(crate::vector::plan_move_nodes(stream, path, moves)?)
        })
    }

    /// **Drag a Bézier handle** of the path object at paint-order
    /// `object_index` on page `page_index`: move one control point of node
    /// `node_index` to the page-space point `to`, leaving the on-curve node
    /// itself exactly where it is (Pass 30.1).
    ///
    /// This is what makes a curve's SHAPE editable. [`Self::move_node`] can
    /// only move points the curve passes THROUGH, so without this the
    /// curvature between two anchors could not be changed at all.
    ///
    /// Content-stream surgery via [`crate::vector::plan_move_handle`]: one
    /// control-point pair is rewritten in place, or — where the segment is a
    /// `v`/`y` whose requested handle is implied by another point
    /// (§8.5.2.1 Table 59) — that segment is re-spelled as the equivalent `c`
    /// so the handle can hold its own value. Either way exactly one operator's
    /// bytes change; every other object stays byte-verbatim. Lands as one
    /// [`CommandKind::MoveHandle`]; undo restores the byte-identical pre-drag
    /// stream.
    ///
    /// # Errors
    ///
    /// [`EditError::VectorEdit`] — including
    /// [`VectorEditError::NoHandleHere`](crate::vector::VectorEditError::NoHandleHere)
    /// when the segment on that side is straight or absent, which is refused
    /// rather than converted (turning a line into a curve is a different
    /// operation and is not inferred from a drag) — plus
    /// [`EditError::PageOutOfRange`], [`EditError::VectorEditNoContents`],
    /// [`EditError::VectorEditContent`], [`EditError::DocumentEncrypted`], or
    /// [`EditError::CertificationForbidsChange`]. Every refusal happens
    /// before any mutation (rule 4).
    ///
    /// # Returns
    ///
    /// The operator-facing [disclosures](crate::vector::PlannedEdit::disclosures)
    /// the surgery owes — **empty** unless a `v`/`y` had to be re-spelled as
    /// `c`. The curve draws identically, but the bytes are not recoverable by
    /// dragging back, and rule 4 forbids letting the operator find that out
    /// from a diff.
    pub fn move_handle(
        &mut self,
        page_index: usize,
        object_index: usize,
        node_index: usize,
        handle: crate::vector::Handle,
        to: crate::vector::Point,
    ) -> Result<Vec<String>, EditError> {
        let this = &mut *self.session;
        this.vector_surgery(CommandKind::MoveHandle, page_index, |stream, model| {
            let count = model.objects.len();
            let obj = model.objects.get(object_index).ok_or(
                crate::vector::VectorEditError::ObjectOutOfRange {
                    index: object_index,
                    count,
                },
            )?;
            let path = vector_object_as_path(obj, object_index)?;
            Ok(crate::vector::plan_move_handle(
                stream, path, node_index, handle, to,
            )?)
        })
    }
}
