//! Copying, cutting and pasting page objects, and previewing a paste.

use super::{Objects, ObjectsMut};
use crate::edit::*;

impl<'a> Objects<'a> {
    /// **Copy a selection of page objects to a clipboard payload**
    /// (`Pass 120.0`).
    ///
    /// `&self`: copying reads. Nothing is staged, nothing is committed, and
    /// the returned [`ObjectClip`](crate::vector::ObjectClip) **owns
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
    /// bytes. See [`crate::vector::clip`].
    ///
    /// # Errors
    ///
    /// [`EditError::VectorEdit`] for a stale index;
    /// [`EditError::Clip`] when a resource the selection uses does not resolve
    /// on the source page — refused at COPY time, which is the earliest point
    /// the operator can be told and while the selection is still on screen.
    pub fn copy_objects(
        self,
        page_index: usize,
        object_indices: &[usize],
    ) -> Result<crate::vector::ObjectClip, EditError> {
        let this = self.session;
        this.objects()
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
    ) -> Result<crate::vector::ObjectClip, EditError> {
        let this = self.session;
        // The page id comes from the page tree, not a decomposition: copying
        // annotations must work on a page with no content stream.
        let slots = this.page_slots()?;
        let page_id = slots
            .get(page_index)
            .ok_or(EditError::PageOutOfRange {
                index: page_index,
                count: slots.len(),
            })?
            .id;

        let mut content = form_copy::ClipContent::default();
        if !object_indices.is_empty() {
            let (page, stream, model) = this.decompose_for_read(page_index)?;
            let objs = EditSession::resolve_objects(&model, object_indices)?;
            this.clip_content(&stream, &page.resources, &objs, &mut content)?;
        }
        let mut bbox = content.bbox;

        let mut annotations = Vec::with_capacity(annotation_indices.len());
        let mut replies_unthreaded = 0u64;
        if !annotation_indices.is_empty() {
            let all = crate::annot::page_annotations(&this.graph(), page_id);
            let count = all.len();
            for &i in annotation_indices {
                let annot = all
                    .get(i)
                    .ok_or(crate::vector::VectorEditError::ObjectOutOfRange { index: i, count })?;
                if let Some(rect) = annot.rect {
                    bbox = bbox.union(crate::vector::Bounds {
                        min: crate::vector::Point::new(rect.llx, rect.lly),
                        max: crate::vector::Point::new(rect.urx, rect.ury),
                    });
                }
                let clipped = this.clip_annotation(annot)?;
                // `/IRT` is stripped on every carried kind (it names a source
                // object); count the links that loses so the paste can say so.
                if annot.in_reply_to.is_some()
                    && !matches!(clipped, crate::vector::ClipAnnotation::Unsupported { .. })
                {
                    replies_unthreaded += 1;
                }
                annotations.push(clipped);
            }
        }
        dimension_anchor_paste::drop_unused_sources(&mut annotations);

        Ok(crate::vector::ObjectClip {
            // CONTENT-DEPENDENT (`Pass 175.0`): a clip carrying no ce-dimension
            // text override is still written at version 2, so it still pastes
            // into the build the operator has open in the other folder. See
            // `ObjectClip::needed_version`.
            // The reply count needs version 5 only when it is non-zero.
            version: crate::vector::ObjectClip::needed_version(&annotations).max(
                if replies_unthreaded > 0 {
                    crate::vector::CLIP_VERSION_PRE_ANCHORS
                } else {
                    0
                },
            ),
            items: content.items,
            objects: content.objects,
            bbox,
            annotations,
            replies_unthreaded,
        })
    }

    /// Ask what [`ObjectsMut::paste_objects`] **would** do, without doing it
    /// (`Pass 120.0`).
    ///
    /// `&self`, side-effect-free, and **sharing one body with the verb** —
    /// both call [`EditSession::plan_paste_at`], so `preview(..).is_ok()` *is* the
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
        clip: &crate::vector::ObjectClip,
        at: crate::vector::Matrix,
    ) -> Result<PasteOutcome, EditError> {
        let this = self.session;
        let (plan, _page_id, _resources) = this.plan_paste_at(page_index, clip, at)?;
        // The annotation half is COUNTED, not planned: `add_markup` and
        // `add_dimension` are the authoring path and both are `&mut self`, so a
        // preview cannot run them. What a preview owes is the count and the
        // refusals, and both are derivable from the clip alone -- which is why
        // the unsupported-kind disclosure is built here rather than only in the
        // verb, and why the two produce the same strings.
        let mut annotations_pasted = 0u64;
        let mut disclosures = Vec::new();
        for annotation in &clip.annotations {
            match annotation {
                crate::vector::ClipAnnotation::Unsupported { subtype } => {
                    disclosures.push(unsupported_paste_reason(subtype));
                }
                _ => annotations_pasted += 1,
            }
        }
        disclosures.extend(unthreaded_reply_disclosure(clip));
        let dropped_keys = pasted_dropped_keys(clip);
        disclosures.extend(dropped_keys_disclosure(&dropped_keys));
        Ok(PasteOutcome {
            objects_pasted: plan.items as u64,
            annotations_pasted,
            resources_added: plan.resources.len() as u64,
            bbox: plan.bbox,
            replies_unthreaded: clip.replies_unthreaded,
            dropped_keys,
            disclosures,
        })
    }
}

impl ObjectsMut<'_> {
    /// **Paste a clipboard payload onto a page** (`Pass 120.0`).
    ///
    /// `at` is a **page-space** matrix, the same contract
    /// [`Self::transform_objects`] takes: `Matrix::IDENTITY` is paste-in-place,
    /// `Matrix::translate` is paste-with-offset, and `Matrix::about` gives
    /// paste-scaled and paste-rotated. One verb, four gestures.
    ///
    /// The clip's resources are imported at fresh object numbers, bound to
    /// fresh names on the destination page, and the copied bytes are rewritten
    /// to use them — see [`crate::vector::clip::plan_paste`] for why every
    /// binding gets a fresh name even when the source's spelling is free.
    ///
    /// ONE undoable command, however many objects arrive.
    ///
    /// A pasted ce dimension anchored to a target pasted with it follows the
    /// copy of the target; one whose target was not in the clip loses that
    /// anchor, is listed detached by [`crate::edit::Dimensions::last_anchor_resolutions`] and
    /// gets a `paste:` disclosure. A clip carrying anchors pastes as one undo
    /// entry with its annotations, so undo restores the anchors exactly.
    ///
    /// # Errors
    ///
    /// [`EditError::Clip`] for a payload from a newer build or an inconsistent
    /// one; the session-level guards this shares with every content-appending
    /// verb — encryption, an enforced certification, a missing page.
    pub fn paste_objects(
        &mut self,
        page_index: usize,
        clip: &crate::vector::ObjectClip,
        at: crate::vector::Matrix,
    ) -> Result<PasteOutcome, EditError> {
        let this = &mut *self.session;
        this.objects_mut()
            .paste_objects_on_layer(page_index, clip, at, None)
    }

    /// [`Self::paste_objects`], placing everything pasted on `layer`
    /// (`Pass 358.5`).
    ///
    /// The pasted page content is wrapped in one `/OC /name BDC … EMC`
    /// section (§8.11.3.2), binding `name` in the page's `/Properties` when
    /// the page has no name for the group yet; every pasted annotation gets
    /// `/OC` (§12.5.2 Table 164). `layer: None` is exactly
    /// [`Self::paste_objects`]. With a layer, the paste and everything it
    /// placed is ONE undo entry, labelled as the paste. A layered image or
    /// form XObject in the clip keeps its own `/OC`, which the section
    /// intersects (§8.11.3.3).
    ///
    /// # Errors
    ///
    /// Those of [`Self::paste_objects`], and [`EditError::LayerNotFound`]
    /// before any write when `layer` is not registered in `/OCProperties
    /// /OCGs`.
    pub fn paste_objects_on_layer(
        &mut self,
        page_index: usize,
        clip: &crate::vector::ObjectClip,
        at: crate::vector::Matrix,
        layer: Option<ObjId>,
    ) -> Result<PasteOutcome, EditError> {
        let this = &mut *self.session;
        let run = |s: &mut EditSession| {
            s.on_layer_if(page_index, layer, |s| {
                s.paste_objects_unlayered(page_index, clip, at)
            })
        };
        // A clip carrying ce-dimension anchors pastes as ONE undo entry, so
        // the anchors' re-pointing or detaching undoes with the paste.
        let (outcome, report) = if dimension_anchor_paste::clip_carries_anchors(clip) {
            this.grouped(CommandKind::PasteObjects, run)?
        } else {
            run(this)?
        };
        this.anchor_report = report;
        Ok(outcome)
    }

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
    ) -> Result<crate::vector::ObjectClip, EditError> {
        let this = &mut *self.session;
        let clip = this.objects().copy_objects(page_index, object_indices)?;
        this.objects_mut()
            .delete_objects(page_index, object_indices)?;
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
    /// [`ClipAnnotation::Unsupported`](crate::vector::ClipAnnotation) marker
    /// on the clip and loses nothing: the original is still on the page, and
    /// the paste says by name what it declined to place.
    ///
    /// A **cut** of the same annotation would be a deletion wearing a
    /// clipboard's clothes. The operator's next gesture is a paste that
    /// refuses, and by then the only copy is gone. So this refuses **before
    /// deleting anything**, naming the subtype
    /// ([`EditError::CutWouldNotSurvive`]), and the operator can delete it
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
    /// [`EditError::CutWouldNotSurvive`] for an annotation the clipboard
    /// cannot hold; [`EditError::SelectionTooLargeForOneUndo`] when the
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
    ) -> Result<crate::vector::ObjectClip, EditError> {
        let this = &mut *self.session;
        use crate::vector::ClipAnnotation;

        // 1. COPY FIRST: nothing is deleted if the selection cannot be carried.
        let clip = this
            .objects()
            .copy_selection(page_index, object_indices, annotation_indices)?;

        // 2. REFUSE what a paste could not put back.
        if let Some(annotation) = clip
            .annotations
            .iter()
            .find(|a| matches!(a, ClipAnnotation::Unsupported { .. }))
        {
            let ClipAnnotation::Unsupported { subtype } = annotation else {
                // Unreachable (`find` matched); a refusal, as this crate is panic-free.
                return Err(EditError::CutWouldNotSurvive {
                    subtype: "unknown".to_owned(),
                });
            };
            return Err(EditError::CutWouldNotSurvive {
                subtype: subtype.clone(),
            });
        }

        // 3. RESOLVE IDS UP FRONT. Deleting re-indexes `/Annots`.
        let mut targets: Vec<ObjId> = Vec::with_capacity(annotation_indices.len());
        if !annotation_indices.is_empty() {
            let slots = this.page_slots()?;
            let page_id = slots
                .get(page_index)
                .ok_or(EditError::PageOutOfRange {
                    index: page_index,
                    count: slots.len(),
                })?
                .id;
            let all = crate::annot::page_annotations(&this.graph(), page_id);
            let count = all.len();
            for &i in annotation_indices {
                let annot = all
                    .get(i)
                    .ok_or(crate::vector::VectorEditError::ObjectOutOfRange { index: i, count })?;
                let id = annot.id.ok_or(EditError::AnnotationNotFound {
                    id: ObjId::new(0, 0),
                })?;
                targets.push(id);
            }
            targets.dedup();
        }

        // The most commands this gesture can produce: the content delete is
        // one, each annotation is one. Refused up front rather than
        // discovered after the deletions, when the only remedy would be N
        // undo presses.
        let planned = usize::from(!object_indices.is_empty()) + targets.len();
        if planned > MAX_UNDO_DEPTH {
            return Err(EditError::SelectionTooLargeForOneUndo {
                targets: planned,
                limit: MAX_UNDO_DEPTH,
            });
        }

        // 4. PRE-FLIGHT every deletion: a late refusal must not leave half deleted.
        for &id in &targets {
            this.annotations().annotation_deletion_preview(id)?;
        }

        // 5. DELETE, then fold. The fold count is the stack's measured depth
        // change, not intended commands: an early-returning verb commits none.
        let depth_before = this.core.undo.len();
        if !object_indices.is_empty() {
            this.objects_mut()
                .delete_objects(page_index, object_indices)?;
        }
        for &id in &targets {
            // A cascade may already have taken this one -- see the doc
            // comment. Skipped rather than refused.
            if this.value(id).is_none() {
                continue;
            }
            this.annotations_mut().delete_annotation(id)?;
        }
        let committed = this.core.undo.len().saturating_sub(depth_before);
        let _ = this.coalesce_last(committed, CommandKind::CutSelection);
        Ok(clip)
    }
}
