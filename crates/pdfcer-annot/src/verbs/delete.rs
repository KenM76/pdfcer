//! The general annotation-deletion cascade: popup, `/IRT` referrers and
//! unshared appearance streams, as one undoable command.

use std::collections::BTreeSet;

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{ObjId, Object};
use pdfcer_model::page_tree;
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, ObjectWrite, Removal};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

use super::{AnnotEditError, remove_from_annots};
use crate::annot::{Annotation, page_annotations};
use crate::annot_change::{AnnotationDeletion, AnnotationDeletionRoute};

/// The two cascades a deletion decides **before** it writes anything —
/// computed once by `plan_annotation_deletion` and consumed
/// both by `delete_annotation_general` (which acts on it) and by
/// `EditSession::annotation_deletion_preview` (which only counts it).
///
/// Workspace-internal. What a caller sees is [`AnnotationDeletion`].
pub struct AnnotDeletionPlan {
    /// Objects to delete outright: the target, plus its `/Popup`
    /// companion when it has a real one.
    pub removing: Vec<ObjId>,
    /// Whether that companion was found and is being taken.
    pub popup_removed: bool,
    /// Annotations whose `/Popup` names the target — non-empty only when
    /// the target IS a pop-up being deleted directly.
    pub popup_parents_to_clear: Vec<ObjId>,
    /// `/IRT` referrers that are replies (`/RT /R`, or absent — Table
    /// 170's default).
    pub replies: Vec<ObjId>,
    /// `/IRT` referrers that are `/RT /Group` subordinates.
    pub group_members: Vec<ObjId>,
}

/// Refuse when any of `ids` is a page or a node above one: deleting it would
/// delete the page tree.
fn refuse_if_in_page_tree(core: &SessionCore, ids: &[ObjId]) -> Result<(), AnnotEditError> {
    match core.first_in_page_tree(ids)? {
        Some(id) => Err(AnnotEditError::ObjectInPageTree {
            name: "the annotation".to_owned(),
            object: id.num,
        }),
        None => Ok(()),
    }
}

/// What deleting the target would report, without writing: the dry run the
/// plan shares with [`delete_annotation_general`].
#[must_use]
pub fn preview_annotation_deletion(
    annot_id: ObjId,
    target: &Annotation,
    all: &[Annotation],
) -> AnnotationDeletion {
    let plan = plan_annotation_deletion(annot_id, target, all);
    let mut preview =
        AnnotationDeletion::delegated(target.subtype_label(), AnnotationDeletionRoute::General);
    preview.popup_removed = plan.popup_removed;
    preview.parent_popup_cleared = !plan.popup_parents_to_clear.is_empty();
    preview.replies_orphaned = plan.replies.len();
    preview.group_members_promoted = plan.group_members.len();
    preview
}

/// Decide cascades 1 and 2 for a deletion, without touching anything.
///
/// # Why this is extracted rather than inlined where it is used
///
/// `Self::annotation_deletion_preview` must answer *"what would this
/// delete take with it?"* and `Self::delete_annotation` must then
/// **do** exactly that. If the two computed it separately, a shell's
/// warning and the engine's behaviour could disagree — and they would
/// disagree silently, since nothing compares them. A tooltip promising
/// *"2 replies will be kept"* over a verb that deletes them is worse
/// than no tooltip at all.
///
/// So it is one function, it is pure (an associated function, taking
/// no `&self`, so it *cannot* consult session state the preview and
/// the delete might see differently), and both call it.
///
/// `all` must be every annotation on every page. A reply may live on a
/// **different page** from the annotation it replies to — nothing in
/// §12.5.6.2 binds a thread to one page — so a per-page scan would
/// under-report, which is the failure mode that matters here: an
/// operator warned about 1 reply when there are 4.
pub fn plan_annotation_deletion(
    annot_id: ObjId,
    target: &Annotation,
    all: &[Annotation],
) -> AnnotDeletionPlan {
    // CASCADE 1, forward: this annotation's own pop-up window goes with
    // it. §12.5.6.14 says a pop-up "shall not appear alone"; §12.5.6.2
    // NOTE 2 is the sharper reason — an orphaned pop-up starts
    // displaying its OWN `/Contents`, i.e. a copy of the comment just
    // deleted would reappear.
    let mut removing: Vec<ObjId> = vec![annot_id];
    let popup_removed = target.popup.is_some_and(|p| {
        // Guarded rather than trusted: a `/Popup` pointing at something
        // that is not a pop-up on this document's `/Annots` is a
        // dangling or mis-typed reference, and following it would delete
        // an object whose role pdfcer has not established.
        let is_real = all
            .iter()
            .any(|a| a.id == Some(p) && a.is_popup && a.id != Some(annot_id));
        if is_real {
            removing.push(p);
        }
        is_real
    });

    // CASCADE 1, reverse: a pop-up being deleted directly leaves its
    // parent naming a gone object.
    //
    // The parent is found by scanning for whoever names THIS object,
    // not by reading the pop-up's own Table 183 `/Parent`. The parent's
    // `/Popup` is the authoritative direction, and this also copes with
    // the malformed-but-real case of a `/Parent` that disagrees with
    // its claimed parent's `/Popup`.
    let popup_parents_to_clear: Vec<ObjId> = if target.is_popup {
        all.iter()
            .filter(|a| a.popup == Some(annot_id))
            .filter_map(|a| a.id)
            .collect()
    } else {
        Vec::new()
    };

    // CASCADE 2: split the `/IRT` referrers by what `/RT` says, because
    // the two suffer different consequences and the operator is told
    // about them separately. `is_group_subordinate` applies Table 170's
    // default (`R`) for an absent `/RT`, so an implicit reply lands in
    // `replies` — which is the ordinary case, not the exotic one.
    let (mut replies, mut group_members): (Vec<ObjId>, Vec<ObjId>) = (Vec::new(), Vec::new());
    for referrer in all
        .iter()
        .filter(|a| a.in_reply_to == Some(annot_id))
        .filter(|a| a.id.is_some_and(|id| !removing.contains(&id)))
    {
        let Some(id) = referrer.id else { continue };
        if referrer.is_group_subordinate() {
            group_members.push(id);
        } else {
            replies.push(id);
        }
    }

    AnnotDeletionPlan {
        removing,
        popup_removed,
        popup_parents_to_clear,
        replies,
        group_members,
    }
}

/// Every appearance stream reachable from `removing`'s `/AP` that no
/// **surviving** annotation also reaches.
///
/// # Why a reachability test rather than "delete the annotation's own"
///
/// `Self::delete_redaction_mark` can delete its `/AP` `/N`
/// unconditionally because `Self::add_redaction` authored that stream
/// for that mark and nothing else can be pointing at it. The general
/// verb has no such knowledge: it deletes annotations pdfcer did not
/// author, and a producer that stamps forty identical "DRAFT" marks on
/// forty pages by referencing **one** appearance stream is doing
/// something entirely legal (§12.5.5 places the same `/BBox` into forty
/// different `/Rect`s). Deleting that stream with the first stamp would
/// blank the other thirty-nine.
///
/// The other direction is just as real: leaving every appearance stream
/// behind orphans a stream in every subsequent save, which is exactly
/// the outcome `Self::delete_redaction_mark` deletes its own `/AP` to
/// avoid.
///
/// # What is collected, and the bound this test has
///
/// All of `/AP` `/N`, `/R` and `/D` (Table 168), and for each, every
/// value if it is an appearance-**state sub-dictionary** rather than a
/// single stream — a check box's `/Off` state is as much this
/// annotation's stream as its `/Yes` state is.
///
/// **The survivor set is the document's annotations, not the whole
/// object graph.** A stream referenced from somewhere that is not an
/// annotation `/AP` — a page's `/Resources` `/XObject`, another
/// stream's resource dictionary — is not seen, so it would be deleted.
/// The bound is stated rather than closed because closing it means a
/// whole-document reference count, which pdfcer does not have and which
/// this Pass is not the place to introduce; and because an appearance
/// stream doubling as a page XObject is a shape no producer in the
/// corpus emits. **If that changes, this is the function to fix**, and
/// the fix is a reference census, not a special case here.
///
/// # EVERY COLLECTED OBJECT MUST BE A STREAM (`Pass 191.0`)
///
/// §12.5.5 is unambiguous and it is the whole guard: *"Each appearance
/// stream **is a form XObject**"*, and where Table 168's `/N`, `/R` or
/// `/D` holds a subdictionary instead, *"the subdictionary **shall
/// define multiple appearance streams** corresponding to different
/// appearance states"*. So every value this function reaches — directly
/// under `/AP`, or one level down inside an appearance-state
/// subdictionary — **shall resolve to a stream**. Anything else is not
/// an appearance stream, is therefore not this annotation's to delete,
/// and is dropped rather than doomed.
///
/// **Without that test this function was a deletion primitive pointed at
/// an attacker-chosen object.** Measured on
/// `fuzz/corpus/annot_delete_sequence/seed_openbug_badkid_dupobjnum.bin`:
/// a `/Stamp` whose `/AP` `/N` referenced a **`/Widget` dictionary**
/// rather than a stream fell into the subdictionary branch, so *every
/// reference inside that widget* was harvested as an "appearance state"
/// — including its `/P`, which points at the **page**. The page was
/// deleted, `cut_selection` returned `Ok`, and `to_full_bytes` wrote a
/// 904-byte file that reloads with `PageTreeError::BadKid`. In a release
/// build nothing complained: `debug_assert_page_tree_still_walks` is
/// compiled out, and the incremental path happened to refuse this
/// particular document for an unrelated reason (a recovered base xref),
/// which is precisely the kind of accident that lets a route be sized as
/// harmless. `save_full` — the sanctioned path for a recovered document,
/// and so the one an operator actually reaches — carried it through.
///
/// Note *which* check closes this, because the narrower one would not.
/// Refusing structural objects by name (catalog, `/Pages`, `/Page`) is
/// what `Self::annotation_deletion_guards` does for the deletion
/// *target*, and it would have caught this reproducer — while leaving
/// every other non-stream reachable. The type test is **categorical**:
/// a font dictionary, a `/Metadata` reference, an `/AcroForm`, an
/// unrelated annotation are all equally not-a-stream, and none of them
/// needs to be enumerated for this to hold. This is `R219`'s widened
/// trigger applied on purpose — *a guard written for one carrier is a
/// claim about a class* — so the guard is written about the class.
///
/// It costs nothing a conforming file would miss: a real appearance
/// stream passes, and this function's entire output is fed to deletion.
pub fn appearance_streams_owned_by(
    core: &SessionCore,
    removing: &[ObjId],
    all: &[Annotation],
) -> Vec<ObjId> {
    let graph = core;
    let streams_of = |id: ObjId| -> Vec<ObjId> {
        let mut out = Vec::new();
        let Some(ap) = core
            .value(id)
            .and_then(Object::as_dict)
            .and_then(|d| d.get(b"AP").cloned())
            .map(|o| graph.resolve(&o).clone())
        else {
            return out;
        };
        let Some(ap) = ap.as_dict() else { return out };
        // §12.5.5: an appearance stream IS a form XObject, so nothing
        // this collects may be doomed unless it resolves to a stream.
        // See the "EVERY COLLECTED OBJECT MUST BE A STREAM" section
        // above for the measured defect this closes; the test is applied
        // at the single point every branch below funnels through, so a
        // future fourth branch cannot bypass it by omission.
        let push_if_stream = |r: ObjId, out: &mut Vec<ObjId>| push_look(graph, r, out);
        for key in [b"N".as_slice(), b"R".as_slice(), b"D".as_slice()] {
            let Some(entry) = ap.get(key) else { continue };
            if let Some(r) = entry.as_reference() {
                // A `/N` that resolves to a DICTIONARY is a state
                // sub-dictionary reached through a reference; its own
                // object is not a stream to delete, but its members are.
                //
                // A dictionary here is only an appearance-state
                // subdictionary if §12.5.5 says it is — "the
                // subdictionary shall define multiple appearance
                // streams". A dictionary whose members are NOT streams
                // is some other object the file pointed `/AP` at, and
                // harvesting its references is how a `/Widget`'s `/P`
                // once got the page deleted.
                match graph.resolved(r) {
                    Object::Dict(states) => {
                        for member in states.iter().filter_map(|(_, v)| v.as_reference()) {
                            push_if_stream(member, &mut out);
                        }
                    }
                    Object::Stream(_) => push_if_stream(r, &mut out),
                    // Neither a stream nor a subdictionary: not an
                    // appearance at all. Dropped, not doomed.
                    _ => {}
                }
            } else if let Some(states) = entry.as_dict() {
                for member in states.iter().filter_map(|(_, v)| v.as_reference()) {
                    push_if_stream(member, &mut out);
                }
            }
        }
        out
    };

    let mut doomed: BTreeSet<ObjId> = BTreeSet::new();
    for id in removing {
        doomed.extend(streams_of(*id));
    }
    // Anything a SURVIVOR also points at is spared. Survivors are every
    // modelled annotation that is not itself being removed.
    for annot in all {
        let Some(id) = annot.id else { continue };
        if removing.contains(&id) {
            continue;
        }
        for shared in streams_of(id) {
            doomed.remove(&shared);
        }
    }
    doomed.into_iter().collect()
}

/// Collects `r` when it is a stream, with the group form it paints when it
/// is a look drawn at the annotation's `/CA`.
fn push_look(graph: &SessionCore, r: ObjId, out: &mut Vec<ObjId>) {
    if let Object::Stream(stream) = graph.resolved(r) {
        out.push(r);
        out.extend(super::ap_opacity::opacity_group_of(graph, &stream.dict).map(|g| g.look_id));
    }
}

/// Cascade 1, write half: every parent that named the doomed pop-up stops naming it.
fn unlink_parent_popups(
    core: &SessionCore,
    popup_parents: Vec<ObjId>,
    objects: &mut Vec<ObjectWrite>,
) -> bool {
    // ---- CASCADE 1 (write half): a parent that named this pop-up stops
    // naming it. pdfcer POLICY, not a spec requirement — §7.3.10 makes the
    // dangling reference legal — so it is disclosed, not done quietly.
    let mut cleared = false;
    for parent in popup_parents {
        if let Some(Object::Dict(d)) = core.value(parent) {
            let mut updated = d.clone();
            updated.remove(b"Popup");
            objects.push(ObjectWrite {
                id: parent,
                before: core.state.get(&parent).cloned(),
                after: Some(Object::Dict(updated)),
            });
            cleared = true;
        }
    }
    cleared
}

/// Cascade 2, write half: referrers keep existing, minus `/IRT` and `/RT`.
fn unlink_referrers(
    core: &SessionCore,
    referrers: impl Iterator<Item = ObjId>,
    objects: &mut Vec<ObjectWrite>,
) {
    // ---- CASCADE 2 (write half): /IRT referrers. Un-linked, never
    // deleted.
    for id in referrers {
        let Some(Object::Dict(d)) = core.value(id) else {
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
            before: core.state.get(&id).cloned(),
            after: Some(Object::Dict(updated)),
        });
    }
}

/// Patch every page whose `/Annots` lists a doomed object.
fn patch_page_annots(
    core: &SessionCore,
    removing: &[ObjId],
    objects: &mut Vec<ObjectWrite>,
) -> Result<(), AnnotEditError> {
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
    for slot in &page_tree::page_slots(core)? {
        let listed = page_annotations(core, slot.id)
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
        let Some(Object::Dict(page_dict)) = core.value(pid) else {
            return Err(AnnotEditError::NotADictionary {
                id: pid,
                key: "Annots",
            });
        };
        let mut updated = page_dict.clone();
        match remove_from_annots(core, &mut updated, removing) {
            Some(shared) => objects.push(shared),
            None => objects.push(core.dict_write(pid, updated)),
        }
    }
    Ok(())
}

/// Workspace-internal body of the general route of
/// `AnnotationsMut::delete_annotation`: the caller has located the target,
/// run the refusals and ruled out the delegated routes.
///
/// # Errors
///
/// [`AnnotEditError::ObjectInPageTree`] and [`AnnotEditError::NotADictionary`];
/// every refusal happens before any mutation.
pub fn delete_annotation_general<H: SessionHost + ?Sized>(
    host: &mut H,
    annot_id: ObjId,
    target: &Annotation,
    all: &[Annotation],
) -> Result<AnnotationDeletion, AnnotEditError> {
    let subtype = target.subtype_label();
    let plan = plan_annotation_deletion(annot_id, target, all);
    let AnnotDeletionPlan {
        removing,
        popup_removed,
        popup_parents_to_clear,
        replies,
        group_members,
    } = plan;

    // The caller's guards ran on the target alone, but the command deletes a
    // SET: cascade 1 adds the `/Popup` the target names, and the plan's own
    // popup test (listed in `/Annots`, `/Subtype /Popup`) is attacker-writable,
    // so a page or the catalog can reach `removals` through it. Re-check the set.
    refuse_if_in_page_tree(host.core(), &removing)?;

    let (replies_orphaned, group_members_promoted) = (replies.len(), group_members.len());
    let mut objects: Vec<ObjectWrite> = Vec::new();

    let parent_popup_cleared =
        unlink_parent_popups(host.core(), popup_parents_to_clear, &mut objects);

    unlink_referrers(
        host.core(),
        replies.iter().chain(group_members.iter()).copied(),
        &mut objects,
    );

    // ---- CASCADE 3: appearance streams nothing else needs.
    let ap_ids = appearance_streams_owned_by(host.core(), &removing, all);

    patch_page_annots(host.core(), &removing, &mut objects)?;

    let removals: Vec<Removal> = removing
        .iter()
        .copied()
        .chain(ap_ids.iter().copied())
        .filter(|id| host.core().base.get(*id).is_some() || host.core().state.contains_key(id))
        .map(|id| Removal {
            id,
            was_deleted: host.core().deleted.contains(&id),
            is_deleted: true,
        })
        .collect();

    apply::commit(
        host,
        Command {
            kind: CommandKind::DeleteAnnotation,
            objects,
            removals,
            trailer: None,
        },
    );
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
