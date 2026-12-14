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
    ///    `pdfcer_annot::verbs::appearance_streams_owned_by`.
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
            return Ok(AnnotationDeletion::delegated(
                subtype,
                AnnotationDeletionRoute::RedactionMark,
            ));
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
            return Ok(AnnotationDeletion::delegated(
                subtype,
                AnnotationDeletionRoute::Dimension,
            ));
        }
        // `General` is not a route the router returns; `None` is how it
        // says "handle it here". The match is exhaustive on purpose.
        Some(AnnotationDeletionRoute::General) | None => {}
    }

    pdfcer_annot::verbs::delete_annotation_general(this, annot_id, &target, &all)
        .map_err(EditError::from)
}
