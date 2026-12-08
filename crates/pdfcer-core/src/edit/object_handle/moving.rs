//! Moving page objects, on the page or inside a form XObject.

use super::ObjectsMut;
use crate::edit::*;

impl ObjectsMut<'_> {
    /// **Move** the object at paint-order `object_index` on page
    /// `page_index` by the page-space displacement `(dx, dy)`, as one
    /// undoable command (decision 011 §2.5 operation 1).
    ///
    /// Content-stream surgery via [`crate::vector::plan_move_objects`]: a
    /// path's construction operands, or a text object's `Tm`/first `Td`
    /// (`G029`), are translated (CTM-aware — the page-space drag is mapped to
    /// the object's user space by its captured CTM's linear inverse), and ONLY
    /// the edited content stream is re-emitted (R46/§5.7 named exception);
    /// every other object stays byte-verbatim. Lands as one
    /// [`CommandKind::MoveObject`]; undo restores the byte-identical pre-move
    /// stream. An image is refused — [`Self::transform_objects`] moves it.
    ///
    /// # Errors
    ///
    /// [`EditError::VectorEdit`] (out-of-range object, image target,
    /// singular CTM, malformed operator, `cm` inside a text object — see
    /// [`crate::vector::VectorEditError`]), [`EditError::PageOutOfRange`],
    /// [`EditError::VectorEditNoContents`], [`EditError::VectorEditContent`]
    /// (undecodable page), [`EditError::DocumentEncrypted`],
    /// or [`EditError::CertificationForbidsChange`]. Every refusal happens
    /// **before** any mutation (rule 4).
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
    pub fn move_object(
        &mut self,
        page_index: usize,
        object_index: usize,
        dx: f64,
        dy: f64,
    ) -> Result<Vec<String>, EditError> {
        let this = &mut *self.session;
        this.vector_surgery(CommandKind::MoveObject, page_index, |stream, model| {
            let count = model.objects.len();
            let obj = model.objects.get(object_index).ok_or(
                crate::vector::VectorEditError::ObjectOutOfRange {
                    index: object_index,
                    count,
                },
            )?;
            if let Some(refusal) = crate::vector::object_move_refusal(obj, object_index) {
                return Err(refusal.into());
            }
            Ok(crate::vector::plan_move_objects(stream, &[obj], dx, dy)?)
        })
    }

    /// Move **several path and text objects at once** by the same page-space
    /// delta, as ONE undoable command (Pass 47.0, R168; text since `G029`).
    ///
    /// The move counterpart of [`Self::delete_objects`], and it exists for the
    /// same reason: the GUI's drag handler read
    /// `canvas_selection.iter().next()` and moved **one of N** while the
    /// selection outline implied all of them were coming. See
    /// [`crate::vector::plan_move_objects`] for why the CTM inverse is taken
    /// per object rather than once per gesture, and for which text operands
    /// take the delta.
    ///
    /// # An image in the selection refuses the WHOLE move
    ///
    /// Operand translation covers paths and text; an image has no operand to
    /// rewrite. Moving the rest and leaving the image where it was would be a
    /// partial application that looks like a rendering fault rather than a
    /// refusal — so [`crate::vector::VectorEditError::NotAPath`] (kind
    /// `"image"`, with the page index) aborts the call and nothing moves.
    /// [`crate::vector::object_move_refusal`] is the same check, for greying a
    /// drag before it starts; [`Self::transform_objects`] moves images.
    ///
    /// # Errors
    ///
    /// `ObjectOutOfRange`, `NotAPath`, `DegenerateCtm`, `MalformedOperand`,
    /// `TransformInsideTextObject`, `OverlappingObjectSpans`, plus every
    /// refusal [`Self::move_object`] raises.
    pub fn move_objects(
        &mut self,
        page_index: usize,
        object_indices: &[usize],
        dx: f64,
        dy: f64,
    ) -> Result<Vec<String>, EditError> {
        let this = &mut *self.session;
        this.vector_surgery(CommandKind::MoveObject, page_index, |stream, model| {
            let count = model.objects.len();
            // Resolve and kind-check EVERY index before planning, so an
            // image or a stale index refuses the call (under its page index)
            // rather than moving the prefix that happened to qualify.
            let objs = object_indices
                .iter()
                .map(|&i| {
                    let obj = model.objects.get(i).ok_or(
                        crate::vector::VectorEditError::ObjectOutOfRange { index: i, count },
                    )?;
                    match crate::vector::object_move_refusal(obj, i) {
                        Some(refusal) => Err(refusal),
                        None => Ok(obj),
                    }
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(crate::vector::plan_move_objects(stream, &objs, dx, dy)?)
        })
    }

    /// Move **several objects, each by its own page-space delta**, as ONE
    /// undoable command (`G071`: align, distribute, exchange and arrange give
    /// every selected object a different offset).
    ///
    /// `moves` holds `(object_index, dx, dy)`. Any object kind moves: a path
    /// or text object by operand rewrite as in [`Self::move_objects`], an image
    /// by a `q <cm> … Q` wrap as in [`Self::transform_objects`]. Returns the
    /// disclosures [`Self::move_objects`] would give. All-or-nothing: every
    /// index is resolved and every object planned before anything is written,
    /// so a refusal leaves the page unchanged. An empty `moves` is a no-op
    /// command. See [`crate::vector::plan_move_objects_each`].
    ///
    /// # Errors
    ///
    /// `ObjectOutOfRange`; `DuplicateObjectInMove` (page index) when one
    /// object is named twice; `DegenerateCtm`, `MalformedOperand`,
    /// `TransformInsideTextObject`, `OverlappingObjectSpans`; and the
    /// session-level guards every content surgery shares.
    pub fn move_objects_each(
        &mut self,
        page_index: usize,
        moves: &[(usize, f64, f64)],
    ) -> Result<Vec<String>, EditError> {
        let this = &mut *self.session;
        this.vector_surgery(CommandKind::MoveObject, page_index, |stream, model| {
            let resolved = EditSession::resolve_moves(model, moves.iter().map(|m| m.0))?;
            let plan: Vec<_> = resolved
                .into_iter()
                .zip(moves)
                .map(|(obj, &(_, dx, dy))| (obj, dx, dy))
                .collect();
            Ok(crate::vector::plan_move_objects_each(stream, &plan)?)
        })
    }

    /// **Translate whole objects inside a form XObject** — the form-scoped
    /// twin of [`Self::move_objects`] (`Pass 188.0`).
    ///
    /// Takes several `leaf_index` values, but they must all live in the **same
    /// form**: one command rewrites one stream, and a selection spanning two
    /// forms is two edits. Refused by name rather than silently split, because
    /// splitting would produce two undo entries for one gesture (`R179`).
    ///
    /// # Errors
    ///
    /// As [`NodesMut::move_node_in_form`], plus
    /// [`EditError::FormLeafSelectionSpansForms`] when the selection is not
    /// confined to one form.
    pub fn move_objects_in_form(
        &mut self,
        page_index: usize,
        leaf_indices: &[usize],
        dx: f64,
        dy: f64,
    ) -> Result<FormSurgeryOutcome, EditError> {
        let this = &mut *self.session;
        let siblings = this.leaf_siblings(page_index, leaf_indices)?;
        let Some(&first) = leaf_indices.first() else {
            return Err(EditError::FormLeafOutOfRange { index: 0, count: 0 });
        };
        this.form_surgery_inner(
            CommandKind::MoveObject,
            page_index,
            first,
            |stream, model, _| {
                let count = model.objects.len();
                let objs = siblings
                    .iter()
                    .map(|&i| {
                        let obj = model.objects.get(i).ok_or(
                            crate::vector::VectorEditError::ObjectOutOfRange { index: i, count },
                        )?;
                        match crate::vector::object_move_refusal(obj, i) {
                            Some(refusal) => Err(refusal),
                            None => Ok(obj),
                        }
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(crate::vector::plan_move_objects(stream, &objs, dx, dy)?)
            },
        )
    }

    /// **Move objects inside a form XObject, each by its own delta** — the
    /// form-scoped twin of [`Self::move_objects_each`] (`G071`).
    ///
    /// `moves` holds `(leaf_index, dx, dy)`; every leaf must live in the same
    /// placed form, as for [`Self::move_objects_in_form`]. A leaf named twice
    /// refuses with `DuplicateObjectInMove` carrying its in-form index.
    ///
    /// # Errors
    ///
    /// As [`Self::move_objects_in_form`] and [`Self::move_objects_each`].
    pub fn move_objects_each_in_form(
        &mut self,
        page_index: usize,
        moves: &[(usize, f64, f64)],
    ) -> Result<FormSurgeryOutcome, EditError> {
        let this = &mut *self.session;
        let leaves: Vec<usize> = moves.iter().map(|m| m.0).collect();
        let siblings = this.leaf_siblings(page_index, &leaves)?;
        let Some(&first) = leaves.first() else {
            return Err(EditError::FormLeafOutOfRange { index: 0, count: 0 });
        };
        this.form_surgery_inner(
            CommandKind::MoveObject,
            page_index,
            first,
            |stream, model, _| {
                let resolved = EditSession::resolve_moves(model, siblings.iter().copied())?;
                let plan: Vec<_> = resolved
                    .into_iter()
                    .zip(moves)
                    .map(|(obj, &(_, dx, dy))| (obj, dx, dy))
                    .collect();
                Ok(crate::vector::plan_move_objects_each(stream, &plan)?)
            },
        )
    }
}
