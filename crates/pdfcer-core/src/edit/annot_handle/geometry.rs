//! Reshaping annotations: vertices, ink points and strokes.

use crate::edit::*;

impl<'a> AnnotationShapes<'a> {
    /// What [`EditSession::reshape_annotation`] would do, without doing
    /// it — every guard and every refusal, through the same code, and
    /// nothing staged (`Pass 255.0`).
    ///
    /// The preflight a shell uses to decide whether a handle is draggable
    /// or a "delete vertex" item is enabled, and what `pdfcer
    /// annotation-vertex --dry-run` prints. See [`ReshapeForecast`] for
    /// what it can and cannot know.
    ///
    /// # Errors
    ///
    /// Exactly those of [`EditSession::reshape_annotation`] except the
    /// object-allocation ones, which only a write can hit.
    pub fn reshape_annotation_preview(
        self,
        annot_id: ObjId,
        edit: VertexEdit,
    ) -> Result<ReshapeForecast, EditError> {
        self.session
            .reshape_plan(annot_id, edit)
            .map(|p| p.forecast)
    }

    /// What [`AnnotationShapesMut::reshape_ink`] would do, without doing it — every guard and
    /// every refusal, through the same code, and nothing staged
    /// (`Pass 278.0`).
    ///
    /// The preflight a shell uses to decide whether an anchor is draggable,
    /// and — because [`InkForecast::appearance_was_pdfces`] is answered here —
    /// whether to tell the operator that his first drag will straighten a
    /// smoothed stroke somebody else drew.
    ///
    /// # Errors
    ///
    /// Exactly those of [`AnnotationShapesMut::reshape_ink`] except the object-allocation
    /// ones, which only a write can hit.
    pub fn reshape_ink_preview(
        self,
        annot_id: ObjId,
        edit: &InkEdit,
    ) -> Result<InkForecast, EditError> {
        self.session.ink_plan(annot_id, edit).map(|p| p.forecast)
    }
}

impl AnnotationShapesMut<'_> {
    /// Move, insert or remove **one vertex** of an existing markup
    /// annotation, re-baking its appearance from the new geometry
    /// (`pdfcer-gui`: *"I also can't edit or delete nodes of a markup shape
    /// once it is drawn"*).
    ///
    /// # Which subtypes, which operations — the matrix, and where it sits
    /// against Acrobat
    ///
    /// | `/Subtype` | move | insert | remove | floor |
    /// |---|---|---|---|---|
    /// | `/Polygon` (plain or cloudy `/BE`) | yes | yes | yes | 3 |
    /// | `/PolyLine` | yes | yes | yes | 2 |
    /// | `/Line` (incl. arrows) | yes (index 0/1) | refused | refused | — |
    /// | `/Ink` | refused *here* | refused *here* | refused *here* | — (see [`EditSession::reshape_ink`], which does all three by `(stroke, point)`) |
    /// | `/Square`, `/Circle`, text markup | refused | refused | refused | — |
    ///
    /// Polygon/PolyLine insert and remove exceed current Acrobat by design
    /// (parity is a floor). Every refusal is **named**:
    /// [`EditError::GeometryNotReshapable`] carries a reason a shell may show
    /// verbatim.
    ///
    /// # What travels with the reshape
    ///
    /// The `/Vertices` (or `/L`) array, the `/Rect`, and the `/AP` `/N`
    /// stream — all three from **one** bake,
    /// [`annot_author::build_appearance_with`], the same function
    /// [`EditSession::add_markup`] authored the shape with. That is not
    /// tidiness: a revision cloud's scallops are computed from its vertices
    /// by an `/I`-to-geometry mapping the standard never specifies (`Pass
    /// 82.0` invented it), so a second, independent cloud function would
    /// make edit-in-place and delete-and-redraw disagree about the same
    /// shape. Re-using the authoring bake is what keeps them identical.
    /// Consequently a cloudy `/Polygon`'s new `/Rect` is the **full bulged
    /// outline** — it has no `/RD` to record a pre-bulge rectangle (that
    /// key is enumerated only for FreeText, Square/Circle and Caret in
    /// both ISO editions), so the outline is the only rectangle there is.
    ///
    /// `/M` is rewritten only when `modified` is `Some`, verbatim (§12.5.2
    /// admits any string). pdfcer reads no clock; the shell that knows the
    /// time supplies it, and [`AnnotationReshape::mod_date_written`] says
    /// whether it did.
    ///
    /// Everything else in the dictionary survives: `/NM`, `/T`,
    /// `/Contents`, `/RC`, `/IRT`/`/RT`, `/Popup`, `/CreationDate`, `/Subj`,
    /// `/F`, `/P`, `/OC`, `/StructParent`, `/BE`, and `/Measure` — the last
    /// **deliberately not recomputed**; see
    /// [`ReshapeForecast::measure_not_recomputed`].
    ///
    /// # Two lock gates, not one
    ///
    /// `/F` **Locked** (Table 165 bit 8, value 128) refuses the reshape:
    /// its text forbids modifying *"position and size"*, which a vertex
    /// edit is. `/F` **LockedContents** (bit 10, value 512) does **not**:
    /// it guards the comment text, and its own row says it does not
    /// restrict other property changes. Treating either as the other is a
    /// spec-contradicting bug in one direction or the other, so they are
    /// two separate checks and a test pins each.
    ///
    /// # Undo
    ///
    /// One command, [`CommandKind::ReshapeAnnotation`], two objects (the
    /// dictionary and its `/N` stream). Undo puts the previous vertex list,
    /// rectangle and appearance back on an annotation that never lost its
    /// identity.
    ///
    /// # Errors
    ///
    /// - [`EditError::AnnotationNotFound`] — no page's `/Annots` lists it.
    /// - [`EditError::AnnotationIsCeDimension`] — a ce dimension; use
    ///   [`crate::edit::DimensionsMut::move_dimension_vertex`] and its siblings, which
    ///   re-measure.
    /// - [`EditError::AnnotationLocked`] — Table 165 bit 8.
    /// - [`EditError::GeometryNotReshapable`] — the matrix's refusals.
    /// - [`EditError::AnnotationVertexIndexOutOfRange`] — `index` (or
    ///   `after`) names no vertex.
    /// - [`EditError::ReshapeWouldBreachVertexFloor`] — a remove below 3
    ///   (Polygon) or 2 (PolyLine).
    /// - [`EditError::AnnotationVertexNotPlaceable`] — a non-finite result.
    /// - [`EditError::MarkupSpec`] — an unmodelled subtype or unreadable
    ///   geometry (pdfcer will not guess it).
    /// - [`EditError::AppearanceHasStates`], [`EditError::DocumentEncrypted`],
    ///   [`EditError::CertificationForbidsChange`],
    ///   [`EditError::ObjectCreationWouldExposeHiddenObjects`],
    ///   [`EditError::ObjectNumbersExhausted`], [`EditError::NotADictionary`],
    ///   [`EditError::PageTree`] — as for [`EditSession::set_markup_style`].
    pub fn reshape_annotation(
        &mut self,
        annot_id: ObjId,
        edit: VertexEdit,
        modified: Option<&str>,
    ) -> Result<AnnotationReshape, EditError> {
        let plan = self.session.reshape_plan(annot_id, edit)?;
        // Was the appearance on disk one pdfcer would have drawn from the
        // UNMODIFIED geometry? Measured before the reshape is applied, as
        // `set_markup_style` does, and for the same reason.
        let reshape_dash = annot_author::read_border_dash(&self.session.graph(), &plan.current);
        let appearance_was_pdfces = self.session.appearance_matches(
            &plan.current,
            &annot_author::build_appearance_opts(
                &plan.original,
                &annot_author::AppearanceOptions {
                    quad_order: self.session.quad_point_order,
                    dash: reshape_dash.clone(),
                    highlighter: annot_author::is_highlighter(&plan.current),
                },
            )
            .ap_content,
        );
        let mut regen =
            self.session
                .regenerate_markup_appearance(annot_id, &plan.current, plan.authored)?;
        self.session.keep_markup_source_keys(
            &plan.current,
            &mut regen.updated,
            &Default::default(),
        );
        if let Some(m) = modified {
            regen
                .updated
                .insert(Name::from(b"M"), Object::String(m.as_bytes().to_vec()));
        }
        let f = plan.forecast;
        let report = AnnotationReshape {
            annot_id,
            subtype: f.subtype,
            edit: f.edit,
            vertices_before: f.vertices_before,
            vertices_after: f.vertices_after,
            rect_before: f.rect_before,
            rect_after: regen.rect_after,
            appearance: regen.appearance,
            dropped: dropped_properties(
                &self.session.graph(),
                &plan.current,
                appearance_was_pdfces,
                reshape_dash.is_some(),
            ),
            measure_not_recomputed: f.measure_not_recomputed,
            mod_date_written: modified.is_some(),
        };
        self.session.commit_regenerated_markup(
            annot_id,
            regen,
            CommandKind::ReshapeAnnotation { edit: f.edit },
        );
        Ok(report)
    }

    /// Move vertex `index` of a markup annotation by `(dx, dy)` — the
    /// drag-a-handle gesture (`Pass 255.0`). `/M` is left as it was;
    /// use [`EditSession::reshape_annotation`] to stamp a date.
    ///
    /// Works on a `/Polygon`, `/PolyLine` or `/Line` (index 0 or 1). See
    /// [`EditSession::reshape_annotation`] for the matrix and the errors.
    pub fn move_annotation_vertex(
        &mut self,
        annot_id: ObjId,
        index: usize,
        dx: f64,
        dy: f64,
    ) -> Result<AnnotationReshape, EditError> {
        self.reshape_annotation(annot_id, VertexEdit::Move { index, dx, dy }, None)
    }

    /// Insert a new vertex at `at`, immediately **after** vertex `after`,
    /// on a `/Polygon` or `/PolyLine` (`Pass 255.0`). The new vertex's
    /// index is `after + 1`. `/M` is left as it was.
    ///
    /// Refused by name on a `/Line` (two endpoints by definition) and on
    /// `/Ink` — the latter is an addressing refusal that names
    /// [`EditSession::insert_ink_point`]. See
    /// [`EditSession::reshape_annotation`].
    pub fn insert_annotation_vertex(
        &mut self,
        annot_id: ObjId,
        after: usize,
        at: Point,
    ) -> Result<AnnotationReshape, EditError> {
        self.reshape_annotation(annot_id, VertexEdit::Insert { after, at }, None)
    }

    /// Remove vertex `index` from a `/Polygon` (floor 3) or `/PolyLine`
    /// (floor 2) (`Pass 255.0`). `/M` is left as it was.
    ///
    /// Refused by name at the floor, on a `/Line`, and on `/Ink` — the last
    /// of those is an addressing refusal that names
    /// [`EditSession::remove_ink_point`]. See
    /// [`EditSession::reshape_annotation`].
    pub fn remove_annotation_vertex(
        &mut self,
        annot_id: ObjId,
        index: usize,
    ) -> Result<AnnotationReshape, EditError> {
        self.reshape_annotation(annot_id, VertexEdit::Remove { index }, None)
    }

    /// Edit one `/Ink` annotation's `/InkList` and re-bake its appearance.
    ///
    /// # Exceeds Acrobat, deliberately
    ///
    /// Acrobat offers no per-point ink editing; parity is a floor and the
    /// operator asked for it. [`Self::reshape_annotation`] still refuses `/Ink`
    /// and names this verb.
    ///
    /// # The appearance is re-baked, and on foreign artwork that is a change
    ///
    /// The geometry moved, so the old appearance paints the stroke where it no
    /// longer is; carrying it is not an option. On a stroke pdfcer did not
    /// draw, re-baking replaces another producer's artwork with pdfcer's
    /// rendering — the same trade [`crate::edit::AnnotationsMut::set_markup_style`] and
    /// [`Self::reshape_annotation`] already make, disclosed the same way:
    /// [`InkForecast::appearance_was_pdfces`] is `false` and
    /// [`InkReshape::dropped`] names what was not reproduced.
    ///
    /// pdfcer draws an `/InkList` as a **polyline**. §12.5.6.13 leaves the
    /// join "implementation-dependent" — "straight lines or curves" — so a
    /// point drag moves exactly the two segments either side of it and a front
    /// end's polyline preview is exact. A producer that smoothed its curve
    /// will see the stroke straighten; that is what `appearance_was_pdfces`
    /// exists to announce **before** it happens, through
    /// [`AnnotationShapes::reshape_ink_preview`].
    ///
    /// # Errors
    ///
    /// - [`EditError::InkVerbOnNonInk`] — the annotation is not an `/Ink`.
    /// - [`EditError::InkStrokeIndexOutOfRange`],
    ///   [`EditError::InkPointIndexOutOfRange`] — the two index spaces,
    ///   reported separately so a caller knows which list to audit.
    /// - [`EditError::InkStrokeWouldBreachPointFloor`] — a point remove that
    ///   would leave fewer than two points in a stroke.
    /// - [`EditError::InkWouldBeEmpty`] — a stroke remove or replace that
    ///   would leave the annotation with nothing to draw.
    /// - [`EditError::AnnotationVertexNotPlaceable`] — a non-finite result.
    /// - [`EditError::AnnotationLocked`] — §12.5.3 Table 165 bit 8 names
    ///   "position and size", which is exactly what this changes.
    /// - [`EditError::DocumentEncrypted`],
    ///   [`EditError::CertificationForbidsChange`],
    ///   [`EditError::ObjectCreationWouldExposeHiddenObjects`],
    ///   [`EditError::ObjectNumbersExhausted`], [`EditError::NotADictionary`],
    ///   [`EditError::MarkupSpec`] — as for [`Self::reshape_annotation`].
    pub fn reshape_ink(
        &mut self,
        annot_id: ObjId,
        edit: &InkEdit,
        modified: Option<&str>,
    ) -> Result<InkReshape, EditError> {
        let plan = self.session.ink_plan(annot_id, edit)?;
        let dash = annot_author::read_border_dash(&self.session.graph(), &plan.current);
        let was_pdfces = plan.forecast.appearance_was_pdfces;
        let mut regen =
            self.session
                .regenerate_markup_appearance(annot_id, &plan.current, plan.authored)?;
        self.session.keep_markup_source_keys(
            &plan.current,
            &mut regen.updated,
            &Default::default(),
        );
        if let Some(m) = modified {
            regen
                .updated
                .insert(Name::from(b"M"), Object::String(m.as_bytes().to_vec()));
        }
        let f = plan.forecast;
        let report = InkReshape {
            forecast: InkForecast {
                // The bake and the write agree on the rectangle; taking it
                // from the write is what `reshape_annotation` does, so that a
                // future divergence surfaces in the REPORT rather than only in
                // the file.
                rect_after: regen.rect_after,
                ..f
            },
            appearance: regen.appearance,
            dropped: dropped_properties(
                &self.session.graph(),
                &plan.current,
                was_pdfces,
                dash.is_some(),
            ),
            mod_date_written: modified.is_some(),
        };
        self.session.commit_regenerated_markup(
            annot_id,
            regen,
            CommandKind::ReshapeInk {
                edit: f.edit,
                stroke: f.stroke,
            },
        );
        Ok(report)
    }

    /// Move point `point` of ink stroke `stroke` by `(dx, dy)` — the
    /// drag-an-anchor gesture (`Pass 278.0`). `/M` is left as it was.
    ///
    /// # Errors
    ///
    /// Those of [`Self::reshape_ink`].
    pub fn move_ink_point(
        &mut self,
        annot_id: ObjId,
        stroke: usize,
        point: usize,
        dx: f64,
        dy: f64,
    ) -> Result<InkReshape, EditError> {
        self.reshape_ink(
            annot_id,
            &InkEdit::MovePoint {
                stroke,
                point,
                dx,
                dy,
            },
            None,
        )
    }

    /// Insert a point into ink stroke `stroke`, immediately **after** point
    /// `after` (`Pass 278.0`). `/M` is left as it was.
    ///
    /// # Errors
    ///
    /// Those of [`Self::reshape_ink`].
    pub fn insert_ink_point(
        &mut self,
        annot_id: ObjId,
        stroke: usize,
        after: usize,
        at: Point,
    ) -> Result<InkReshape, EditError> {
        self.reshape_ink(annot_id, &InkEdit::InsertPoint { stroke, after, at }, None)
    }

    /// Remove point `point` from ink stroke `stroke` (`Pass 278.0`). Refused
    /// at a floor of two points; `/M` is left as it was.
    ///
    /// # Errors
    ///
    /// Those of [`Self::reshape_ink`].
    pub fn remove_ink_point(
        &mut self,
        annot_id: ObjId,
        stroke: usize,
        point: usize,
    ) -> Result<InkReshape, EditError> {
        self.reshape_ink(annot_id, &InkEdit::RemovePoint { stroke, point }, None)
    }

    /// Replace ink stroke `stroke`'s whole point list (`Pass 278.0`).
    ///
    /// The verb for "the operator redrew this stroke" and for "we simplified
    /// it": every other stroke, and every key of the annotation this verb does
    /// not own, is untouched. `/M` is left as it was.
    ///
    /// # Errors
    ///
    /// Those of [`Self::reshape_ink`].
    pub fn replace_ink_stroke(
        &mut self,
        annot_id: ObjId,
        stroke: usize,
        points: Vec<(f64, f64)>,
    ) -> Result<InkReshape, EditError> {
        self.reshape_ink(annot_id, &InkEdit::ReplaceStroke { stroke, points }, None)
    }

    /// Translate every point of ink stroke `stroke` by `(dx, dy)`
    /// (`Pass 278.0`).
    ///
    /// [`crate::edit::AnnotationsMut::move_annotation`] moves the whole annotation — every stroke.
    /// This moves one. `/M` is left as it was.
    ///
    /// # Errors
    ///
    /// Those of [`Self::reshape_ink`].
    pub fn move_ink_stroke(
        &mut self,
        annot_id: ObjId,
        stroke: usize,
        dx: f64,
        dy: f64,
    ) -> Result<InkReshape, EditError> {
        self.reshape_ink(annot_id, &InkEdit::MoveStroke { stroke, dx, dy }, None)
    }

    /// Remove ink stroke `stroke` from the `/InkList` (`Pass 278.0`).
    ///
    /// Refused when it is the last usable stroke —
    /// [`EditError::InkWouldBeEmpty`]; [`crate::edit::AnnotationsMut::delete_annotation`] is the verb
    /// for the annotation itself. `/M` is left as it was.
    ///
    /// # Errors
    ///
    /// Those of [`Self::reshape_ink`].
    pub fn remove_ink_stroke(
        &mut self,
        annot_id: ObjId,
        stroke: usize,
    ) -> Result<InkReshape, EditError> {
        self.reshape_ink(annot_id, &InkEdit::RemoveStroke { stroke }, None)
    }
}
