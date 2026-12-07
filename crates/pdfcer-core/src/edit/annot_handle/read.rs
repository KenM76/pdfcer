//! Read-only annotation queries: previews, refusals and stamp labels.

use crate::edit::*;

impl<'a> Annotations<'a> {
    /// What a placed `/Stamp` was drawn with -- its label and its label size,
    /// read back out of the annotation itself (`Pass 292.0`).
    ///
    /// # Why this is public, and what it is for
    ///
    /// `Pass 287.0` made a stamp's label size a stored property and gave the
    /// operator a control over it **at authoring time**. It gave them nothing
    /// afterwards: a stamp already on the page had a size no caller could
    /// read, so a properties panel had nothing to open on. The parser existed
    /// and was private -- the consuming shell measured that and asked for
    /// exactly this.
    ///
    /// # What `None` means
    ///
    /// The annotation is not a `/Stamp`, has no readable appearance stream,
    /// or its appearance shows no text -- i.e. **this is not a stamp pdfcer
    /// can describe**. Acrobat's own custom stamps are artwork rather than a
    /// laid-out label and answer `None` here: that is the honest answer to
    /// *"what size is this stamp's text"*, not a failure.
    ///
    /// # The provenance is the part not to skip
    ///
    /// [`StampLabelParameters::size_source`] separates *the author stated it*
    /// from *pdfcer read it off the picture* from *the author stated
    /// something unreadable*. A control that opened on the number alone would
    /// present all three as the same fact.
    ///
    /// # Errors
    ///
    /// [`EditError::AnnotationNotFound`] when `annot_id` is not an annotation
    /// on any page of this session.
    pub fn stamp_label_parameters(
        self,
        annot_id: ObjId,
    ) -> Result<Option<StampLabelParameters>, EditError> {
        let (target, _all) = self.session.locate_annotation(annot_id)?;
        if target.subtype != b"Stamp" {
            return Ok(None);
        }
        let Some(Object::Dict(dict)) = self.session.value(annot_id) else {
            return Ok(None);
        };
        let dict = dict.clone();
        Ok(self.session.stamp_parameters_of(&dict))
    }

    /// **What would [`AnnotationsMut::delete_annotation`] do, without doing it?**
    ///
    /// Runs every refusal and computes every cascade count, then returns
    /// the [`AnnotationDeletion`] the real call would produce — and
    /// **mutates nothing**. Safe to call every frame from a UI.
    ///
    /// # Why a shell needs this and cannot compute it itself
    ///
    /// Two of the counts describe consequences on **other** annotations —
    /// replies that stop being replies, and group subordinates whose
    /// previously-suppressed text becomes visible (§12.5.6.2). Those are
    /// exactly the facts rule 4 says an operator must be able to see
    /// *before* they act, and decision 024 §4.4's no-confirm carve-out is
    /// conditioned on the result being visible — which a reply three rows
    /// down a scrolled list is not.
    ///
    /// A shell must not scan `/IRT` itself: the scan encodes PDF-model rules
    /// (Table 170's default `/RT`, the pop-up check), and
    /// `plan_annotation_deletion` is shared with the real verb so the warning
    /// cannot disagree with the act.
    ///
    /// # What is NOT previewed, and why the difference is safe
    ///
    /// - `appearance_streams_removed` is reported as **0**, not computed.
    ///   It is the one field with no operator-facing meaning — nobody
    ///   needs warning that an internal drawing object will be collected —
    ///   and computing it costs a reachability scan over every annotation
    ///   in the document for a number that would not be shown.
    /// - A **delegated** target (a `/Redact` mark, a ce dimension) is
    ///   reported with its [`AnnotationDeletionRoute`] and zeroed counts,
    ///   which is what the real call also returns for those routes. The
    ///   preview does **not** run the destination verb's certification
    ///   gate, so a preview can say *"this would work"* where the real
    ///   call refuses on a certified document. Named rather than fixed:
    ///   the honest fix is for those verbs to grow refusal queries of
    ///   their own, and inventing a half-answer here would be worse than
    ///   a stated gap.
    ///
    /// # Errors
    ///
    /// Exactly the refusals [`AnnotationsMut::delete_annotation`] raises for the
    /// same argument, from the same checks in the same order — so a shell
    /// that disables a control on `Err` and enables it on `Ok` is right
    /// by construction rather than by keeping two lists in step.
    pub fn annotation_deletion_preview(
        self,
        annot_id: ObjId,
    ) -> Result<AnnotationDeletion, EditError> {
        let (target, all) = self.session.locate_annotation(annot_id)?;
        self.session.annotation_deletion_guards(annot_id, &target)?;
        if let Some(route) = self.session.delegated_route_for(annot_id, &target) {
            return Ok(AnnotationDeletion {
                subtype: target.subtype_label(),
                route,
                popup_removed: false,
                parent_popup_cleared: false,
                replies_orphaned: 0,
                group_members_promoted: 0,
                appearance_streams_removed: 0,
            });
        }
        let plan = EditSession::plan_annotation_deletion(annot_id, &target, &all);
        Ok(AnnotationDeletion {
            subtype: target.subtype_label(),
            route: AnnotationDeletionRoute::General,
            popup_removed: plan.popup_removed,
            parent_popup_cleared: !plan.popup_parents_to_clear.is_empty(),
            replies_orphaned: plan.replies.len(),
            group_members_promoted: plan.group_members.len(),
            appearance_streams_removed: 0,
        })
    }

    /// Why [`AnnotationsMut::delete_annotation`] would refuse right now, or `None`.
    ///
    /// **Document-scoped only:** it answers *may annotations be deleted at
    /// all* (encryption, certification). `None` does not mean a given
    /// annotation will delete — [`AnnotationsMut::delete_annotation`] also refuses a
    /// locked one ([`EditError::AnnotationLocked`]), a `/TrapNet`
    /// ([`EditError::AnnotationIsTrapNet`]) and a widget
    /// ([`EditError::AnnotationIsWidget`]). Gate a per-annotation control on
    /// this *and* on the annotation's own flags and subtype.
    ///
    /// The third member of the [`EditSession::fill_refusal`] /
    /// [`EditSession::deletion_refusal`] family, and a **third distinct answer** —
    /// a shell that reused either of the others to gate an annotation-delete
    /// control would get it wrong in both directions:
    ///
    /// | Document | `fill_refusal` | `deletion_refusal` | this |
    /// |---|---|---|---|
    /// | Certified, `/Perms` enforced, `P = 2` | allows | refuses | **refuses** |
    /// | Certified, `/Perms` enforced, `P = 3` | allows | refuses | **allows** |
    /// | `/FieldMDP` present, uncertified | refuses | allows | **allows** |
    ///
    /// The `P = 3` row is the one worth building a query for: it is the
    /// *comment-review* certification, the case where a document was signed
    /// specifically so that reviewers could annotate it, and the strict gate
    /// turns it read-only for no reason the standard supports.
    ///
    /// A **pure query** — it reads the signature census and the trailer and
    /// mutates nothing, so it is safe to call every frame from a UI (R83:
    /// ask before offering the control).
    ///
    /// ```
    /// # use pdfcer_core::{document::Document, edit::EditSession};
    /// # fn demo(doc: Document) {
    /// let session = EditSession::new(doc);
    /// if let Some(err) = session.annotations().annotation_deletion_refusal() {
    ///     eprintln!("deleting comments is not available: {err}");
    /// }
    /// # }
    /// ```
    #[must_use]
    pub fn annotation_deletion_refusal(self) -> Option<EditError> {
        if crate::encryption_gate::forbids(&self.session.core.base, &[PermissionBit::Annotate]) {
            return Some(EditError::DocumentEncrypted);
        }
        self.session.check_certification_for_annotation().err()
    }

    /// Every annotation on page `page_index`, other than pop-ups, that
    /// [`AnnotationsMut::flatten_annotations`] would refuse, and why. Document-level
    /// refusals are [`EditSession::flatten_refusal`]'s. A pure query.
    ///
    /// # Errors
    ///
    /// [`EditError::PageOutOfRange`], [`EditError::PageTree`].
    pub fn annotation_flatten_refusals(
        self,
        page_index: usize,
    ) -> Result<Vec<AnnotFlattenRefusal>, EditError> {
        let slots = self.session.page_slots()?;
        let rotate = self.session.page_rotation_at(page_index)?;
        let page_id = slots
            .get(page_index)
            .ok_or(EditError::PageOutOfRange {
                index: page_index,
                count: slots.len(),
            })?
            .id;
        Ok(
            crate::annot::page_annotations(&self.session.graph(), page_id)
                .iter()
                .filter(|a| !a.is_popup && a.subtype != b"Popup")
                .filter_map(|a| {
                    self.session.annot_burn_plan(a, rotate).err().map(|reason| {
                        AnnotFlattenRefusal {
                            id: a.id,
                            subtype: a.subtype.clone(),
                            reason,
                        }
                    })
                })
                .collect(),
        )
    }
}
