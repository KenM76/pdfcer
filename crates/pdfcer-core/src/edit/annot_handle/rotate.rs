//! Rotating annotations.

use crate::edit::*;

impl AnnotationsMut<'_> {
    /// Rotate an annotation about `anchor` by `degrees` anticlockwise
    /// (`Pass 155.0`) — the third of the transform trio, after
    /// [`Self::move_annotation`] and [`Self::resize_annotation`].
    ///
    /// # Why this one does NOT have resize's appearance problem
    ///
    /// §12.5.5's placement matrix **A** *"scales and translates"* — it cannot
    /// rotate, and `/Rect` is required to be upright (§12.5.2). So a rotation
    /// cannot be expressed by moving the rectangle, the way a translation and
    /// a scale can.
    ///
    /// It does not need to be. Step (a) transforms the appearance `BBox`
    /// **through its own `/Matrix`** to *"produce a quadrilateral with
    /// arbitrary orientation"*, and step (c) concatenates that `/Matrix` with
    /// **A**. **The rotation belongs in `/Matrix`**, which the standard
    /// provides for explicitly.
    ///
    /// That makes rotation strictly better behaved than resize:
    ///
    /// * **A foreign appearance rotates correctly** — pdfcer composes a
    ///   rotation into the existing `/Matrix` rather than redrawing, so no
    ///   producer's artwork is replaced. `resize_annotation` refuses in that
    ///   position; this verb does not have to.
    /// * **Nothing distorts.** A rotation is an isometry: every length is
    ///   preserved, including the drawn stroke width. There is no
    ///   `scale_stroke_width` question here and no options type at all.
    ///
    /// # `/Rect` grows, and that is correct — but it must grow from the
    /// ARTWORK, not from itself (`Pass 155.1`)
    ///
    /// A rotated shape's upright bounding box is larger than the original
    /// unless the angle is a multiple of 90°. `/Rect` must be upright, so it
    /// becomes that larger box — [`AnnotationRotate::to`] reports it. **The
    /// artwork does not grow**; only the rectangle that bounds it does.
    ///
    /// **THAT WAS TRUE OF THE FIRST ROTATION AND FALSE OF EVERY ONE
    /// AFTER IT, FROM `Pass 155.0` UNTIL `Pass 155.1` (2026-09-07).** The
    /// operator reported it himself — *"the rotate bug in the review objects
    /// where the object gets larger with each enactment of the tool"* — and
    /// `pdfcer-gui` refuted the sentence above with rendered pixels rather
    /// than with an argument: on a 140 × 60 pt `/Square`, one 60° turn drew
    /// an ink box of 243 × 302 device px (exactly right —
    /// 140·cos 60 + 60·sin 60 = 121.96 pt) while **four 15° turns drew
    /// 469 × 430**, 1.93× wider and 1.42× taller.
    ///
    /// **The mechanism, and it is worth stating because both halves were
    /// individually correct.** The new `/Rect` was the upright bound of the
    /// four rotated corners of the CURRENT `/Rect`, and the rotation was
    /// composed into the appearance's own `/Matrix`. After turn 1 those
    /// agree: the transformed `BBox` bounds to exactly the new rectangle,
    /// so §12.5.5 step (c)'s matrix **A** is unit-scale and the ink is drawn
    /// at true size. Turn 2 bounds an **already-enlarged rectangle**, while
    /// `/Matrix` has only reached 2θ — so step (c), which *"scales and
    /// translates"* **A** to fit the transformed `BBox` onto `/Rect`
    /// exactly, **scales the artwork up** to fill the surplus. Every turn
    /// compounds it.
    ///
    /// **The rule now:** the rectangle is a function of the artwork's
    /// current orientation, never of the previous rectangle. Three sources,
    /// tried in order and named in the outcome
    /// ([`AnnotationRotate::rect_derived_from`]): the appearance `BBox`
    /// through the composed `/Matrix` ([`RectDerivation::Artwork`]); the
    /// rotated geometry keys plus the old border allowance
    /// ([`RectDerivation::Geometry`]); and, only when the annotation carries
    /// neither, the old corner-bound ([`RectDerivation::PreviousRect`]) —
    /// which still does not compose, and says so.
    ///
    /// **The property this buys**, which is the acceptance criterion the
    /// requester supplied as a test rather than as prose: *N* rotations
    /// totalling θ and one rotation of θ produce the same drawn size.
    ///
    /// # What is left alone, and reported
    ///
    /// `/RD` — four insets measured along `/Rect`'s own axes (Table 175). At
    /// an angle that is not a multiple of 90° no axis-aligned inset expresses
    /// the rotated result, so pdfcer does not invent one and says it did not.
    ///
    /// # Errors
    ///
    /// [`EditError::DocumentEncrypted`], the certification gate, a
    /// non-existent or non-annotation target, an annotation with no `/Rect`,
    /// a widget or ce dimension (refused by name), and a non-finite angle.
    pub fn rotate_annotation(
        &mut self,
        annot_id: ObjId,
        anchor: (f64, f64),
        degrees: f64,
    ) -> Result<AnnotationRotate, EditError> {
        rotate_annotation(self.session, annot_id, anchor, degrees)
    }

    /// Set an annotation's rotation to an **absolute** angle about `anchor`
    /// (`Pass 155.2`) — the typed-field companion to
    /// [`Self::rotate_annotation`]'s drag-grip delta.
    ///
    /// `degrees` is measured anticlockwise **from the annotation's authored
    /// orientation**, which is the orientation in which its appearance
    /// stream was drawn — the same zero
    /// [`crate::annot::Annotation::appearance_rotation_degrees`] reports
    /// against, because both go through
    /// [`crate::annot::rotation_degrees`].
    ///
    /// # Why this is not a convenience wrapper
    ///
    /// `pdfcer-gui` asked for it and gave the argument: **a properties field
    /// is inherently absolute.** The operator sees `30°` and types `45°`.
    /// Expressing that as a delta requires the shell to already know the
    /// current angle *and* to trust that its idea of it matches the file's
    /// — and *"the first time those disagree the object silently ends up
    /// somewhere else"*. Their words, and they are right: a shell's cached
    /// angle can go stale through an undo, a reload, or an edit by any other
    /// verb, and nothing would report the divergence.
    ///
    /// Composing the delta **here**, from the file, removes the class. The
    /// caller states the destination; pdfcer works out the journey.
    ///
    /// # It is also `Pass 155.1`'s fix approached from the forced side
    ///
    /// An absolute setter cannot derive `/Rect` from the previous `/Rect` —
    /// there is no previous rotation to compose against, only a target — so
    /// it *has* to derive from the artwork. That was already true of
    /// [`Self::rotate_annotation`] as of `Pass 155.1`, which is why this
    /// verb is a thin composition over it rather than a second
    /// implementation of the rectangle rule.
    ///
    /// # Behaviour
    ///
    /// Reads the current angle from the selected appearance `/Matrix`,
    /// applies `degrees − current` through [`Self::rotate_annotation`], and
    /// returns that verb's outcome unchanged — including
    /// [`AnnotationRotate::degrees`], which reports **the delta actually
    /// applied**, not the absolute target. A caller wanting to confirm the
    /// destination re-reads the annotation; the outcome describes the edit.
    ///
    /// A no-op delta (the annotation is already at `degrees`) is still
    /// committed, so undo history and the returned rectangle stay honest
    /// about the call having happened.
    ///
    /// # Errors
    ///
    /// [`EditError::AnnotationRotationUnreadable`] when the current angle
    /// cannot be read — no appearance stream, or a `/Matrix` that is not a
    /// rotation-plus-uniform-scale. **`rotate_annotation` still works in
    /// both cases**; a delta needs no starting angle.
    ///
    /// Everything [`Self::rotate_annotation`] refuses, refused identically
    /// and by the same code: the encryption and certification gates, a
    /// non-existent or non-annotation target, a widget or ce dimension
    /// (each named to its own verb), a missing `/Rect`, and a non-finite
    /// angle.
    pub fn set_annotation_rotation(
        &mut self,
        annot_id: ObjId,
        anchor: (f64, f64),
        degrees: f64,
    ) -> Result<AnnotationRotate, EditError> {
        let (target, _all) = self.session.locate_annotation(annot_id)?;
        let subtype = target.subtype_label();
        // §12.5.3 Table 165 bit 8 (Locked) covers position and size.
        if target.flags.locked() {
            return Err(EditError::AnnotationLocked {
                id: annot_id,
                subtype: String::from_utf8_lossy(&target.subtype).into_owned(),
            });
        }

        // Encryption first: a document-level refusal outranks the subtype
        // routing below, which would name a verb that fails the same way.
        if crate::encryption_gate::forbids(&self.session.core.base, &[PermissionBit::Annotate]) {
            return Err(EditError::DocumentEncrypted);
        }

        if !degrees.is_finite() {
            return Err(EditError::ResizeFactorInvalid {
                axis: "degrees",
                value: degrees,
            });
        }

        // The current angle, from the file rather than from the caller. The
        // two refusals are separated because they tell the operator
        // different things to do about it.
        let Some(ap_id) = self
            .session
            .value(annot_id)
            .and_then(|o| match o {
                Object::Dict(d) => Some(d.clone()),
                _ => None,
            })
            .as_ref()
            .and_then(EditSession::existing_appearance_id)
        else {
            return Err(EditError::AnnotationRotationUnreadable {
                subtype,
                why: "it has no appearance stream, and ISO 32000-1 12.5.2 requires /Rect to be upright -- so there is nowhere in this annotation an orientation could be recorded",
            });
        };
        let Some(Object::Stream(stream)) = self.session.value(ap_id) else {
            return Err(EditError::AnnotationRotationUnreadable {
                subtype,
                why: "its /AP /N does not resolve to a stream, so there is no appearance /Matrix to read an angle from",
            });
        };
        let m = read_matrix(&self.session.graph(), &stream.dict);
        let Some(current) = crate::annot::rotation_degrees([m.a, m.b, m.c, m.d, m.e, m.f]) else {
            return Err(EditError::AnnotationRotationUnreadable {
                subtype,
                why: "its appearance /Matrix is not a rotation with a uniform scale -- a shear or a mirror is not an angle, and reporting the nearest one would seed a properties field with an invention",
            });
        };

        self.rotate_annotation(annot_id, anchor, degrees - current)
    }
}

fn rotate_annotation(
    this: &mut EditSession,
    annot_id: ObjId,
    anchor: (f64, f64),
    degrees: f64,
) -> Result<AnnotationRotate, EditError> {
    use crate::vector::geometry::{Matrix, Point};

    let (target, _all) = this.locate_annotation(annot_id)?;
    let subtype = target.subtype_label();
    // Encryption first: a document-level refusal outranks the subtype
    // routing below, which would name a verb that fails the same way.
    if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::Annotate]) {
        return Err(EditError::DocumentEncrypted);
    }
    // §12.5.3 Table 165 bit 8 (Locked) covers position and size.
    if target.flags.locked() {
        return Err(EditError::AnnotationLocked {
            id: annot_id,
            subtype: String::from_utf8_lossy(&target.subtype).into_owned(),
        });
    }

    if matches!(
        this.delegated_route_for(annot_id, &target),
        Some(AnnotationDeletionRoute::Dimension)
    ) {
        return Err(EditError::AnnotationMoveWrongVerb {
            subtype: "ce dimension".to_owned(),
            use_instead: "rotate_dimension",
            why: "a ce dimension's orientation is part of its measurement, so turning it must re-measure rather than spin a rectangle",
        });
    }
    if target.subtype == b"Widget" {
        // A widget turns by quarter-turn `/MK /R` plus a redrawn appearance
        // (`rotate_widget`), never by this free-angle transform.
        return Err(EditError::AnnotationMoveWrongVerb {
            subtype: "form widget".to_owned(),
            use_instead: "rotate_widget",
            why: "a widget's rotation is /MK /R (ISO 32000-1 12.5.6.19 Table 189), a multiple-of-90 declaration COUNTERCLOCKWISE relative to the page, plus an appearance redrawn in the rotated frame -- not a free-angle transform of a rectangle. Use rotate_widget(fqn, index, degrees), which does both",
        });
    }

    if !degrees.is_finite() {
        return Err(EditError::ResizeFactorInvalid {
            axis: "degrees",
            value: degrees,
        });
    }

    this.check_certification_for_annotation()?;

    let Some(rect) = target.rect else {
        return Err(EditError::AnnotationRectMissing { subtype });
    };
    let Some(Object::Dict(dict)) = this.value(annot_id) else {
        return Err(EditError::NotADictionary {
            id: annot_id,
            key: "Rect",
        });
    };
    let mut updated = dict.clone();

    let radians = degrees.to_radians();
    let pivot = Point {
        x: anchor.0,
        y: anchor.1,
    };
    // Rotation about a point, not about the origin. `Matrix::about`
    // exists for exactly this and is used rather than hand-composing
    // translate/rotate/translate -- one implementation of the idea.
    let rot = Matrix::rotate(radians).about(pivot);

    // ---- geometry keys. Rotating these is unconditional and exact.
    //
    // `Pass 155.1`: the points are collected as well as written, because
    // the new /Rect is derived from the ARTWORK and the rotated geometry
    // IS the artwork when there is no appearance stream. `before` gives
    // back the border allowance the old rectangle carried; `after` gives
    // the box the new one must contain.
    let mut geometry_keys_rotated = Vec::new();
    let mut geom_before: Vec<(f64, f64)> = Vec::new();
    let mut geom_after: Vec<(f64, f64)> = Vec::new();
    for key in [
        b"L".as_slice(),
        b"Vertices".as_slice(),
        b"QuadPoints".as_slice(),
        b"CL".as_slice(),
    ] {
        let resolved = updated.get(key).map(|o| this.graph().resolve(o).clone());
        if let Some(Object::Array(items)) = resolved
            && !items.is_empty()
        {
            let out = map_flat_collecting(&items, rot, &mut geom_before, &mut geom_after);
            updated.insert(Name::from(key), Object::Array(out));
            geometry_keys_rotated.push(String::from_utf8_lossy(key).into_owned());
        }
    }
    let ink = updated
        .get(b"InkList")
        .map(|o| this.graph().resolve(o).clone());
    if let Some(Object::Array(strokes)) = ink
        && !strokes.is_empty()
    {
        let out: Vec<Object> = strokes
            .iter()
            .map(|st| match this.graph().resolve(st) {
                Object::Array(pts) => Object::Array(map_flat_collecting(
                    pts,
                    rot,
                    &mut geom_before,
                    &mut geom_after,
                )),
                other => other.clone(),
            })
            .collect();
        updated.insert(Name::from(b"InkList"), Object::Array(out));
        geometry_keys_rotated.push("InkList".to_owned());
    }

    // ---- the appearance's composed /Matrix, computed BEFORE /Rect
    // because /Rect is now derived from it (`Pass 155.1`).
    //
    // About the appearance's OWN origin, not the page anchor: §12.5.5
    // step (b) re-derives the translation from the new /Rect, so a
    // page-space pivot composed in here would be applied twice.
    let ap =
        EditSession::existing_appearance_id(&updated).and_then(|ap_id| match this.value(ap_id) {
            Some(Object::Stream(stream)) => {
                let stream = stream.clone();
                let existing = read_matrix(&this.graph(), &stream.dict);
                let bbox = stream
                    .dict
                    .get(b"BBox")
                    .and_then(|o| read_rect_array(&this.graph(), o));
                Some((ap_id, stream, existing, bbox))
            }
            _ => None,
        });
    let composed = ap.as_ref().map(|(_, _, existing, _)| {
        existing.post_concat(crate::vector::geometry::Matrix::rotate(radians))
    });

    // ---- /Rect, derived from the artwork rather than from the previous
    // /Rect (`Pass 155.1` — see the verb's doc comment for the defect
    // this replaces and why the three rules are ordered this way).
    let (rotated, rect_derived_from) = 'derive: {
        // (a) The artwork is an appearance stream. §12.5.5 step (a) is
        //     the only thing that says where its ink lands, so the new
        //     rectangle is that box -- times whatever anisotropic scale
        //     the OLD placement was already applying, so a producer's
        //     deliberately-stretched appearance keeps its stretch.
        //
        //     That scale is invariant under this rule (the new /Rect is
        //     the new box times it, so recovering it next turn yields the
        //     same numbers), which is what makes the verb composable.
        if let (Some((_, _, existing, Some(bbox))), Some(composed)) = (ap.as_ref(), composed)
            && let Some(old_box) = transformed_box_bound(*bbox, *existing)
            && let Some(new_box) = transformed_box_bound(*bbox, composed)
        {
            let sx = (rect.urx - rect.llx) / (old_box[2] - old_box[0]);
            let sy = (rect.ury - rect.lly) / (old_box[3] - old_box[1]);
            if sx.is_finite() && sy.is_finite() && sx > 0.0 && sy > 0.0 {
                let (w, h) = (
                    (new_box[2] - new_box[0]) * sx,
                    (new_box[3] - new_box[1]) * sy,
                );
                // The artwork's centre is the /Rect's centre (step (c)
                // maps the transformed box onto /Rect exactly), so it
                // moves exactly where the rotation sends that point.
                let c = rot.map_point(Point {
                    x: (rect.llx + rect.urx) / 2.0,
                    y: (rect.lly + rect.ury) / 2.0,
                });
                break 'derive (
                    page_tree::Rect::from_corners(
                        c.x - w / 2.0,
                        c.y - h / 2.0,
                        c.x + w / 2.0,
                        c.y + h / 2.0,
                    ),
                    RectDerivation::Artwork,
                );
            }
        }
        // (b) No usable appearance, but geometry keys turned exactly.
        //     Bound them and re-apply the allowance the old rectangle
        //     kept beyond the old geometry -- a single scalar, because
        //     four per-side insets do not survive a rotation that is not
        //     a quarter turn (the same reason /RD is left alone). The
        //     allowance is invariant under this rule, so it composes.
        if let (Some(b), Some(a)) = (bound_points(&geom_before), bound_points(&geom_after)) {
            let pad = [
                b[0] - rect.llx,
                b[1] - rect.lly,
                rect.urx - b[2],
                rect.ury - b[3],
            ]
            .into_iter()
            .fold(0.0f64, f64::max);
            break 'derive (
                page_tree::Rect::from_corners(a[0] - pad, a[1] - pad, a[2] + pad, a[3] + pad),
                RectDerivation::Geometry,
            );
        }
        // (c) Neither. The artwork is the rectangle itself -- a /Square
        //     or /Circle with no /AP -- and there is nowhere to record an
        //     orientation, so the upright bound of the rotated rectangle
        //     is the only answer available. It is NOT composable and the
        //     outcome says so.
        let mapped: Vec<(f64, f64)> = [
            (rect.llx, rect.lly),
            (rect.urx, rect.lly),
            (rect.urx, rect.ury),
            (rect.llx, rect.ury),
        ]
        .into_iter()
        .map(|(x, y)| {
            let p = rot.map_point(Point { x, y });
            (p.x, p.y)
        })
        .collect();
        let b = bound_points(&mapped).unwrap_or([rect.llx, rect.lly, rect.urx, rect.ury]);
        (
            page_tree::Rect::from_corners(b[0], b[1], b[2], b[3]),
            RectDerivation::PreviousRect,
        )
    };
    updated.insert(
        Name::from(b"Rect"),
        Object::Array(vec![
            Object::Real(rotated.llx),
            Object::Real(rotated.lly),
            Object::Real(rotated.urx),
            Object::Real(rotated.ury),
        ]),
    );

    let rd = updated.get(b"RD").map(|o| this.graph().resolve(o).clone());
    let rect_differences_untouched = matches!(rd, Some(Object::Array(ref a)) if !a.is_empty());

    // ---- the appearance: write back the /Matrix composed above.
    let mut objects = Vec::new();
    let mut appearance_matrix_updated = false;
    if let (Some((ap_id, stream, _, _)), Some(composed)) = (ap, composed) {
        let mut stream = stream;
        stream.dict.insert(
            Name::from(b"Matrix"),
            Object::Array(
                [
                    composed.a, composed.b, composed.c, composed.d, composed.e, composed.f,
                ]
                .iter()
                .map(|v| Object::Real(*v))
                .collect(),
            ),
        );
        objects.push(ObjectWrite {
            id: ap_id,
            before: this.core.state.get(&ap_id).cloned(),
            after: Some(Object::Stream(stream)),
        });
        appearance_matrix_updated = true;
    }

    objects.push(ObjectWrite {
        id: annot_id,
        before: this.core.state.get(&annot_id).cloned(),
        after: Some(Object::Dict(updated)),
    });
    this.commit(Command {
        kind: CommandKind::RotateAnnotation,
        objects,
        removals: Vec::new(),
        trailer: None,
    });

    Ok(AnnotationRotate {
        subtype: target.subtype_label(),
        degrees,
        from: rect,
        to: rotated,
        geometry_keys_rotated,
        appearance_matrix_updated,
        rect_differences_untouched,
        rect_derived_from,
    })
}
