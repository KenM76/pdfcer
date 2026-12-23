//! Copying, cutting and pasting page objects, and previewing a paste.

use super::*;

impl<'a, H: ObjectsHost> Objects<'a, H> {
    /// **Copy a selection of page objects to a clipboard payload**
    /// (`Pass 120.0`).
    ///
    /// `&self`: copying reads. Nothing is staged, nothing is committed, and
    /// the returned [`ObjectClip`](crate::ObjectClip) **owns
    /// everything it needs** — the copied bytes and the transitive closure of
    /// every resource they reference, by value. So copy → close the source →
    /// paste works, cross-document paste is the same code path as
    /// same-document paste, and `Pass 120.1`'s `to_bytes` becomes a
    /// serialisation problem rather than a design problem.
    ///
    /// # Why a copy is more than `import_object`
    ///
    /// `import_object` copies *indirect objects*. A page's content objects are
    /// not indirect objects: a path, a text run and an image invocation are
    /// **byte ranges inside a content stream**, and the operators in those
    /// bytes name their resources **by page-local name** — `/F1 12 Tf`,
    /// `/Im1 Do`. On the destination page `/F1` is a different font. Pasting
    /// the bytes verbatim draws the right shapes in the wrong typeface, or
    /// draws nothing, and neither failure errors.
    ///
    /// So this records which names each item consumes and carries the objects
    /// behind them; [`ObjectsMut::paste_objects`] re-binds each to a fresh
    /// non-colliding destination name and rewrites the names inside the copied
    /// bytes. See [`crate::clip`].
    ///
    /// # Errors
    ///
    /// `EditError::VectorEdit` for a stale index;
    /// `EditError::Clip` when a resource the selection uses does not resolve
    /// on the source page — refused at COPY time, which is the earliest point
    /// the operator can be told and while the selection is still on screen.
    pub fn copy_objects(
        self,
        page_index: usize,
        object_indices: &[usize],
    ) -> Result<crate::ObjectClip, H::Error> {
        Objects::new(self.session)
            .copy_selection(page_index, object_indices, &[])
    }

    /// **Copy content objects AND annotations in one gesture** (`Pass 120.4`).
    ///
    /// The one body [`Self::copy_objects`] and [`EditSession::copy_annotations`] are
    /// wrappers over, and the verb a shell should call when a marquee caught
    /// both — which on a marked-up drawing is the ordinary case, not the
    /// exotic one.
    ///
    /// Two index lists rather than one, because the two are genuinely
    /// different address spaces (see [`EditSession::copy_annotations`]). Merging them
    /// into a tagged list would put the shell in the business of remembering
    /// which numbering a given index came from, which is the mistake this
    /// signature makes impossible.
    ///
    /// # Errors
    ///
    /// See [`Self::copy_objects`] and [`EditSession::copy_annotations`].
    pub fn copy_selection(
        self,
        page_index: usize,
        object_indices: &[usize],
        annotation_indices: &[usize],
    ) -> Result<crate::ObjectClip, H::Error> {
        crate::verbs::copy::copy_selection(
            self.session.core(),
            page_index,
            object_indices,
            annotation_indices,
        )
        .map_err(H::Error::from)
    }

    /// Ask what [`ObjectsMut::paste_objects`] **would** do, without doing it
    /// (`Pass 120.0`).
    ///
    /// `&self`, side-effect-free, and **sharing one body with the verb** —
    /// both call `crate::verbs::paste::plan_paste_at`, so `preview(..).is_ok()` *is* the
    /// predicate and a preview that says yes where the paste then refuses is
    /// not a reachable state. Same shape as [`Self::transform_preview`] and
    /// `vertex_edit_preview`, for the same stated reason: a verb with no
    /// preflight makes the UI find out by pressing.
    ///
    /// [`PasteOutcome::bbox`] is what a shell draws its paste outline from
    /// before committing.
    ///
    /// # Errors
    ///
    /// Exactly what [`ObjectsMut::paste_objects`] would raise for the same
    /// arguments.
    pub fn paste_preview(
        self,
        page_index: usize,
        clip: &crate::ObjectClip,
        at: crate::Matrix,
    ) -> Result<PasteOutcome, H::Error> {
        Ok(crate::verbs::paste::paste_preview(
            self.session.core(),
            page_index,
            clip,
            at,
        )?)
    }
}

impl<H: ObjectsHost> ObjectsMut<'_, H> {
    /// **Cut**: copy a selection to a clip and delete it, as ONE undoable
    /// command (`Pass 120.3`).
    ///
    /// # Why this is a verb and not "call copy, then call delete"
    ///
    /// The requester's own framing, and it is right: *"what I need is that cut
    /// is one undo entry — otherwise Ctrl+X then Ctrl+Z gives the operator
    /// their objects back but leaves the clipboard changed, or takes two
    /// presses."* Two commands is two undos for one gesture, which is the
    /// `R168`/`move_nodes` precedent one class up.
    ///
    /// The copy half is already `&self` and commits nothing, so this is
    /// literally copy-then-delete with **one** command reaching the undo
    /// stack — the deletion's. The clip is returned rather than stored:
    /// pdfcer owns no clipboard state, and a shell that wants Ctrl+Z to restore
    /// the *previous* clip contents is holding the only stack that could.
    ///
    /// # Errors
    ///
    /// Whatever [`Objects::copy_objects`] or [`Self::delete_objects`] would
    /// raise. **The copy runs first**, so a selection that cannot be copied is
    /// refused with nothing deleted.
    pub fn cut_objects(
        &mut self,
        page_index: usize,
        object_indices: &[usize],
    ) -> Result<crate::ObjectClip, H::Error> {
        let clip = Objects::new(&*self.session).copy_objects(page_index, object_indices)?;
        ObjectsMut::new(&mut *self.session).delete_objects(page_index, object_indices)?;
        Ok(clip)
    }

    /// **Cut content objects AND annotations in one gesture** (`Pass 168.0`).
    ///
    /// The cut twin of [`Objects::copy_selection`], and the body
    /// [`EditSession::cut_annotations`] wraps. One undo entry, however many targets.
    ///
    /// # It refuses what the clipboard cannot hold, and that is the point
    ///
    /// A **copy** of an annotation pdfcer does not model puts a
    /// [`ClipAnnotation::Unsupported`](crate::ClipAnnotation) marker
    /// on the clip and loses nothing: the original is still on the page, and
    /// the paste says by name what it declined to place.
    ///
    /// A **cut** of the same annotation would be a deletion wearing a
    /// clipboard's clothes. The operator's next gesture is a paste that
    /// refuses, and by then the only copy is gone. So this refuses **before
    /// deleting anything**, naming the subtype
    /// (`EditError::CutWouldNotSurvive`), and the operator can delete it
    /// deliberately instead.
    ///
    /// That asymmetry between copy and cut is deliberate and is the reason
    /// this is not simply `copy_selection` followed by two delete calls.
    ///
    /// # Order of operations, and why the ids are resolved first
    ///
    /// 1. **Copy.** A selection that cannot be copied is refused with nothing
    ///    deleted — the same contract [`Self::cut_objects`] states.
    /// 2. **Refuse** an unsupported annotation, per above.
    /// 3. **Resolve every annotation index to an object id, up front.**
    ///    Removing an annotation re-indexes every later entry in `/Annots`,
    ///    so a loop that deleted by *index* would delete the wrong ones from
    ///    the second iteration on. This is the same staleness that makes
    ///    `delete_object` unusable in a loop (see [`Self::delete_objects`]).
    /// 4. **Pre-flight every deletion** with
    ///    [`EditSession::annotation_deletion_preview`], so a locked or trap-net
    ///    annotation half way down the selection refuses the gesture rather
    ///    than aborting it half-applied.
    /// 5. Delete, then fold the commands into one entry.
    ///
    /// # A cascade may take a later target with it
    ///
    /// Deleting a markup annotation also removes its `/Popup`
    /// (§12.5.6.14). If that pop-up was itself selected, its id is already
    /// gone by the time its turn comes — that is skipped, not an error, and
    /// it does not make the gesture partial.
    ///
    /// # Errors
    ///
    /// `EditError::CutWouldNotSurvive` for an annotation the clipboard
    /// cannot hold; `EditError::SelectionTooLargeForOneUndo` when the
    /// selection has more targets than [`MAX_UNDO_DEPTH`] and could therefore
    /// not be folded into one entry — refused before anything is deleted,
    /// because a cut that silently became forty undo entries is worse than a
    /// cut that did not happen; plus everything
    /// [`Objects::copy_selection`], [`Self::delete_objects`] and
    /// [`EditSession::delete_annotation`] would raise.
    pub fn cut_selection(
        &mut self,
        page_index: usize,
        object_indices: &[usize],
        annotation_indices: &[usize],
    ) -> Result<crate::ObjectClip, H::Error> {
        Ok(crate::verbs::cut::cut_selection(
            &mut *self.session,
            page_index,
            object_indices,
            annotation_indices,
        )?)
    }
}
