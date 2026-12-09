//! Marking an area for redaction, and deleting a mark.

use super::RedactionsMut;
use crate::edit::*;

impl RedactionsMut<'_> {
    /// Author a `/Redact` redaction **mark** onto a page
    /// (§12.5.6.23) — the non-destructive first phase.
    ///
    /// The mark is a reviewable, saveable, round-trippable annotation
    /// (fuzzy-never-sneaky): the document can be saved marked-but-not-
    /// applied, and the operator can move or delete the mark before
    /// committing. The destructive removal is a **separate** operation
    /// ([`crate::redact::apply_redactions`], R52 — apply is never a side
    /// effect of marking, and is separately confirmed).
    ///
    /// Shares every guard, the R45 staging buffer, and the X7 `/Annots`
    /// copy-on-write path with [`EditSession::add_markup`]. The authored
    /// preview appearance is a **red outline** (never a solid fill), so a
    /// marked region can never be mistaken for a completed redaction.
    ///
    /// # Errors
    ///
    /// The same guards as [`EditSession::add_markup`].
    pub fn add_redaction(
        &mut self,
        page_index: usize,
        spec: &annot_author::RedactSpec,
    ) -> Result<ObjId, EditError> {
        add_redaction(self.session, page_index, spec)
    }

    /// Remove ONE unapplied `/Redact` mark from the document, as a single
    /// undoable command — the per-mark reject that makes a bulk
    /// [`Self::mark_redactions_by_search`] batch reviewable (rule 4), which
    /// a stack-shaped undo cannot.
    ///
    /// Refuses anything whose `/Subtype` is not `/Redact`; general deletion
    /// is `delete_annotation`.
    ///
    /// # What it changes
    ///
    /// 1. the reference is dropped from its page's `/Annots` (via
    ///    `remove_from_annots`, so inline, shared-indirect and
    ///    copy-on-write arrays are handled once);
    /// 2. the annotation and its `/AP` `/N` stream are marked deleted.
    ///
    /// **It changes nothing about the page's content**: an unapplied mark
    /// removed nothing, so there is nothing to restore. That is why this
    /// needs no confirmation while [`crate::redact::apply_redactions`] does.
    ///
    /// # Errors
    ///
    /// [`EditError::NotARedactionMark`] if `annot_id` is not a `/Redact`
    /// annotation listed on a page (including a stale id from an already-
    /// removed mark); [`EditError::DocumentEncrypted`];
    /// [`EditError::CertificationForbidsChange`];
    /// [`EditError::PageTree`]. Every refusal happens before any mutation.
    pub fn delete_redaction_mark(&mut self, annot_id: ObjId) -> Result<(), EditError> {
        delete_redaction_mark(self.session, annot_id)
    }
}

fn add_redaction(
    this: &mut EditSession,
    page_index: usize,
    spec: &annot_author::RedactSpec,
) -> Result<ObjId, EditError> {
    if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::Annotate]) {
        return Err(EditError::DocumentEncrypted);
    }
    // The ANNOTATION-aware gate: marking is not applying. A `/Redact` mark
    // is an annotation (§12.5.6.23), so authoring one is "annotation
    // creation" under §12.8.2.2 Table 254, which `P = 3` permits. Applying
    // rewrites content streams and never comes through this gate.
    this.check_certification_for_annotation()?;
    if spec.quads.is_empty() {
        return Err(EditError::EmptyGeometry);
    }

    let slots = this.page_slots()?;
    let count = slots.len();
    let page_id = slots
        .get(page_index)
        .ok_or(EditError::PageOutOfRange {
            index: page_index,
            count,
        })?
        .id;

    let suppressed = this.core.base.suppressed_object_count();
    if suppressed > 0 {
        return Err(EditError::ObjectCreationWouldExposeHiddenObjects { count: suppressed });
    }

    let authored = annot_author::build_redact_mark(spec);
    let ap_id = ObjId::new(this.alloc_number()?, 0);
    let annot_id = ObjId::new(this.alloc_number()?, 0);

    let mut ap_dict = authored.ap_dict;
    ap_dict.insert(
        Name::from(b"Length"),
        Object::Integer(i64::try_from(authored.ap_content.len()).unwrap_or(i64::MAX)),
    );
    let ap_span = this.stage_bytes(&authored.ap_content);
    let ap_stream = Object::Stream(Stream {
        dict: ap_dict,
        data_span: ap_span,
    });

    let mut annot = authored.annot;
    let mut ap = Dict::new();
    ap.insert(Name::from(b"N"), Object::Reference(ap_id));
    annot.insert(Name::from(b"AP"), Object::Dict(ap));
    annot.insert(Name::from(b"P"), Object::Reference(page_id));
    // No /F Print: a redaction MARK is transient review state, not
    // page content — it must not print, and it is removed on apply.

    let mut annots_writes = this.annots_writes(page_id, annot_id, &slots)?;
    let mut objects = vec![
        ObjectWrite {
            id: ap_id,
            before: None,
            after: Some(ap_stream),
        },
        ObjectWrite {
            id: annot_id,
            before: None,
            after: Some(Object::Dict(annot)),
        },
    ];
    objects.append(&mut annots_writes);

    this.commit(Command {
        kind: CommandKind::AddAnnotation {
            kind: AnnotKind::Redact,
        },
        objects,
        removals: Vec::new(),
        trailer: None,
    });
    Ok(annot_id)
}

fn delete_redaction_mark(this: &mut EditSession, annot_id: ObjId) -> Result<(), EditError> {
    if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::Annotate]) {
        return Err(EditError::DocumentEncrypted);
    }
    // The ANNOTATION-aware gate (`Pass 38.5`) — removing a mark is
    // annotation deletion and nothing else, which §12.8.2.2 Table 254
    // `P = 3` permits. It also removes NOTHING from the document: an
    // unapplied mark never took anything away, so this is the reverse
    // of marking, not the reverse of redacting.
    //
    // This matters beyond the direct caller. `delete_annotation` ROUTES
    // a `/Redact` target here, so before this change a `/P 3` document
    // let pdfcer delete every annotation EXCEPT a redaction mark — and
    // the routing would have made that look like a bug in the general
    // verb rather than in this one's gate.
    this.check_certification_for_annotation()?;

    // Locate the mark by walking the SESSION's own page list and
    // annotations — never the base document — so a mark authored this
    // session is findable. `crate::redact::redaction_marks` is the one
    // definition of "what is a /Redact mark", reused rather than
    // re-derived, which is what keeps the review list, the status-bar
    // census and this deletion agreeing about the same set of objects.
    let marks = crate::redact::redaction_marks(&this.graph());
    let mark = marks
        .iter()
        .find(|m| m.annot_id == annot_id)
        .ok_or(EditError::NotARedactionMark { id: annot_id })?;
    let slots = this.page_slots()?;
    let page_id = slots
        .get(mark.page_index)
        .ok_or(EditError::NotARedactionMark { id: annot_id })?
        .id;

    // The target's own structural guard lives here, not in the caller:
    // `delete_annotation` routes here after its guards, but shells call this
    // verb directly. Re-running it on the routed path is idempotent.
    this.refuse_if_in_page_tree("the redaction mark", &[annot_id])?;

    // The mark's own appearance stream, if it has one. Resolved before
    // any mutation; a mark with no /AP simply contributes nothing.
    let ap_id = this
        .value(annot_id)
        .and_then(Object::as_dict)
        .and_then(|d| d.get(b"AP").cloned())
        .map(|ap| this.graph().resolve(&ap).clone())
        .and_then(|ap| {
            ap.as_dict()
                .and_then(|d| d.get(b"N").and_then(Object::as_reference))
        });

    let Some(Object::Dict(page_dict)) = this.value(page_id) else {
        return Err(EditError::NotADictionary {
            id: page_id,
            key: "Annots",
        });
    };
    let mut updated = page_dict.clone();
    let mut objects: Vec<ObjectWrite> = Vec::new();
    // `remove_from_annots` returns `Some(write)` when `/Annots` is an
    // indirect array (the patch lands on THAT object, and the page dict
    // is untouched) and `None` when it is inline (the patch is already
    // composed into `updated`). Writing the page dict in the indirect
    // case would be a no-op write that inflates the dirty set.
    match this.remove_from_annots(&mut updated, &[annot_id])? {
        Some(shared) => objects.push(shared),
        None => objects.push(this.core.dict_write(page_id, updated)),
    }

    // Collateral filter: a mark is recognised by attacker-writable facts
    // (listed in `/Annots`, `/Subtype /Redact`), so its `/AP` `/N` may point
    // anywhere. Filtered rather than refused, so a malformed `/AP` cannot
    // make the mark undeletable.
    let ap_id = ap_id.filter(|id| this.core.resolves_to_stream(*id));

    let mut removals: Vec<Removal> = Vec::new();
    for id in std::iter::once(annot_id).chain(ap_id) {
        if this.core.base.get(id).is_some() || this.core.state.contains_key(&id) {
            removals.push(Removal {
                id,
                was_deleted: this.core.deleted.contains(&id),
                is_deleted: true,
            });
        }
    }

    this.commit(Command {
        kind: CommandKind::DeleteRedactionMark,
        objects,
        removals,
        trailer: None,
    });
    Ok(())
}
