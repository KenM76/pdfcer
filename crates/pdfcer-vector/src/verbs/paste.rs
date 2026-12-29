//! Pasting an object clip onto a page: the content, its resources and the
//! annotations the clip carries.

use std::collections::BTreeMap;

use pdfcer_annot::options::QuadPointOrder;
use pdfcer_dimension::{Anchor, DimensionId, Resolved};
use pdfcer_model::object::{Dict, Name, ObjId, Object, Stream};
use pdfcer_model::page_tree;
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::materialize::{self, MaterializeError};
use pdfcer_session::page_overlay::append_page_content;
use pdfcer_session::session::SessionCore;

use super::ObjectEditError;
use super::paste_annot::{self, PasteAnnotError};
use super::surgery;
use crate::annot_outcome::PasteOutcome;
use crate::{ClipAnnotation, Matrix, ObjectClip, PastePlan, plan_paste};

/// One carried ce dimension's source id and its `(point, anchor)` pairs.
pub type PastedAnchors = Vec<(DimensionId, Vec<(usize, Anchor)>)>;

/// The two steps of a paste that touch the ce-dimension model, which the host
/// owns.
pub trait PasteHost: SessionHost {
    /// What a ce-dimension step refuses with.
    type Refusal;

    /// The annotation `/QuadPoints` corner order the session was opened with.
    fn quad_point_order(&self) -> QuadPointOrder;

    /// Place one carried ce dimension; records its source id and anchors for
    /// [`Self::attach_pasted_anchors`].
    ///
    /// # Errors
    ///
    /// The host's refusal.
    fn paste_clip_dimension(
        &mut self,
        page_index: usize,
        annotation: &ClipAnnotation,
        at: Matrix,
        disclosures: &mut Vec<String>,
        pasted_ids: &mut BTreeMap<DimensionId, DimensionId>,
        anchored: &mut PastedAnchors,
    ) -> Result<(), Self::Refusal>;

    /// Re-point the pasted ce dimensions' anchors; returns the anchor report.
    ///
    /// # Errors
    ///
    /// The host's refusal.
    fn attach_pasted_anchors(
        &mut self,
        pasted: &BTreeMap<DimensionId, DimensionId>,
        anchored: &PastedAnchors,
        disclosures: &mut Vec<String>,
    ) -> Result<Vec<Resolved>, Self::Refusal>;
}

/// A refusal from the paste verbs; core maps each variant onto `EditError`.
#[derive(Debug)]
pub enum PasteError<R> {
    /// See [`ObjectEditError`].
    Object(ObjectEditError),
    /// See [`PasteAnnotError`].
    Annot(PasteAnnotError),
    /// The host's own refusal.
    Host(R),
}

impl<R> From<ObjectEditError> for PasteError<R> {
    fn from(e: ObjectEditError) -> Self {
        Self::Object(e)
    }
}

impl<R> From<PasteAnnotError> for PasteError<R> {
    fn from(e: PasteAnnotError) -> Self {
        Self::Annot(e)
    }
}

impl<R> From<MaterializeError> for PasteError<R> {
    fn from(e: MaterializeError) -> Self {
        Self::Annot(e.into())
    }
}

/// The destination page's identity, its resolved resources and the
/// [`PastePlan`], shared by the paste and its preview. Allocates and commits
/// nothing.
///
/// # Errors
///
/// The document forbids the change, the page is out of range or the clip is
/// inconsistent.
pub fn plan_paste_at(
    core: &SessionCore,
    page_index: usize,
    clip: &ObjectClip,
    at: Matrix,
) -> Result<(PastePlan, ObjId, Dict), ObjectEditError> {
    surgery::guard(core)?;
    // An annotation-only clip needs no page resources (§7.7.3.3 makes
    // `/Resources` required, which `pages_in` enforces), so a blank page
    // accepts a pasted comment.
    if clip.is_empty() {
        let slots = page_tree::page_slots(core)?;
        let page = slots
            .get(page_index)
            .ok_or(ObjectEditError::PageOutOfRange {
                index: page_index,
                count: slots.len(),
            })?;
        let empty = Dict::new();
        let mut plan = plan_paste(clip, &empty, at)?;
        // The planner unions the bounds of the (absent) items; the clip's own
        // bbox already includes the annotation rectangles.
        plan.bbox = crate::clip::transformed_bounds(clip.bbox(), at);
        return Ok((plan, page.id, empty));
    }
    let pages = page_tree::pages_in(core)?;
    let page = pages
        .get(page_index)
        .ok_or(ObjectEditError::PageOutOfRange {
            index: page_index,
            count: pages.len(),
        })?;
    let plan = plan_paste(clip, &page.resources, at)?;
    Ok((plan, page.id, (*page.resources).clone()))
}

/// What [`paste_objects_unlayered`] and [`paste_clip_annotations`] would
/// place, without placing it (`Pass 120.0`).
///
/// Shares [`plan_paste_at`] with the paste itself, so `Ok` here is the
/// predicate for the paste not refusing on the same arguments. The annotation
/// half is **counted**, not planned: authoring an annotation needs a mutable
/// host, so a preview owes the count and the refusals, both derivable from the
/// clip alone. That is also why the unsupported-kind disclosure is built here
/// as well as in the verb, with the same strings.
///
/// # Errors
///
/// Exactly what [`plan_paste_at`] returns for the same arguments.
pub fn paste_preview(
    core: &SessionCore,
    page_index: usize,
    clip: &ObjectClip,
    at: Matrix,
) -> Result<PasteOutcome, ObjectEditError> {
    let (plan, _page_id, _resources) = plan_paste_at(core, page_index, clip, at)?;
    let mut annotations_pasted = 0u64;
    let mut disclosures = Vec::new();
    for annotation in &clip.annotations {
        match annotation {
            ClipAnnotation::Unsupported { subtype } => {
                disclosures.push(unsupported_paste_reason(subtype));
            }
            _ => annotations_pasted = annotations_pasted.saturating_add(1),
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

/// What [`paste_clip_annotations`] placed: the count, the disclosures and
/// the dimension anchors it resolved.
pub type AnnotationsPasted = (u64, Vec<String>, Vec<Resolved>);

/// Place the clip's annotations on `page_index`, transformed by `at`.
///
/// Returns the count placed, the disclosures owed and the ce-dimension anchor
/// report. Each annotation is its own undo entry, after the content command.
///
/// # Errors
///
/// A placement or the host refuses.
pub fn paste_clip_annotations<H: PasteHost>(
    host: &mut H,
    page_index: usize,
    clip: &ObjectClip,
    at: Matrix,
) -> Result<AnnotationsPasted, PasteError<H::Refusal>> {
    let mut placed = 0u64;
    let mut disclosures = Vec::new();
    let mut pasted_ids = BTreeMap::new();
    let mut anchored = Vec::new();
    for annotation in &clip.annotations {
        match annotation {
            ClipAnnotation::Dimension { .. } => {
                host.paste_clip_dimension(
                    page_index,
                    annotation,
                    at,
                    &mut disclosures,
                    &mut pasted_ids,
                    &mut anchored,
                )
                .map_err(PasteError::Host)?;
                placed = placed.saturating_add(1);
            }
            ClipAnnotation::Raw(raw) => {
                let order = host.quad_point_order();
                paste_annot::paste_raw_annotation(
                    host,
                    order,
                    page_index,
                    raw,
                    at,
                    &mut disclosures,
                )?;
                placed = placed.saturating_add(1);
            }
            ClipAnnotation::Unsupported { subtype } => {
                disclosures.push(unsupported_paste_reason(subtype));
            }
        }
    }
    let report = host
        .attach_pasted_anchors(&pasted_ids, &anchored, &mut disclosures)
        .map_err(PasteError::Host)?;
    Ok((placed, disclosures, report))
}

/// Paste `clip` onto `page_index` with no layer binding.
///
/// # Errors
///
/// As [`plan_paste_at`], plus a placement or the host refusing.
pub fn paste_objects_unlayered<H: PasteHost>(
    host: &mut H,
    page_index: usize,
    clip: &ObjectClip,
    at: Matrix,
) -> Result<(PasteOutcome, Vec<Resolved>), PasteError<H::Refusal>> {
    let (plan, page_id, page_resources) = plan_paste_at(host.core(), page_index, clip, at)?;
    let (items, resources_added) = if plan.items == 0 {
        (0, 0)
    } else {
        commit_content(host, &plan, page_id, &page_resources, clip)?;
        (plan.items as u64, plan.resources.len() as u64)
    };
    let (annotations_pasted, mut disclosures, report) =
        paste_clip_annotations(host, page_index, clip, at)?;
    disclosures.extend(unthreaded_reply_disclosure(clip));
    let dropped_keys = pasted_dropped_keys(clip);
    disclosures.extend(dropped_keys_disclosure(&dropped_keys));
    let outcome = PasteOutcome {
        objects_pasted: items,
        annotations_pasted,
        resources_added,
        bbox: plan.bbox,
        replies_unthreaded: clip.replies_unthreaded,
        dropped_keys,
        disclosures,
    };
    Ok((outcome, report))
}

/// Import the clip's resource closure, append the planned content stream and
/// rewrite the page's `/Contents` and `/Resources` in one command.
fn commit_content<H: SessionHost, R>(
    host: &mut H,
    plan: &PastePlan,
    page_id: ObjId,
    page_resources: &Dict,
    clip: &ObjectClip,
) -> Result<(), PasteError<R>> {
    let mut imported: BTreeMap<u32, ObjId> = BTreeMap::new();
    let mut objects: Vec<ObjectWrite> = Vec::new();
    let mut wrap = None;
    materialize::materialize_all(host.core_mut(), &clip.objects, &mut imported, &mut objects)?;

    let core = host.core_mut();
    let content_id = ObjId::new(
        core.alloc_number()
            .ok_or(ObjectEditError::ObjectNumbersExhausted)?,
        0,
    );
    let span = core.stage_bytes(&plan.content);
    let mut sdict = Dict::new();
    sdict.insert(
        Name::from(b"Length"),
        Object::Integer(i64::try_from(plan.content.len()).unwrap_or(i64::MAX)),
    );
    objects.push(ObjectWrite {
        id: content_id,
        before: None,
        after: Some(Object::Stream(Stream {
            dict: sdict,
            data_span: span,
        })),
    });

    // ONE page-dictionary write carrying both page mutations.
    let Some(Object::Dict(page_dict)) = core.value(page_id) else {
        return Err(ObjectEditError::NotADictionary {
            id: page_id,
            key: "Contents",
        }
        .into());
    };
    let mut updated = page_dict.clone();
    append_page_content(core, &mut updated, content_id, &mut wrap, &mut objects)
        .ok_or(ObjectEditError::ObjectNumbersExhausted)?;
    let resources = {
        let view = core.view();
        crate::clip::paste_resource_dict(page_resources, plan, &imported, &|o: &Object| {
            pdfcer_model::graph::ObjectGraph::resolve(&view, o).clone()
        })
    };
    updated.insert(Name::from(b"Resources"), Object::Dict(resources));
    objects.push(ObjectWrite {
        id: page_id,
        before: core.state.get(&page_id).cloned(),
        after: Some(Object::Dict(updated)),
    });
    apply::commit(
        host,
        Command {
            kind: CommandKind::PasteObjects,
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );
    Ok(())
}

/// The paste disclosure for replies whose `/IRT` link the clip dropped
/// (`Pass 253.4`); `None` when there were none.
pub fn unthreaded_reply_disclosure(clip: &crate::ObjectClip) -> Option<String> {
    (clip.replies_unthreaded > 0).then(|| {
        format!(
            "paste: {} annotation(s) were replies; the reply link was not carried, so they arrive as separate comments",
            clip.replies_unthreaded
        )
    })
}

/// [`PasteOutcome::dropped_keys`](crate::annot_outcome::PasteOutcome::dropped_keys) for `clip`: read from the clip alone, so
/// the verb and `EditSession::paste_preview` report the same counts.
pub fn pasted_dropped_keys(clip: &crate::ObjectClip) -> BTreeMap<String, u64> {
    let mut dropped = BTreeMap::new();
    for annotation in &clip.annotations {
        if let crate::ClipAnnotation::Raw(raw) | crate::ClipAnnotation::Dimension { raw, .. } =
            annotation
        {
            pdfcer_session::carry::count_markers(
                &raw.dict,
                super::paste_annot::PASTE_DROPPED_ANNOT_KEYS,
                &mut dropped,
            );
        }
    }
    dropped
}

/// The disclosure for [`pasted_dropped_keys`]; `IRT` is left to
/// [`unthreaded_reply_disclosure`].
pub fn dropped_keys_disclosure(dropped: &BTreeMap<String, u64>) -> Option<String> {
    let what = |key: &str| match key {
        "StructParent" => Some("its structure-tree entry (tags)"),
        "Popup" => Some("its pop-up window"),
        _ => None,
    };
    let parts: Vec<String> = dropped
        .iter()
        .filter_map(|(k, n)| what(k).map(|w| format!("{n} lost {w}")))
        .collect();
    (!parts.is_empty()).then(|| {
        format!(
            "paste: pasted annotations named objects in the document they were copied from, which were not carried: {}",
            parts.join("; ")
        )
    })
}

/// Why a particular annotation `/Subtype` was not pasted (`Pass 168.0`).
///
/// # This exists because the message used to be wrong for everything but one
/// # subtype, in two places at once
///
/// Both paste sites — the verb and its preview — carried the SAME hardcoded
/// sentence, and that sentence was about **widgets**:
///
/// > *"a /{subtype} annotation was NOT pasted. A widget carries an `/AcroForm`
/// > field registration and a field name…"*
///
/// So copying a `/Link` and pasting it told the operator about form-field
/// registration and calculation order. The prose was accurate — about a
/// different object. It was duplicated verbatim in two sites, which is how
/// one wrong sentence became two, and neither test nor gate could notice
/// because the string was *well-formed and internally consistent*.
///
/// The fix is one function, so the two sites cannot drift again, and a reason
/// per subtype so the operator is told something true about the thing they
/// actually copied.
///
/// # The reasons are not interchangeable
///
/// A widget is refused because **renaming a field is a decision about the
/// operator's form** — and since `Pass 167.0` there is a verb that asks for
/// that decision, so the message now points at it rather than ending in a
/// refusal. A `/Link` is refused because its destination names a page that
/// may not exist here. A `/Popup` is refused because it is not an independent
/// annotation at all. Telling the operator the wrong one of those wastes the
/// only chance the paste had to be useful.
pub fn unsupported_paste_reason(subtype: &str) -> String {
    let why = match subtype {
        "Widget" => {
            "a widget carries an /AcroForm field registration and a field name, and a renamed field is a DIFFERENT field -- any script, calculation order or parent-child relationship naming the old one would break silently. Copy and paste it as a form field instead, which asks which of the two pastes you meant (a new independent field, or another view of the same one) and carries the field's appearance, value and actions with it"
        }
        "Link" => {
            "a link's destination names a page or a named destination in the document it came from, and pasting the rectangle without a target that resolves here would give you something that looks clickable and goes nowhere"
        }
        "Popup" => {
            "a pop-up is not an independent annotation -- it belongs to the comment that opens it (ISO 32000-1 12.5.6.14), and one pasted on its own would have no parent. Copy the comment; its pop-up travels with it"
        }
        "FileAttachment" => {
            "an attached file lives in the document's embedded-file tree, not in the annotation, so the marker would paste with nothing behind it"
        }
        "Redact" => {
            "a redaction mark is a pending destructive operation, not artwork. Pasting one would arm a redaction in a document nobody reviewed"
        }
        "FreeText" | "Text" | "Stamp" => {
            "pdfcer can author this kind of annotation but cannot yet read one back off a page into the model the clipboard carries, so there is nothing to place. This is a known gap, not a property of your document"
        }
        _ => {
            "pdfcer does not model this annotation kind, so it has nothing to place. It was left on the page it was copied from and nothing was lost"
        }
    };
    format!("paste: a /{subtype} annotation was NOT pasted -- {why}.")
}
