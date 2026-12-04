//! Moving, rotating and vertex edits of ce dimensions on [`DimensionsMut`].

use super::DimensionsMut;
use crate::edit::*;

impl DimensionsMut<'_> {
    /// **Move a ce dimension** by a page-space `(dx, dy)`, as one undoable
    /// command (Pass 25.5).
    ///
    /// Translates the stored geometry and regenerates the annotation and its
    /// baked `/AP` from it. The measured VALUE is unchanged — a translation
    /// preserves every distance — so the label reads the same before and
    /// after; what moves is where the dimension sits on the page.
    ///
    /// # Why regeneration rather than patching `/Rect`
    ///
    /// A ce dimension's appearance is baked at absolute coordinates:
    /// leader lines, ticks, arrowheads and the label are all drawn into the
    /// `/AP` stream in the annotation's own space. Nudging `/Rect` alone would
    /// slide the box and leave the drawing inside it exactly where it was —
    /// visibly wrong at the first pixel. `author_dimension` is pure and
    /// deterministic precisely so it can be re-run (`add_dimension` records
    /// the `annot`/`ap` handles "so a later scale change can regenerate"), and
    /// this is the first caller to take it up on that.
    ///
    /// # What is preserved
    ///
    /// The regenerated annotation starts from the EXISTING dictionary and
    /// overwrites only the keys authoring owns (`/Rect`, `/L`, `/Contents`,
    /// `/C`, `/Measure`). `/P`, `/OC`, `/F`, and any key another product
    /// added survive untouched — the round-trip discipline applied inside a
    /// dictionary rather than across a file.
    ///
    /// # Errors
    ///
    /// [`EditError::DimensionNotFound`] for an unknown id or one never wired
    /// into a document; [`EditError::AnnotationLocked`] when its annotation is
    /// locked (Table 165 bit 8); plus the usual encryption /
    /// enforced-certification guards. Every refusal happens before any
    /// mutation (rule 4).
    pub fn move_dimension(
        &mut self,
        dimension: DimensionId,
        dx: f64,
        dy: f64,
    ) -> Result<(), EditError> {
        if crate::encryption_gate::forbids(
            &self.session.core.base,
            &[PermissionBit::ModifyContents],
        ) {
            return Err(EditError::DocumentEncrypted);
        }
        self.session.check_certification()?;

        self.session.check_dimension_sidecar()?;
        let mut model = self.session.read_dimension_model();
        let record = model
            .dimension(dimension)
            .ok_or(EditError::DimensionNotFound { id: dimension.0 })?;
        self.session.refuse_locked_dimension(record.annot)?;
        // `.clone()` — `translated` consumes its receiver and `record` is a
        // borrow of the model (`DimensionKind` is not `Copy` since
        // `Pass 107.0`).
        let moved = record.kind.clone().translated(dx, dy);
        if let Some(d) = model.dimension_mut(dimension) {
            d.kind = moved;
        }

        let (ids, followed) = self.session.follow_anchors(&mut model, dimension);
        let mut objects = self.session.regenerate_dimension_writes(&model, &ids)?;
        objects.push(self.session.catalog_dimension_write(&model)?);
        self.session.commit(Command {
            kind: CommandKind::MoveDimension,
            objects,
            removals: Vec::new(),
            trailer: None,
        });
        self.session.anchor_report = followed;
        Ok(())
    }

    /// Rotate a whole ce dimension about `pivot` by `degrees` anticlockwise
    /// (`Pass 159.0`).
    ///
    /// # The measured value is UNCHANGED, by construction
    ///
    /// A rotation preserves every distance and angle, so the number stays
    /// identical — not because pdfcer decided to hold it, but because there is
    /// nothing to change. That is what makes this a legitimate drafting
    /// operation, and it is why the outcome reports the label rather than a
    /// before/after pair: there is no "after".
    ///
    /// **Scaling a ce dimension is deliberately NOT offered**, and this is
    /// the decision worth reading before someone adds it. It has no honest
    /// reading: either the value stays fixed while the geometry grows, so the
    /// dimension lies about the drawing, or both change, so nothing was
    /// measured and the operator has drawn a number instead of taking one.
    /// The operation actually wanted is [`crate::edit::DimensionsMut::set_group_scale`], which
    /// changes the measurement RATIO and already ships. Project rule 15's
    /// distinction is exactly this — a ce dimension's text IS its measurement.
    ///
    /// # The `AxisConstraint` decision, which is the only judgement here
    ///
    /// A `Linear` dimension may be constrained to `Horizontal` or `Vertical`.
    /// Rotate it 30° and that constraint can no longer describe what is drawn.
    /// Three options existed and two are wrong:
    ///
    /// * **Refuse** — makes rotation impossible for the most common
    ///   constrained dimensions, which is most of a CAD drawing.
    /// * **Keep the constraint** — the drawn line and its own stated
    ///   constraint then disagree, which is worse than either alone and
    ///   invisible until something regenerates from the constraint.
    /// * **Relax to `AxisConstraint::Aligned` and SAY SO** — preserves
    ///   exactly what is on the page, and `Aligned` is precisely the honest
    ///   description of a line that follows its own picked points.
    ///
    /// The third ships. [`DimensionRotate::constraint_relaxed`] reports it,
    /// and a rotation by a multiple of 360° leaves the constraint alone
    /// because nothing moved.
    ///
    /// # Errors
    ///
    /// [`EditError::DocumentEncrypted`], the certification gate, the
    /// dimension-sidecar check, and a non-finite angle.
    pub fn rotate_dimension(
        &mut self,
        dimension: DimensionId,
        pivot: (f64, f64),
        degrees: f64,
    ) -> Result<DimensionRotate, EditError> {
        if crate::encryption_gate::forbids(
            &self.session.core.base,
            &[PermissionBit::ModifyContents],
        ) {
            return Err(EditError::DocumentEncrypted);
        }
        self.session.check_certification()?;
        if !degrees.is_finite() {
            return Err(EditError::ResizeFactorInvalid {
                axis: "degrees",
                value: degrees,
            });
        }
        self.session.check_dimension_sidecar()?;
        let mut model = self.session.read_dimension_model();

        let radians = degrees.to_radians();
        let pivot_pt = crate::vector::geometry::Point::new(pivot.0, pivot.1);

        // A whole number of turns changes nothing, so it must not relax a
        // constraint either -- the relaxation exists to keep the constraint
        // honest about the geometry, and here the geometry is where it was.
        let is_full_turn = (degrees % 360.0).abs() < 1e-9;

        // `.clone()` for the same reason `move_dimension` gives: `rotated`
        // consumes its receiver and `record` is a borrow of the model.
        let record = model
            .dimension(dimension)
            .ok_or(EditError::DimensionNotFound { id: dimension.0 })?;
        let mut rotated = record.kind.clone().rotated(pivot_pt, radians);

        let mut constraint_relaxed = false;
        if !is_full_turn
            && let crate::dimension::DimensionKind::Linear { constraint, .. } = &mut rotated
            && !matches!(constraint, crate::vector::snap::AxisConstraint::Aligned)
        {
            *constraint = crate::vector::snap::AxisConstraint::Aligned;
            constraint_relaxed = true;
        }
        if let Some(d) = model.dimension_mut(dimension) {
            d.kind = rotated;
        }

        let (ids, followed) = self.session.follow_anchors(&mut model, dimension);
        let mut objects = self.session.regenerate_dimension_writes(&model, &ids)?;
        objects.push(self.session.catalog_dimension_write(&model)?);
        self.session.commit(Command {
            kind: CommandKind::RotateDimension,
            objects,
            removals: Vec::new(),
            trailer: None,
        });
        self.session.anchor_report = followed;

        Ok(DimensionRotate {
            dimension,
            degrees,
            constraint_relaxed,
        })
    }

    /// **Move one vertex** of a ce dimension by a page-space `(dx, dy)`, as
    /// one undoable command (`Pass 107.0`).
    ///
    /// # This RE-MEASURES, and that is the whole point
    ///
    /// [`crate::edit::DimensionsMut::move_dimension`] translates every point together, so it cannot
    /// change any distance — a rigid motion preserves them all.
    /// [`crate::edit::DimensionsMut::place_dimension`] writes only fields the value function does
    /// not read, so it cannot change the number either. This verb is the
    /// first ce-dimension operation that deliberately changes what a ce
    /// dimension MEASURES, because the operator asked for exactly that:
    ///
    /// > *"I want to be able to edit the endpoints of the lines to adjust the
    /// > shape."* — Ken, 2026-08-20
    ///
    /// Decision 022 §4.2's objection to silent re-measurement does not bite
    /// here, and it is worth saying why rather than leaving it to inference:
    /// that argument is about an operation whose PURPOSE is something else
    /// quietly moving the number as a side effect. Here the number moving IS
    /// the operation, the operator is dragging the geometry that produces it,
    /// and [`VertexOutcome`] carries the before and after labels so the shell
    /// can state the change off-canvas (project rule 4 — the inference is
    /// disclosed, and nothing is marked on the page).
    ///
    /// # It cannot refuse for a shape reason, and the shell may rely on that
    ///
    /// The consuming shell asked whether this can refuse — a self-intersecting
    /// shape, a zero-length segment — so it could decide whether its drag
    /// preview may be drawn. **It cannot**, and that is a ruling rather than
    /// an omission:
    ///
    /// - A **self-intersecting** polyline has a perfectly well-defined total
    ///   length, and a figure-eight is a real fence run. Refusing it would
    ///   refuse a shape the operator can see and meant to draw.
    /// - A **zero-length segment** contributes 0.0 to a sum. It is invisible
    ///   rather than wrong, and it disappears the moment the vertex is dragged
    ///   again.
    ///
    /// So the only refusals are structural — an unknown id, a kind with no
    /// vertices, an index that names nothing, a coordinate that is not a
    /// usable page value — and every one of them is knowable BEFORE the drag
    /// starts. **The drag preview may always be drawn.** The one exception is
    /// a centre line, whose ends may not coincide
    /// ([`EditError::CentreGeometryDegenerate`]): a zero-length centre line
    /// has no direction to draw along.
    ///
    /// # Which kinds accept it, and one that was NOT asked for
    ///
    /// [`DimensionKind::Perimeter`](crate::dimension::DimensionKind::Perimeter)
    /// obviously, at any index. **[`DimensionKind::Linear`](crate::dimension::DimensionKind::Linear)
    /// also**, at index 0 (`a`) or 1 (`b`) — and that was not in the request.
    /// It is included because a linear ce dimension's picked points have been
    /// un-editable since `Pass 12.M2`: an operator who mis-picked one end had
    /// to delete the ce dimension and draw it again, losing its id, its group
    /// and its placement. The request's own framing is what argues for it —
    /// its author wrote that page labels and named destinations *"are not a
    /// separate feature, they are the missing members of ONE feature"*, and
    /// their operator's ruling was that *"not adding such things just because
    /// they weren't explicitly asked for is how we end up with partially
    /// finished features."* An endpoint edit for the kind that has endpoints
    /// is the same shape of gap, one variant over.
    ///
    /// The axis constraint is untouched, so moving one end of a Horizontal
    /// dimension re-measures the new horizontal span and keeps the line
    /// horizontal — the constraint is the operator's earlier decision, and a
    /// drag is not a request to revoke it.
    ///
    /// **[`DimensionKind::CentreLine`](crate::dimension::DimensionKind::CentreLine)**
    /// too (`Pass 768.0`), at index 0 (`a`) or 1 (`b`), with its labels
    /// empty. A standalone centre mark has no vertices; it is edited through
    /// [`crate::edit::DimensionsMut::set_centre_mark`].
    ///
    /// # Errors
    ///
    /// [`EditError::DimensionNotFound`], [`EditError::DimensionHasNoVertices`]
    /// (circular/angular/centre mark), [`EditError::VertexIndexOutOfRange`],
    /// [`EditError::VertexNotPlaceable`],
    /// [`EditError::CentreGeometryDegenerate`] (a centre line's ends would
    /// coincide), plus the encryption,
    /// enforced-certification and newer-sidecar guards every ce-dimension
    /// mutation carries. Every refusal happens before any mutation.
    pub fn move_dimension_vertex(
        &mut self,
        dimension: DimensionId,
        index: usize,
        dx: f64,
        dy: f64,
    ) -> Result<VertexOutcome, EditError> {
        self.session
            .apply_vertex_edit(dimension, VertexEdit::Move { index, dx, dy })
    }

    /// **Insert a vertex** into a perimeter ce dimension, immediately after
    /// `after`, as one undoable command (`Pass 107.0`).
    ///
    /// This is what a right-click on a segment offers — *"add a point here"* —
    /// so `after` is the index of that segment's FIRST vertex, and the new
    /// vertex lands between it and the next one.
    ///
    /// # The closing segment is addressable, which is why `after` may be the
    /// last index
    ///
    /// On a CLOSED perimeter the segment from the last vertex back to the
    /// first is a real segment, drawn and measured like any other, so a
    /// right-click on it must be able to add a point. `after == len - 1`
    /// appends, which is exactly the point on that segment. On an OPEN path
    /// the same call extends the path past its end — also correct, and the
    /// same gesture an operator would expect from clicking beyond the last
    /// vertex.
    ///
    /// # Errors
    ///
    /// [`EditError::DimensionNotFound`],
    /// [`EditError::DimensionVertexCountFixed`] (a linear ce dimension or a
    /// centre line is structurally two points),
    /// [`EditError::DimensionHasNoVertices`],
    /// [`EditError::VertexIndexOutOfRange`],
    /// [`EditError::VertexNotPlaceable`], plus the usual guards.
    pub fn insert_dimension_vertex(
        &mut self,
        dimension: DimensionId,
        after: usize,
        at: Point,
    ) -> Result<VertexOutcome, EditError> {
        self.session
            .apply_vertex_edit(dimension, VertexEdit::Insert { after, at })
    }

    /// **Remove a vertex** from a perimeter ce dimension, as one undoable
    /// command (`Pass 107.0`).
    ///
    /// What a right-click on a vertex offers. Refuses rather than leaving a
    /// degenerate record: an open path keeps at least two vertices, a closed
    /// one at least three (see [`EditError::PerimeterWouldBeDegenerate`]).
    ///
    /// A shell should grey the menu item from [`Dimensions::vertex_edit_preview`]
    /// rather than catch the error — the `adopt_widget` lesson, in the
    /// requester's own words: *"a verb with no preflight makes the UI find out
    /// by pressing."*
    ///
    /// # Errors
    ///
    /// [`EditError::DimensionNotFound`],
    /// [`EditError::DimensionVertexCountFixed`],
    /// [`EditError::DimensionHasNoVertices`],
    /// [`EditError::VertexIndexOutOfRange`],
    /// [`EditError::PerimeterWouldBeDegenerate`], plus the usual guards.
    pub fn remove_dimension_vertex(
        &mut self,
        dimension: DimensionId,
        index: usize,
    ) -> Result<VertexOutcome, EditError> {
        self.session
            .apply_vertex_edit(dimension, VertexEdit::Remove { index })
    }
}
