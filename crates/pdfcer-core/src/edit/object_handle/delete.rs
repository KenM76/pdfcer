//! Deleting page objects, on the page or inside a form XObject.

use super::ObjectsMut;
use crate::edit::*;

impl ObjectsMut<'_> {
    /// **Delete** the object at paint-order `object_index` on page
    /// `page_index`, as one undoable command (decision 011 §2.5 operation
    /// 2).
    ///
    /// Content-stream surgery via [`crate::vector::plan_delete`]: the
    /// object's construction + painting operators are removed from the
    /// content stream (R46/§5.7 named exception); every other object stays
    /// byte-verbatim. Works on any object kind (path/text/image — it is a
    /// pure byte-span removal). Lands as one [`CommandKind::DeleteObject`];
    /// undo restores the byte-identical pre-delete stream.
    ///
    /// # Errors
    ///
    /// [`EditError::VectorEdit`] (out-of-range object),
    /// [`EditError::PageOutOfRange`], [`EditError::VectorEditNoContents`],
    /// [`EditError::VectorEditContent`],
    /// [`EditError::DocumentEncrypted`], or
    /// [`EditError::CertificationForbidsChange`]. Every refusal happens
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
    pub fn delete_object(
        &mut self,
        page_index: usize,
        object_index: usize,
    ) -> Result<Vec<String>, EditError> {
        let this = &mut *self.session;
        this.vector_surgery(CommandKind::DeleteObject, page_index, |stream, model| {
            let count = model.objects.len();
            let obj = model.objects.get(object_index).ok_or(
                crate::vector::VectorEditError::ObjectOutOfRange {
                    index: object_index,
                    count,
                },
            )?;
            Ok(crate::vector::plan_delete(stream, obj)?)
        })
    }

    /// Delete **several objects at once** from page `page_index`, as ONE
    /// undoable command (Pass 47.0, R168).
    ///
    /// # Why this is not `delete_object` in a loop, and the rule behind it
    ///
    /// R168: *a verb offered on an N-target selection acts on the whole
    /// selection, or refuses with a stated reason — never a silent subset.*
    /// The GUI's marquee and Shift-extend have always produced a real
    /// multi-object selection; what was missing was a verb that could consume
    /// one. Delete read `selection.iter().next()` and removed **one of N with
    /// no message**, which is the exact shape R168 was minted for.
    ///
    /// A loop over [`Self::delete_object`] does not fix it, for two reasons:
    ///
    /// 1. **Indices go stale between iterations.** Each call re-splices the
    ///    content stream, shifting every later object's byte span, so the
    ///    second index would cut the wrong bytes. Correctness would demand a
    ///    re-decomposition per deletion — N decompositions of a page that, on
    ///    a measured CAD sheet, holds 129,515 paths.
    /// 2. **N commands is N undos.** One gesture must be one undo entry
    ///    (`move_nodes`' own precedent); a half-undone multi-delete is a
    ///    document state the operator never chose.
    ///
    /// So the planning happens **once**, over all the spans together —
    /// [`crate::vector::plan_delete_many`].
    ///
    /// # Duplicate and out-of-range indices
    ///
    /// Duplicates are harmless (the planner de-duplicates spans). An
    /// out-of-range index **refuses the whole call** rather than deleting the
    /// valid remainder: a caller that passed one bad index has a selection
    /// that disagrees with the document, and quietly deleting the part that
    /// happened to resolve is the silent-subset behaviour this verb exists to
    /// end.
    ///
    /// # Errors
    ///
    /// [`crate::vector::VectorEditError::ObjectOutOfRange`] for an index past
    /// the page's decomposition, `OverlappingObjectSpans` for a torn model
    /// (see the planner), plus every refusal
    /// [`Self::delete_object`] raises — encryption, an enforced
    /// certification, a page with no `/Contents`.
    pub fn delete_objects(
        &mut self,
        page_index: usize,
        object_indices: &[usize],
    ) -> Result<Vec<String>, EditError> {
        let this = &mut *self.session;
        this.vector_surgery(CommandKind::DeleteObject, page_index, |stream, model| {
            let count = model.objects.len();
            // Resolve EVERY index before planning anything, so an
            // out-of-range one refuses the call rather than deleting the
            // prefix that happened to resolve.
            let objs = object_indices
                .iter()
                .map(|&i| {
                    model
                        .objects
                        .get(i)
                        .ok_or(crate::vector::VectorEditError::ObjectOutOfRange { index: i, count })
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(crate::vector::plan_delete_many(stream, &objs)?)
        })
    }

    /// **Delete objects inside a form XObject** — the form-scoped twin of
    /// [`Self::delete_objects`] (`Pass 188.0`).
    ///
    /// # This is the one to put a disclosure in front of
    ///
    /// Deleting inside a shared form removes the object from **every place
    /// that form is drawn**. A move is at least visible everywhere it
    /// happened; a deletion on sheet 3 silently empties the same corner of
    /// sheets 1, 2 and 4–12. [`FormSurgeryOutcome::invocations`] is the number
    /// that says so, and this verb is where a shell should show it before the
    /// gesture rather than after.
    ///
    /// # Errors
    ///
    /// As [`Self::move_objects_in_form`].
    pub fn delete_objects_in_form(
        &mut self,
        page_index: usize,
        leaf_indices: &[usize],
    ) -> Result<FormSurgeryOutcome, EditError> {
        let this = &mut *self.session;
        let siblings = this.leaf_siblings(page_index, leaf_indices)?;
        let Some(&first) = leaf_indices.first() else {
            return Err(EditError::FormLeafOutOfRange { index: 0, count: 0 });
        };
        this.form_surgery_inner(
            CommandKind::DeleteObject,
            page_index,
            first,
            |stream, model, _| {
                let count = model.objects.len();
                let objs = siblings
                    .iter()
                    .map(|&i| {
                        model.objects.get(i).ok_or(
                            crate::vector::VectorEditError::ObjectOutOfRange { index: i, count },
                        )
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(crate::vector::plan_delete_many(stream, &objs)?)
            },
        )
    }
}
