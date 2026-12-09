//! Flattening annotations into page content.

use crate::edit::*;

impl AnnotationsMut<'_> {
    /// Burn annotations into page `page_index`'s content and remove them, so
    /// the page looks the same and they are no longer annotations.
    ///
    /// `ids = Some(&[…])` burns exactly those annotations, which must be on
    /// that page; `None` burns every one that can be burned and reports the
    /// rest in [`AnnotFlattenOutcome::skipped`]. Refusals are listed on
    /// [`AnnotFlattenRefusalReason`]; widgets go through
    /// [`EditSession::flatten_fields`].
    ///
    /// Each annotation's normal appearance (§12.5.5) is invoked from a new
    /// content stream appended to the page, placed by the same §12.5.5
    /// algorithm render uses, in `/Annots` order. The original content
    /// streams are not rewritten. An annotation with `/CA` below 1 is burned
    /// inside a transparency group (§11.6.6) painted at that alpha, which is
    /// how the annotation itself composites; one with `/OC` is burned inside
    /// a form carrying that `/OC` (§8.11.3.3), so it stays on its layer.
    ///
    /// The annotation dictionaries are deleted, with the pop-up each names;
    /// their appearance streams stay as page resources. Replies whose `/IRT`
    /// names a flattened annotation lose `/IRT` and `/RT`. Disclosed (rule
    /// 4): pop-ups removed, replies un-linked, `/StructParent` references
    /// left dangling, annotations set not to print that now print, `NoZoom`
    /// annotations that now scale, and that an incremental save keeps them
    /// in the previous revision.
    ///
    /// One undo entry, [`CommandKind::FlattenAnnotations`]. Nothing to burn
    /// writes nothing and returns `changed: false`.
    ///
    /// # Errors
    ///
    /// - [`EditError::PageOutOfRange`].
    /// - [`EditError::AnnotationNotFound`] — a named id is not an annotation
    ///   on that page.
    /// - [`EditError::AnnotationNotFlattenable`] — a named annotation is
    ///   refused.
    /// - The [`EditSession::flatten_refusal`] set: [`EditError::DocumentEncrypted`],
    ///   [`EditError::CertificationForbidsChange`],
    ///   [`EditError::ObjectCreationWouldExposeHiddenObjects`]; and
    ///   [`EditError::ObjectNumbersExhausted`], [`EditError::PageTree`].
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use pdfcer_core::edit::EditSession;
    /// # fn run(session: &mut EditSession) -> Result<(), Box<dyn std::error::Error>> {
    /// let outcome = session.annotations_mut().flatten_annotations(0, None)?;
    /// for skipped in &outcome.skipped {
    ///     println!("kept {:?}: {}", skipped.id, skipped.reason);
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub fn flatten_annotations(
        &mut self,
        page_index: usize,
        ids: Option<&[ObjId]>,
    ) -> Result<AnnotFlattenOutcome, EditError> {
        flatten_annotations(self.session, page_index, ids)
    }
}

fn flatten_annotations(
    this: &mut EditSession,
    page_index: usize,
    ids: Option<&[ObjId]>,
) -> Result<AnnotFlattenOutcome, EditError> {
    this.flatten_guards()?;
    let slots = this.page_slots()?;
    let rotate = this.page_rotation_at(page_index)?;
    let page_id = slots
        .get(page_index)
        .ok_or(EditError::PageOutOfRange {
            index: page_index,
            count: slots.len(),
        })?
        .id;
    let graph = this.graph();
    let on_page = crate::annot::page_annotations(&graph, page_id);
    let mut outcome = AnnotFlattenOutcome::default();

    let wanted: Option<BTreeSet<ObjId>> = match ids {
        None => None,
        Some(ids) => {
            for &id in ids {
                let Some(a) = on_page.iter().find(|a| a.id == Some(id)) else {
                    return Err(EditError::AnnotationNotFound { id });
                };
                if let Err(reason) = this.annot_burn_plan(a, rotate) {
                    return Err(EditError::AnnotationNotFlattenable { id, reason });
                }
            }
            Some(ids.iter().copied().collect())
        }
    };
    // (annotation, appearance stream, placement) in `/Annots` order.
    let mut chosen: Vec<(&crate::annot::Annotation, ObjId, [f64; 6])> = Vec::new();
    for a in &on_page {
        if let Some(w) = &wanted {
            if a.id.is_some_and(|id| w.contains(&id))
                && let Ok((ap, cm)) = this.annot_burn_plan(a, rotate)
            {
                chosen.push((a, ap, cm));
            }
            continue;
        }
        if a.is_popup || a.subtype == b"Popup" {
            continue;
        }
        match this.annot_burn_plan(a, rotate) {
            Ok((ap, cm)) => chosen.push((a, ap, cm)),
            Err(reason) => outcome.skipped.push(AnnotFlattenRefusal {
                id: a.id,
                subtype: a.subtype.clone(),
                reason,
            }),
        }
    }
    if !outcome.skipped.is_empty() {
        outcome.disclosures.push(format!(
            "left {} annotation(s) in place that cannot be flattened",
            outcome.skipped.len()
        ));
    }
    if chosen.is_empty() {
        return Ok(outcome);
    }

    // Everything else is read before the first write.
    let all: Vec<crate::annot::Annotation> = slots
        .iter()
        .flat_map(|s| crate::annot::page_annotations(&graph, s.id))
        .collect();
    let flat_ids: BTreeSet<ObjId> = chosen.iter().filter_map(|(a, _, _)| a.id).collect();
    let mut removing: Vec<ObjId> = chosen.iter().filter_map(|(a, _, _)| a.id).collect();
    for (a, _, _) in &chosen {
        if let Some(p) = a.popup
            && !removing.contains(&p)
            && all.iter().any(|x| x.id == Some(p) && x.is_popup)
        {
            removing.push(p);
            outcome.popups_removed += 1;
        }
    }
    let mut replies: Vec<ObjId> = Vec::new();
    for x in &all {
        if let Some(id) = x.id
            && x.in_reply_to.is_some_and(|t| flat_ids.contains(&t))
            && !removing.contains(&id)
            && !replies.contains(&id)
        {
            replies.push(id);
        }
    }
    let struct_parents = chosen
        .iter()
        .filter(|(a, _, _)| {
            a.id.and_then(|id| graph.resolved(id).as_dict().cloned())
                .is_some_and(|d| d.contains_key(b"StructParent"))
        })
        .count();
    let unprinted = chosen.iter().filter(|(a, _, _)| !a.flags.print()).count();
    let no_zoom = chosen.iter().filter(|(a, _, _)| a.flags.no_zoom()).count();
    let flattened = chosen.len();
    let burns: Vec<AnnotBurn> = chosen
        .iter()
        .map(|(a, ap, cm)| this.annot_burn_of(a, *ap, *cm))
        .collect();
    drop(on_page);
    this.refuse_if_in_page_tree("the flattened annotation", &removing)?;

    let mut objects: Vec<ObjectWrite> = Vec::new();
    let mut wrap = None;
    let (overlay_id, xobjects) =
        this.burn_overlay(burns, page_id, &slots, &mut objects, &mut outcome)?;

    // Every page listing a removed id is patched: a pop-up may sit on a
    // different page from its parent. One write per id (see
    // `flatten_fields`), so a shared indirect `/Annots` is written once.
    let mut written: BTreeSet<ObjId> = BTreeSet::new();
    for slot in &slots {
        let listed = slot.id == page_id
            || crate::annot::page_annotations(&this.graph(), slot.id)
                .iter()
                .any(|a| a.id.is_some_and(|id| removing.contains(&id)));
        if !listed {
            continue;
        }
        let Some(Object::Dict(page_dict)) = this.value(slot.id) else {
            return Err(EditError::NotADictionary {
                id: slot.id,
                key: "Annots",
            });
        };
        let mut updated = page_dict.clone();
        if slot.id == page_id {
            this.append_page_content(&mut updated, overlay_id, &mut wrap, &mut objects)?;
            this.add_page_xobjects(&mut updated, page_id, &xobjects, &slots);
        }
        if let Some(shared) = this.remove_from_annots(&mut updated, &removing)?
            && written.insert(shared.id)
        {
            objects.push(shared);
        }
        if written.insert(slot.id) {
            objects.push(this.core.dict_write(slot.id, updated));
        }
    }
    for id in &replies {
        let Some(Object::Dict(d)) = this.value(*id) else {
            continue;
        };
        let mut updated = d.clone();
        // Both or neither: Table 170 requires /IRT when /RT is present.
        updated.remove(b"IRT");
        updated.remove(b"RT");
        objects.push(ObjectWrite {
            id: *id,
            before: this.core.state.get(id).cloned(),
            after: Some(Object::Dict(updated)),
        });
    }
    let removals: Vec<Removal> = removing
        .iter()
        .copied()
        .filter(|id| this.core.base.get(*id).is_some() || this.core.state.contains_key(id))
        .map(|id| Removal {
            id,
            was_deleted: this.core.deleted.contains(&id),
            is_deleted: true,
        })
        .collect();

    this.release_flattened_dimensions(&removing, &mut objects, &mut outcome)?;
    outcome.changed = true;
    outcome.flattened = flattened;
    outcome.replies_unlinked = replies.len();
    let mut notes = vec![format!(
        "burned {flattened} annotation(s) into page {}; they are page content now, not annotations",
        page_index + 1
    )];
    if outcome.layered > 0 {
        notes.push(format!("{} stay on their layer", outcome.layered));
    }
    if outcome.popups_removed > 0 {
        notes.push(format!(
            "removed {} pop-up window(s) with them",
            outcome.popups_removed
        ));
    }
    if outcome.replies_unlinked > 0 {
        notes.push(format!(
            "{} repl(ies) no longer point at a flattened annotation",
            outcome.replies_unlinked
        ));
    }
    if struct_parents > 0 {
        notes.push(format!(
            "{struct_parents} had a structure-tree entry that now names a deleted object"
        ));
    }
    if unprinted > 0 {
        notes.push(format!("{unprinted} set not to print now print"));
    }
    if no_zoom > 0 {
        notes.push(format!("{no_zoom} set not to zoom now scale with the page"));
    }
    notes.push(
        "an incremental save keeps them in the previous revision; a full rewrite removes them"
            .to_owned(),
    );
    outcome.disclosures.splice(0..0, notes);

    this.commit(Command {
        kind: CommandKind::FlattenAnnotations { count: flattened },
        objects,
        removals,
        trailer: None,
    });
    Ok(outcome)
}
