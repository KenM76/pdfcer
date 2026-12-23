//! Rotating annotations.

use super::*;

impl<H: AnnotHost> AnnotationsMut<'_, H> {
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
    /// [`AnnotEditError::DocumentEncrypted`], the certification gate, a
    /// non-existent or non-annotation target, an annotation with no `/Rect`,
    /// a widget or ce dimension (refused by name), and a non-finite angle.
    pub fn rotate_annotation(
        &mut self,
        annot_id: ObjId,
        anchor: (f64, f64),
        degrees: f64,
    ) -> Result<AnnotationRotate, H::Error> {
        pdfcer_annot::verbs::rotate_annotation(
            self.session,
            annot_id,
            anchor,
            degrees,
            super::is_ce_dimension,
        )
        .map_err(H::Error::from)
    }

    /// Set an annotation's rotation to an **absolute** angle about `anchor`
    /// (`Pass 155.2`) — the typed-field companion to
    /// [`Self::rotate_annotation`]'s drag-grip delta.
    ///
    /// `degrees` is measured anticlockwise **from the annotation's authored
    /// orientation**, which is the orientation in which its appearance
    /// stream was drawn — the same zero
    /// [`pdfcer_annot::annot::Annotation::appearance_rotation_degrees`] reports
    /// against, because both go through
    /// [`pdfcer_annot::annot::rotation_degrees`].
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
    ) -> Result<AnnotationRotate, H::Error> {
        pdfcer_annot::verbs::set_annotation_rotation(
            self.session,
            annot_id,
            anchor,
            degrees,
            super::is_ce_dimension,
        )
        .map_err(H::Error::from)
    }
}
