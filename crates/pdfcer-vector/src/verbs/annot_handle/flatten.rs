//! Flattening annotations into page content.

use super::*;
use pdfcer_model::page_tree::PageSlot;

impl<H: AnnotHost> AnnotationsMut<'_, H> {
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
    /// streams are not rewritten. The annotation's `/CA` is not applied: with
    /// an appearance stream "the appearance stream shall specify any
    /// transparency" (ISO 32000-1 Table 170), as the default render draws
    /// it. One with `/OC` is burned inside a form carrying that `/OC`
    /// (§8.11.3.3), so it stays on its layer.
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
    /// - [`AnnotEditError::PageOutOfRange`].
    /// - [`AnnotEditError::AnnotationNotFound`] — a named id is not an annotation
    ///   on that page.
    /// - [`AnnotEditError::AnnotationNotFlattenable`] — a named annotation is
    ///   refused.
    /// - The `Forms::flatten_refusal` set: [`AnnotEditError::DocumentEncrypted`],
    ///   [`AnnotEditError::CertificationForbidsChange`],
    ///   [`AnnotEditError::ObjectCreationWouldExposeHiddenObjects`]; and
    ///   [`AnnotEditError::ObjectNumbersExhausted`], [`AnnotEditError::PageTree`].
    pub fn flatten_annotations(
        &mut self,
        page_index: usize,
        ids: Option<&[ObjId]>,
    ) -> Result<AnnotFlattenOutcome, H::Error> {
        flatten_annotations(self.session, page_index, ids)
    }
}

type Burnable<'a> = Vec<(&'a Annotation, ObjId, [f64; 6])>;

fn flatten_annotations<H: AnnotHost>(
    this: &mut H,
    page_index: usize,
    ids: Option<&[ObjId]>,
) -> Result<AnnotFlattenOutcome, H::Error> {
    pdfcer_forms::verbs::flatten::flatten_guards(this.core())?;
    let slots = this.page_slots()?;
    let rotate = this.page_rotation_at(page_index)?;
    let page_id = slots
        .get(page_index)
        .ok_or(AnnotEditError::PageOutOfRange {
            index: page_index,
            count: slots.len(),
        })?
        .id;
    let on_page = pdfcer_annot::annot::page_annotations(this.core(), page_id);
    let mut outcome = AnnotFlattenOutcome::default();
    let chosen = choose_burnable(&*this, &on_page, rotate, ids, &mut outcome)?;
    if chosen.is_empty() {
        return Ok(outcome);
    }

    // Everything else is read before the first write.
    let all: Vec<Annotation> = slots
        .iter()
        .flat_map(|s| pdfcer_annot::annot::page_annotations(this.core(), s.id))
        .collect();
    let linked = linked_ids(&chosen, &all);
    outcome.popups_removed = linked.popups_removed;
    let carried = CarriedProperties::of(this.core(), &chosen);
    let flattened = chosen.len();
    let burns: Vec<AnnotBurn> = chosen
        .iter()
        .map(|(a, ap, cm)| this.annot_burn_of(a, *ap, *cm))
        .collect();
    drop(chosen);
    drop(on_page);
    if let Some(id) = this.core().first_in_page_tree(&linked.removing)? {
        return Err(AnnotEditError::ObjectInPageTree {
            name: "the flattened annotation".to_owned(),
            object: id.num,
        }
        .into());
    }

    let mut objects: Vec<ObjectWrite> = Vec::new();
    let (overlay_id, xobjects) =
        this.burn_overlay(burns, page_id, &slots, &mut objects, &mut outcome)?;
    patch_listing_pages(
        this,
        &slots,
        page_id,
        (overlay_id, &xobjects),
        &linked.removing,
        &mut objects,
    )?;
    objects.extend(unlink_replies(this.core(), &linked.replies));
    let removals = removals_of(this.core(), &linked.removing);

    flatten_dimensions::release_flattened_dimensions(
        &*this,
        &linked.removing,
        &mut objects,
        &mut outcome,
    )?;
    outcome.changed = true;
    outcome.flattened = flattened;
    outcome.replies_unlinked = linked.replies.len();
    let notes = flatten_notes(&outcome, page_index, &carried);
    outcome.disclosures.splice(0..0, notes);

    this.commit(Command {
        kind: CommandKind::FlattenAnnotations { count: flattened },
        objects,
        removals,
        trailer: None,
    });
    Ok(outcome)
}

/// The annotations to burn, with their appearance and placement, in `/Annots`
/// order. With explicit `ids`, any that cannot be burned is a refusal; without
/// them the refusals are recorded on `outcome` and skipped.
fn choose_burnable<'a, H: AnnotHost>(
    this: &H,
    on_page: &'a [Annotation],
    rotate: u16,
    ids: Option<&[ObjId]>,
    outcome: &mut AnnotFlattenOutcome,
) -> Result<Burnable<'a>, H::Error> {
    let wanted: Option<BTreeSet<ObjId>> = match ids {
        None => None,
        Some(ids) => {
            for &id in ids {
                let Some(a) = on_page.iter().find(|a| a.id == Some(id)) else {
                    return Err(AnnotEditError::AnnotationNotFound { id }.into());
                };
                if let Err(reason) = this.annot_burn_plan(a, rotate) {
                    return Err(AnnotEditError::AnnotationNotFlattenable { id, reason }.into());
                }
            }
            Some(ids.iter().copied().collect())
        }
    };
    let mut chosen: Burnable<'a> = Vec::new();
    for a in on_page {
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
    Ok(chosen)
}

/// What goes away with the burned annotations, and what is left pointing at
/// them.
struct LinkedIds {
    /// The burned annotations and their pop-ups.
    removing: Vec<ObjId>,
    /// Replies that lose their `/IRT`.
    replies: Vec<ObjId>,
    popups_removed: usize,
}

fn linked_ids(chosen: &Burnable<'_>, all: &[Annotation]) -> LinkedIds {
    let flat_ids: BTreeSet<ObjId> = chosen.iter().filter_map(|(a, _, _)| a.id).collect();
    let mut removing: Vec<ObjId> = chosen.iter().filter_map(|(a, _, _)| a.id).collect();
    let mut popups_removed = 0usize;
    for (a, _, _) in chosen {
        if let Some(p) = a.popup
            && !removing.contains(&p)
            && all.iter().any(|x| x.id == Some(p) && x.is_popup)
        {
            removing.push(p);
            popups_removed = popups_removed.saturating_add(1);
        }
    }
    let mut replies: Vec<ObjId> = Vec::new();
    for x in all {
        if let Some(id) = x.id
            && x.in_reply_to.is_some_and(|t| flat_ids.contains(&t))
            && !removing.contains(&id)
            && !replies.contains(&id)
        {
            replies.push(id);
        }
    }
    LinkedIds {
        removing,
        replies,
        popups_removed,
    }
}

/// Counts of properties the burn changes the meaning of, for the disclosure.
struct CarriedProperties {
    struct_parents: usize,
    unprinted: usize,
    no_zoom: usize,
}

impl CarriedProperties {
    fn of(core: &SessionCore, chosen: &Burnable<'_>) -> Self {
        let struct_parents = chosen
            .iter()
            .filter(|(a, _, _)| {
                a.id.and_then(|id| {
                    pdfcer_model::graph::ObjectGraph::resolved(core, id)
                        .as_dict()
                        .cloned()
                })
                .is_some_and(|d| d.contains_key(b"StructParent"))
            })
            .count();
        Self {
            struct_parents,
            unprinted: chosen.iter().filter(|(a, _, _)| !a.flags.print()).count(),
            no_zoom: chosen.iter().filter(|(a, _, _)| a.flags.no_zoom()).count(),
        }
    }
}

/// Every page listing a removed id is patched: a pop-up may sit on a
/// different page from its parent. One write per id (see `flatten_fields`),
/// so a shared indirect `/Annots` is written once.
fn patch_listing_pages<H: AnnotHost>(
    this: &mut H,
    slots: &[PageSlot],
    page_id: ObjId,
    overlay: (ObjId, &[(Vec<u8>, ObjId)]),
    removing: &[ObjId],
    objects: &mut Vec<ObjectWrite>,
) -> Result<(), H::Error> {
    let (overlay_id, xobjects) = overlay;
    let mut wrap = None;
    let mut written: BTreeSet<ObjId> = BTreeSet::new();
    for slot in slots {
        let listed = slot.id == page_id
            || pdfcer_annot::annot::page_annotations(this.core(), slot.id)
                .iter()
                .any(|a| a.id.is_some_and(|id| removing.contains(&id)));
        if !listed {
            continue;
        }
        let Some(Object::Dict(page_dict)) = this.core().value(slot.id) else {
            return Err(AnnotEditError::NotADictionary {
                id: slot.id,
                key: "Annots",
            }
            .into());
        };
        let mut updated = page_dict.clone();
        if slot.id == page_id {
            this.append_page_content(&mut updated, overlay_id, &mut wrap, objects)?;
            this.add_page_xobjects(&mut updated, page_id, xobjects, slots);
        }
        if let Some(shared) = this.remove_from_annots(&mut updated, removing)
            && written.insert(shared.id)
        {
            objects.push(shared);
        }
        if written.insert(slot.id) {
            objects.push(this.core().dict_write(slot.id, updated));
        }
    }
    Ok(())
}

/// Writes that drop `/IRT` and `/RT` from each reply.
fn unlink_replies(core: &SessionCore, replies: &[ObjId]) -> Vec<ObjectWrite> {
    let mut writes = Vec::new();
    for id in replies {
        let Some(Object::Dict(d)) = core.value(*id) else {
            continue;
        };
        let mut updated = d.clone();
        // Both or neither: Table 170 requires /IRT when /RT is present.
        updated.remove(b"IRT");
        updated.remove(b"RT");
        writes.push(ObjectWrite {
            id: *id,
            before: core.state.get(id).cloned(),
            after: Some(Object::Dict(updated)),
        });
    }
    writes
}

fn flatten_notes(
    outcome: &AnnotFlattenOutcome,
    page_index: usize,
    carried: &CarriedProperties,
) -> Vec<String> {
    let flattened = outcome.flattened;
    let mut notes = vec![format!(
        "burned {flattened} annotation(s) into page {}; they are page content now, not annotations",
        page_index.saturating_add(1)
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
    if carried.struct_parents > 0 {
        notes.push(format!(
            "{} had a structure-tree entry that now names a deleted object",
            carried.struct_parents
        ));
    }
    if carried.unprinted > 0 {
        notes.push(format!("{} set not to print now print", carried.unprinted));
    }
    if carried.no_zoom > 0 {
        notes.push(format!(
            "{} set not to zoom now scale with the page",
            carried.no_zoom
        ));
    }
    notes.push(
        "an incremental save keeps them in the previous revision; a full rewrite removes them"
            .to_owned(),
    );
    notes
}

/// Delete records for the ids that exist, keeping each id's prior deleted flag.
fn removals_of(core: &SessionCore, removing: &[ObjId]) -> Vec<Removal> {
    removing
        .iter()
        .copied()
        .filter(|id| core.base.get(*id).is_some() || core.state.contains_key(id))
        .map(|id| Removal {
            id,
            was_deleted: core.deleted.contains(&id),
            is_deleted: true,
        })
        .collect()
}
