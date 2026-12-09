//! Deleting annotations.

use crate::edit::*;

impl AnnotationsMut<'_> {
    /// **Delete any annotation**, with every dependent object and reference
    /// it leaves behind handled in the same undoable command (`Pass 38.5`).
    ///
    /// This is the general verb the four specialised ones
    /// ([`EditSession::delete_redaction_mark`], [`crate::edit::DimensionsMut::delete_dimension`],
    /// [`EditSession::delete_field`], [`EditSession::delete_widget`]) were each carved out
    /// of. Until it existed, an operator could *author* a highlight, a
    /// square, a FreeText note or a stamp and had no way to remove one:
    /// pdfcer's only deletion paths were the three that knew about their own
    /// annotation kind, and every other subtype — including every annotation
    /// pdfcer did not author — was permanent.
    ///
    /// # Routing, not absorbing (see [`AnnotationDeletionRoute`])
    ///
    /// Three kinds carry obligations a generic `/Annots` removal cannot know
    /// about, so this verb dispatches to the verb that does:
    ///
    /// | Target | Route | Why it cannot be generic |
    /// |---|---|---|
    /// | `/Redact`, unapplied | [`EditSession::delete_redaction_mark`] | The undo sentence is *"I decided not to redact that"*, a different claim from *"delete annotation"* — that verb's own doc comment requires the distinction be kept. |
    /// | ce dimension | [`crate::edit::DimensionsMut::delete_dimension`] | A `/PieceInfo` sidecar record backs it; leaving it would keep a dimension the annotation no longer supports. |
    /// | `/Widget` | **refused**, not routed | Widget-or-whole-field is the caller's choice, not a guess — see [`EditError::AnnotationIsWidget`]. |
    ///
    /// # First, the clause that reframes all three cascades
    ///
    /// **§7.3.10: *"An indirect reference to an undefined object shall not
    /// be considered an error by a conforming reader; it shall be treated
    /// as a reference to the null object."*** So a dangling `/IRT`,
    /// `/Popup` or `/Parent` is **legal**, and none of what follows may be
    /// justified as "otherwise the file is corrupt." It would not be. The
    /// reasons below are narrower and better than that, and each is stated
    /// at its real strength — which is the point of writing them down.
    ///
    /// # The three cascades
    ///
    /// 1. **`/Popup` companion — deleted.** §12.5.6.14 says a pop-up
    ///    *"**shall not appear alone**"*, which is the `shall`; but the
    ///    standard also makes Table 183's `/Parent` **Optional**, so it
    ///    contradicts itself and this is an ambiguity, not a settled rule.
    ///    **The deciding argument is §12.5.6.2 NOTE 2**, and it is a
    ///    behavioural one: *"If an annotation has no parent, the `Contents`
    ///    entry **shall** represent the text of the annotation, otherwise
    ///    it shall be ignored by a conforming reader."* An orphaned pop-up
    ///    therefore does not fall silent — **it starts displaying its own
    ///    `/Contents`, which is a copy of the comment just deleted.** A
    ///    deletion that made the deleted text reappear would be the worst
    ///    possible outcome for this verb, so the pair goes together.
    ///    Reported as [`AnnotationDeletion::popup_removed`] regardless: the
    ///    operator named one object and two went.
    /// 2. **`/IRT` referrers — kept, un-linked (`/IRT` **and** `/RT`), and
    ///    counted.** The un-linking is **required**, and not for the reason
    ///    it first appears: Table 170's `/IRT` row reads *"(**Required if
    ///    an `RT` entry is present**, otherwise optional)"*, so an
    ///    annotation left holding `/RT` with no `/IRT` is **missing a
    ///    conditionally-required entry — the only actual conformance defect
    ///    anywhere in this cascade.** Removing `/IRT` alone is equally
    ///    wrong in the other direction: Table 170 gives `/RT` **default
    ///    value `R`**, so stripping only `/IRT` would silently reclassify a
    ///    `/Group` subordinate as a reply. **Both keys, or neither.**
    ///
    ///    What is *not* done — deleting the referrers, or re-parenting them
    ///    to a surviving sibling — is `Pass 50.0`'s `/SeparationInfo`
    ///    posture: **repair the structural invariant, refuse to guess the
    ///    semantic one.** Deleting them would destroy text the operator did
    ///    not name; re-parenting would invent a conversation. Deleting a
    ///    whole thread is therefore N calls, and that is the honest cost.
    /// 3. **`/AP` streams — deleted only when unshared.** See
    ///    [`EditSession::appearance_streams_owned_by`].
    ///
    /// # What this verb does NOT do, named so it is not assumed
    ///
    /// - **It does not remove content from the file.** Per Annex H.7.3,
    ///   *"although the two objects have been deleted, they are still
    ///   present in the file"* — an incremental save appends a free-list
    ///   entry, it does not overwrite bytes. **Deleting a comment is not
    ///   redacting it**, and a caller whose operator might believe
    ///   otherwise must say so. A full rewrite drops the bytes; the default
    ///   save mode does not.
    /// - **It does not chase `/S /Hide` actions.** §12.6.4.10 Table 210
    ///   makes such an action's `/T` Required, and it may name this
    ///   annotation. Left dangling — §7.3.10 makes that legal — and
    ///   deliberately **not** reported, because finding them means walking
    ///   every annotation's `/A` and `/AA`, every outline entry and every
    ///   named JavaScript, which is a document-wide reference census this
    ///   Pass does not build. Named here so the gap is a decision rather
    ///   than an oversight.
    /// - **It does not update `/StructParent` or the structure tree's
    ///   `/OBJR` back-reference** (§14.7.4.3/.4). Same reasoning; tagged-PDF
    ///   structure maintenance is its own unbuilt Pass.
    ///
    /// # Certification: this is the FIRST pdfcer operation `/P 3` permits
    ///
    /// Every other structural verb in this module takes
    /// [`EditSession::check_certification`], which refuses on **any** enforced
    /// `/Perms` `/DocMDP` regardless of `/P` — correct until now, because as
    /// [`crate::signature::SignatureCensus::forbids_structural_change`]'s own
    /// doc comment put it, *"no `P` value's permitted list contains any
    /// operation pdfcer can currently perform."*
    ///
    /// Annotation deletion breaks that. §12.8.2.2 Table 254 `P = 3`:
    /// *"Permitted changes shall be the same as for 2, as well as
    /// **annotation creation, deletion, and modification**"*. So this verb
    /// takes [`EditSession::check_certification_for_annotation`] — refusing at
    /// `P = 1` and `P = 2`, permitting at `P = 3` — and a certified
    /// comment-review document, which is exactly what `P = 3` is *for*,
    /// stops being read-only for no reason.
    ///
    /// A delegated route runs the **destination verb's** gate, and the two
    /// destinations now differ — correctly, and the difference is the
    /// clause, not an accident:
    ///
    /// - [`EditSession::delete_redaction_mark`] takes the **annotation** gate, same
    ///   as this verb. Removing an unapplied mark is annotation deletion and
    ///   nothing else.
    /// - [`crate::edit::DimensionsMut::delete_dimension`] keeps the **strict** gate, because it
    ///   also rewrites the catalog `/PieceInfo` sidecar — not an annotation
    ///   change, and not in Table 254's `P = 3` list.
    ///
    /// So on a `/P 3` document, deleting a ce dimension is refused while
    /// deleting every other annotation is allowed. That is the standard's
    /// answer, not pdfcer's preference.
    ///
    /// # Errors
    ///
    /// [`EditError::AnnotationNotFound`] for an id on no page's `/Annots`
    /// (including a stale id from an undone command);
    /// [`EditError::AnnotationLocked`] (§12.5.3 Table 165 bit 8 — the only
    /// refusal here the standard itself requires);
    /// [`EditError::AnnotationIsTrapNet`];
    /// [`EditError::AnnotationIsWidget`]; [`EditError::DocumentEncrypted`];
    /// [`EditError::CertificationForbidsChange`] at `/P` 1 or 2 with
    /// `/Perms` enforced; [`EditError::PageTree`]. Every refusal happens
    /// before any mutation.
    ///
    /// ```
    /// # use pdfcer_core::{document::Document, edit::EditSession, object::ObjId};
    /// # fn demo(doc: Document, id: ObjId) -> Result<(), Box<dyn std::error::Error>> {
    /// let mut session = EditSession::new(doc);
    /// let gone = session.annotations_mut().delete_annotation(id)?;
    /// if gone.replies_orphaned > 0 {
    ///     // Rule 4: say it. These annotations still exist and are now
    ///     // top-level comments, which is not what the operator asked for.
    ///     eprintln!("{} repl(ies) are no longer part of a thread", gone.replies_orphaned);
    /// }
    /// # Ok(()) }
    /// ```
    pub fn delete_annotation(&mut self, annot_id: ObjId) -> Result<AnnotationDeletion, EditError> {
        delete_annotation(self.session, annot_id)
    }
}

fn delete_annotation(
    this: &mut EditSession,
    annot_id: ObjId,
) -> Result<AnnotationDeletion, EditError> {
    // ---- LOCATE first, so "not an annotation" is reported as such
    // rather than masked by a certification refusal the caller would
    // then chase on the wrong object. `all` is every annotation on every
    // page, because a reply may live on a DIFFERENT page from the
    // comment it replies to (nothing in §12.5.6.2 binds a thread to one
    // page) and a per-page scan would miss it.
    let (target, all) = this.locate_annotation(annot_id)?;
    let subtype = target.subtype_label();

    // ---- REFUSE. Same checks, same order, as the preview — shared so
    // a shell's enabled/disabled decision cannot drift from this.
    this.annotation_deletion_guards(annot_id, &target)?;

    // ---- ROUTE. Each destination runs its OWN guards (the strict
    // certification gate, in both cases), which is why routing happens
    // after this verb's guards rather than instead of them.
    match this.delegated_route_for(annot_id, &target) {
        Some(AnnotationDeletionRoute::RedactionMark) => {
            this.redaction_mut().delete_redaction_mark(annot_id)?;
            return Ok(AnnotationDeletion {
                subtype,
                route: AnnotationDeletionRoute::RedactionMark,
                popup_removed: false,
                parent_popup_cleared: false,
                replies_orphaned: 0,
                group_members_promoted: 0,
                // NOT 1. The destination verb returns `()` and does
                // not say how many streams it took — a redaction mark
                // or a ce dimension with no `/AP` at all takes none —
                // and this project has already paid for a wrong number
                // sitting beside a right one more than once. 0 with a
                // documented meaning ("not tracked across a
                // delegation", see `AnnotationDeletion`) beats a
                // plausible guess that is sometimes false.
                appearance_streams_removed: 0,
            });
        }
        Some(AnnotationDeletionRoute::Dimension) => {
            // Re-resolved rather than threaded through the route enum:
            // the route says WHICH verb, the model says which object,
            // and a `DimensionId` smuggled through a routing enum would
            // make the enum about two things.
            let dim = pdfcer_dimension::verbs::read_model(&this.core)
                .dimensions()
                .iter()
                .find(|d| d.annot == Some(annot_id))
                .map(|d| d.id)
                .ok_or(EditError::AnnotationNotFound { id: annot_id })?;
            this.dimensions_mut().delete_dimension(dim)?;
            return Ok(AnnotationDeletion {
                subtype,
                route: AnnotationDeletionRoute::Dimension,
                popup_removed: false,
                parent_popup_cleared: false,
                replies_orphaned: 0,
                group_members_promoted: 0,
                // NOT 1. The destination verb returns `()` and does
                // not say how many streams it took — a redaction mark
                // or a ce dimension with no `/AP` at all takes none —
                // and this project has already paid for a wrong number
                // sitting beside a right one more than once. 0 with a
                // documented meaning ("not tracked across a
                // delegation", see `AnnotationDeletion`) beats a
                // plausible guess that is sometimes false.
                appearance_streams_removed: 0,
            });
        }
        // `General` is not a route the router returns; `None` is how it
        // says "handle it here". Both matched explicitly, and NO
        // wildcard arm: `AnnotationDeletionRoute` is `#[non_exhaustive]`
        // for downstream crates but exhaustive *here*, so omitting the
        // wildcard makes a future variant a compile error at this exact
        // site rather than a silent fall-through onto the general
        // cascade — which would run the wrong deletion on it.
        Some(AnnotationDeletionRoute::General) | None => {}
    }

    // ---- THE PLAN. Cascades 1 and 2 are decided here, by a pure
    // function shared with `annotation_deletion_preview` — see
    // `plan_annotation_deletion` for why that sharing is load-bearing
    // rather than tidy.
    let plan = EditSession::plan_annotation_deletion(annot_id, &target, &all);
    let AnnotDeletionPlan {
        removing,
        popup_removed,
        popup_parents_to_clear,
        replies,
        group_members,
    } = plan;

    // THE GUARDS RAN ON THE TARGET; THE COMMAND DELETES A SET. `annotation_deletion_guards` was applied to
    // `annot_id` far above, and cascade 1 then adds the `/Popup` this
    // annotation names -- so an id nobody guarded reaches `removals`.
    //
    // The plan's own popup test is a real check but not this one: it
    // requires the pointee to be listed in some page's `/Annots` and to
    // carry `/Subtype /Popup`, and BOTH ARE ATTACKER-WRITABLE. A page or
    // the catalog listed in `/Annots` with `/Subtype /Popup` added, named
    // by a victim annotation's `/Popup`, satisfies it exactly.
    //
    // Re-checking `annot_id` is redundant and deliberate: a guard over the
    // whole SET cannot be out-flanked by a cascade added later.
    this.refuse_if_in_page_tree("the annotation", &removing)?;

    let (replies_orphaned, group_members_promoted) = (replies.len(), group_members.len());
    let mut objects: Vec<ObjectWrite> = Vec::new();

    // ---- CASCADE 1 (write half): a parent that named this pop-up stops
    // naming it. pdfcer POLICY, not a spec requirement — §7.3.10 makes the
    // dangling reference legal — so it is disclosed, not done quietly.
    let mut parent_popup_cleared = false;
    for parent in popup_parents_to_clear {
        if let Some(Object::Dict(d)) = this.value(parent) {
            let mut updated = d.clone();
            updated.remove(b"Popup");
            objects.push(ObjectWrite {
                id: parent,
                before: this.core.state.get(&parent).cloned(),
                after: Some(Object::Dict(updated)),
            });
            parent_popup_cleared = true;
        }
    }

    // ---- CASCADE 2 (write half): /IRT referrers. Un-linked, never
    // deleted.
    for id in replies.iter().chain(group_members.iter()).copied() {
        let Some(Object::Dict(d)) = this.value(id) else {
            continue;
        };
        let mut updated = d.clone();
        // BOTH KEYS, OR NEITHER — and each direction is wrong for its
        // own reason, which is why this is two lines and a paragraph
        // rather than one obvious line.
        //
        // Dropping `/IRT` and KEEPING `/RT` leaves a missing
        // conditionally-required entry: Table 170's `/IRT` row is
        // "Required if an RT entry is present". That is the only real
        // conformance defect this whole cascade can produce.
        //
        // Dropping `/RT` and KEEPING `/IRT` is worse than untidy:
        // Table 170 gives `/RT` DEFAULT VALUE `R`, so a `/Group`
        // subordinate would silently become a reply — the model would
        // change meaning with no key changing visibly.
        //
        // (Neither is about the dangling reference itself. §7.3.10
        // makes a reference to a deleted object null, not an error.)
        updated.remove(b"IRT");
        updated.remove(b"RT");
        objects.push(ObjectWrite {
            id,
            before: this.core.state.get(&id).cloned(),
            after: Some(Object::Dict(updated)),
        });
    }

    // ---- CASCADE 3: appearance streams nothing else needs.
    let ap_ids = this.appearance_streams_owned_by(&removing, &all);

    // ---- The /Annots patch. Same helper, same two array shapes, as
    // redaction-mark and ce-dimension removal: `Some` for an indirect
    // array (patch THAT object, leave the page dict alone), `None` for
    // an inline one (already composed into `updated`).
    //
    // EVERY page that lists anything being removed is patched, not just
    // the target's. §12.5.2 says an annotation dictionary *"shall be
    // referenced from the `Annots` array of only one page"*, so in a
    // conforming file this loop finds exactly one page per removed
    // object — but a `/Popup` may legally sit on a different page from
    // its parent, so "one page" is not "one page for the whole
    // command". Sweeping every page also survives the malformed
    // multiply-listed case without leaving half the references behind.
    let mut pages_touched: Vec<ObjId> = Vec::new();
    for slot in &this.page_slots()? {
        let listed = crate::annot::page_annotations(&this.graph(), slot.id)
            .iter()
            .any(|a| a.id.is_some_and(|id| removing.contains(&id)));
        if listed {
            pages_touched.push(slot.id);
        }
    }
    debug_assert!(
        !pages_touched.is_empty(),
        "the target was located on some page, so at least that page must be patched"
    );
    for pid in pages_touched {
        let Some(Object::Dict(page_dict)) = this.value(pid) else {
            return Err(EditError::NotADictionary {
                id: pid,
                key: "Annots",
            });
        };
        let mut updated = page_dict.clone();
        match this.remove_from_annots(&mut updated, &removing)? {
            Some(shared) => objects.push(shared),
            None => objects.push(this.core.dict_write(pid, updated)),
        }
    }

    let removals: Vec<Removal> = removing
        .iter()
        .copied()
        .chain(ap_ids.iter().copied())
        .filter(|id| this.core.base.get(*id).is_some() || this.core.state.contains_key(id))
        .map(|id| Removal {
            id,
            was_deleted: this.core.deleted.contains(&id),
            is_deleted: true,
        })
        .collect();

    this.commit(Command {
        kind: CommandKind::DeleteAnnotation,
        objects,
        removals,
        trailer: None,
    });
    Ok(AnnotationDeletion {
        subtype,
        route: AnnotationDeletionRoute::General,
        popup_removed,
        parent_popup_cleared,
        replies_orphaned,
        group_members_promoted,
        appearance_streams_removed: ap_ids.len(),
    })
}
