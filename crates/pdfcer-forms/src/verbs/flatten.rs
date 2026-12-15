//! Flattening form fields into page content (ISO 32000-1 §12.5.5 placement,
//! §12.7 fields).

use std::collections::{BTreeMap, BTreeSet};

use pdfcer_annot::widget_frame::read_rect_array;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object, Stream};
use pdfcer_model::page_tree::{self, PageSlot, Rect};
use pdfcer_model::writer::content::ContentBuilder;
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, ObjectWrite, Removal};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::page_overlay;
use pdfcer_session::session::SessionCore;

use super::outcome::FlattenOutcome;
use super::prune::remove_fields_from_form;
use super::tree::{page_of_widget, refuse_in_page_tree};
use super::{FormEditError, check_certification, refuse_if_encrypted};
use crate::forms::{self, Field, Widget};

/// What flattening burns onto one page: the `(resource-name, placement-cm)`
/// per widget in page order, and the `(name, appearance-stream)` pairs to
/// register in `/Resources /XObject`.
#[derive(Debug, Default)]
struct PageFlatten {
    invocations: Vec<(Vec<u8>, [f64; 6])>,
    xobjects: Vec<(Vec<u8>, ObjId)>,
}

/// Everything phase 1 of a flatten decides without writing.
#[derive(Default)]
struct BurnPlan {
    per_page: BTreeMap<ObjId, PageFlatten>,
    delete_ids: Vec<ObjId>,
    widget_removals: BTreeMap<ObjId, Vec<ObjId>>,
    widgets_burned: usize,
}

/// The §12.5.5 placement matrix **A** that maps an appearance form XObject's
/// `/BBox` (transformed by its `/Matrix`) onto a widget's `/Rect`, emitted as
/// the `cm` before a `/Name Do`. A alone, never A×Matrix: `Do` re-applies
/// `/Matrix`. Anisotropic. A degenerate transformed box (an extent near 0)
/// yields the identity translated to the rect origin.
#[must_use]
pub fn fit_matrix_for(bbox: [f64; 4], matrix: [f64; 6], rect: Rect) -> [f64; 6] {
    let [a, b, c, d, e, f] = matrix;
    let (bx0, by0, bx1, by1) = (bbox[0], bbox[1], bbox[2], bbox[3]);
    let corners = [(bx0, by0), (bx1, by0), (bx1, by1), (bx0, by1)];
    let (mut minx, mut miny, mut maxx, mut maxy) = (
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    );
    for (x, y) in corners {
        let tx = a * x + c * y + e;
        let ty = b * x + d * y + f;
        minx = minx.min(tx);
        miny = miny.min(ty);
        maxx = maxx.max(tx);
        maxy = maxy.max(ty);
    }
    let tw = maxx - minx;
    let th = maxy - miny;
    let (rw, rh) = (rect.width(), rect.height());
    let sx = if tw.abs() > 1e-6 { rw / tw } else { 1.0 };
    let sy = if th.abs() > 1e-6 { rh / th } else { 1.0 };
    let tx = rect.llx - sx * minx;
    let ty = rect.lly - sy * miny;
    [sx, 0.0, 0.0, sy, tx, ty]
}

/// A form XObject dictionary's `/Matrix`, the identity when absent or not six
/// numbers.
#[must_use]
pub fn read_matrix_entry<G: ObjectGraph + ?Sized>(graph: &G, dict: &Dict) -> [f64; 6] {
    dict.get(b"Matrix")
        .map(|o| graph.resolve(o))
        .and_then(Object::as_array)
        .and_then(|a| {
            let nums: Vec<f64> = a
                .iter()
                .filter_map(|o| graph.resolve(o).as_number())
                .collect();
            match nums.as_slice() {
                &[a, b, c, d, e, f] => Some([a, b, c, d, e, f]),
                _ => None,
            }
        })
        .unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0])
}

/// A widget's burn target: the `/AP /N` appearance stream to invoke (honouring
/// `/AS` for a state sub-dictionary) with its `/BBox` and `/Matrix`. `None`
/// when there is no usable indirect appearance stream; flatten skips it.
fn burn_target<G: ObjectGraph + ?Sized>(
    graph: &G,
    widget: &Widget,
) -> Option<(ObjId, [f64; 4], [f64; 6])> {
    let wd = graph.resolved(widget.id).as_dict()?;
    let ap = wd
        .get(b"AP")
        .map(|o| graph.resolve(o))
        .and_then(Object::as_dict)?;
    let ap_id = match ap.get(b"N")? {
        Object::Reference(r) => *r,
        Object::Dict(states) => {
            let state = widget.appearance_state.as_deref()?;
            match states.get(state) {
                Some(Object::Reference(r)) => *r,
                _ => return None,
            }
        }
        _ => return None,
    };
    let stream_dict = graph.resolved(ap_id).as_dict()?;
    let bbox = read_rect_array(graph, stream_dict.get(b"BBox")?)?;
    Some((ap_id, bbox, read_matrix_entry(graph, stream_dict)))
}

/// The fields `names` selects, or every field when `None`.
fn select_targets(
    form: &forms::AcroForm,
    names: Option<&[&str]>,
) -> Result<Vec<Field>, FormEditError> {
    let Some(ns) = names else {
        return Ok(form.fields.clone());
    };
    for n in ns {
        if !form.fields.iter().any(|f| f.fully_qualified_name == *n) {
            return Err(FormEditError::FieldNotFound {
                name: (*n).to_owned(),
            });
        }
    }
    Ok(form
        .fields
        .iter()
        .filter(|f| ns.iter().any(|n| f.fully_qualified_name == *n))
        .cloned()
        .collect())
}

/// Phase 1 (reads only): the per-page burns and the object deletions.
fn plan_burns(core: &SessionCore, targets: &[Field], slots: &[PageSlot]) -> BurnPlan {
    let mut plan = BurnPlan::default();
    for field in targets {
        for widget in &field.widgets {
            let Some(page_id) = page_of_widget(core, widget, slots) else {
                continue;
            };
            let Some((ap_id, bbox, matrix)) = burn_target(core, widget) else {
                continue;
            };
            let Some(rect) = widget.rect else {
                continue;
            };
            let cm = fit_matrix_for(bbox, matrix, rect);
            let entry = plan.per_page.entry(page_id).or_default();
            let taken: BTreeSet<Vec<u8>> = entry.xobjects.iter().map(|(n, _)| n.clone()).collect();
            let name = page_overlay::free_page_resource_name(
                core, page_id, slots, b"XObject", "pdfceFm", &taken,
            );
            entry.invocations.push((name.clone(), cm));
            entry.xobjects.push((name, ap_id));
            plan.widget_removals
                .entry(page_id)
                .or_default()
                .push(widget.id);
            plan.widgets_burned = plan.widgets_burned.saturating_add(1);
            // A Shape-B widget is its own object to delete; a merged widget's
            // object IS the field dict, deleted with the field.
            if !widget.merged {
                plan.delete_ids.push(widget.id);
            }
        }
        plan.delete_ids.push(field.id);
    }
    plan
}

/// The overlay content stream that invokes each burned appearance.
fn overlay_bytes(page: &PageFlatten) -> Vec<u8> {
    let mut cb = ContentBuilder::new();
    for (name, cm) in &page.invocations {
        cb.save_state();
        cb.concat_matrix(cm[0], cm[1], cm[2], cm[3], cm[4], cm[5]);
        cb.invoke_xobject(name);
        cb.restore_state();
    }
    cb.into_bytes()
}

/// Phase 2a: for each page with a burn, the overlay stream and ONE page-dict
/// write carrying `/Contents`, `/Resources /XObject` and `/Annots` together
/// (at most one write per object per command).
fn page_burn_writes(
    core: &mut SessionCore,
    plan: &BurnPlan,
    slots: &[PageSlot],
    objects: &mut Vec<ObjectWrite>,
) -> Result<(), FormEditError> {
    let mut wrap = None;
    for (page_id, pf) in &plan.per_page {
        let content = overlay_bytes(pf);
        let overlay_id = ObjId::new(
            core.alloc_number()
                .ok_or(FormEditError::ObjectNumbersExhausted)?,
            0,
        );
        let mut sdict = Dict::new();
        sdict.insert(
            Name::from(b"Length"),
            Object::Integer(i64::try_from(content.len()).unwrap_or(i64::MAX)),
        );
        let span = core.stage_bytes(&content);
        objects.push(ObjectWrite {
            id: overlay_id,
            before: None,
            after: Some(Object::Stream(Stream {
                dict: sdict,
                data_span: span,
            })),
        });
        let Some(Object::Dict(page_dict)) = core.value(*page_id) else {
            return Err(FormEditError::NotADictionary {
                id: *page_id,
                key: "Contents",
            });
        };
        let mut updated = page_dict.clone();
        page_overlay::append_page_content(core, &mut updated, overlay_id, &mut wrap, objects)
            .ok_or(FormEditError::ObjectNumbersExhausted)?;
        page_overlay::add_page_xobjects(core, &mut updated, *page_id, &pf.xobjects, slots);
        // An inline `/Annots` composes into the same dict; a shared indirect
        // array is its own object and returns its own write.
        if let Some(widget_ids) = plan.widget_removals.get(page_id)
            && let Some(shared) =
                pdfcer_annot::verbs::remove_from_annots(core, &mut updated, widget_ids)
        {
            objects.push(shared);
        }
        objects.push(ObjectWrite {
            id: *page_id,
            before: core.state.get(page_id).cloned(),
            after: Some(Object::Dict(updated)),
        });
    }
    Ok(())
}

/// Phase 2b: a page with widgets to un-list but no burn of its own still needs
/// its `/Annots` pruned.
fn unlist_only_writes(core: &SessionCore, plan: &BurnPlan, objects: &mut Vec<ObjectWrite>) {
    for (page_id, widget_ids) in &plan.widget_removals {
        if plan.per_page.contains_key(page_id) {
            continue;
        }
        let Some(Object::Dict(page_dict)) = core.value(*page_id) else {
            continue;
        };
        let mut updated = page_dict.clone();
        if let Some(shared) =
            pdfcer_annot::verbs::remove_from_annots(core, &mut updated, widget_ids)
        {
            objects.push(shared);
        } else {
            objects.push(ObjectWrite {
                id: *page_id,
                before: core.state.get(page_id).cloned(),
                after: Some(Object::Dict(updated)),
            });
        }
    }
}

/// The refusals every flatten shares: encryption, the strict certification
/// gate and the `/Size`-suppression guard.
///
/// # Errors
///
/// [`FormEditError::DocumentEncrypted`], [`FormEditError::CertificationForbidsChange`]
/// or [`FormEditError::ObjectCreationWouldExposeHiddenObjects`].
pub fn flatten_guards(core: &SessionCore) -> Result<(), FormEditError> {
    refuse_if_encrypted(core)?;
    check_certification(core)?;
    let suppressed = core.base.suppressed_object_count();
    if suppressed > 0 {
        return Err(FormEditError::ObjectCreationWouldExposeHiddenObjects { count: suppressed });
    }
    Ok(())
}

/// Workspace-internal body of `FormsMut::flatten_fields`.
///
/// # Errors
///
/// As that verb.
pub fn flatten_fields<H: SessionHost + ?Sized>(
    host: &mut H,
    names: Option<&[&str]>,
) -> Result<FlattenOutcome, FormEditError> {
    flatten_guards(host.core())?;
    let core = host.core_mut();
    let form = forms::parse_acroform(&*core).ok_or(FormEditError::NoInteractiveForm)?;
    let slots = page_tree::page_slots(&*core).map_err(FormEditError::PageTree)?;
    let targets = select_targets(&form, names)?;
    let plan = plan_burns(core, &targets, &slots);

    let mut objects: Vec<ObjectWrite> = Vec::new();
    page_burn_writes(core, &plan, &slots, &mut objects)?;
    unlist_only_writes(core, &plan, &mut objects);

    // Remove flattened fields from /AcroForm /Fields (and any parent /Kids);
    // a grouping node the flatten emptied is deleted with the fields it held.
    let field_ids: Vec<ObjId> = targets.iter().map(|f| f.id).collect();
    let (form_writes, emptied_parents) = remove_fields_from_form(core, &field_ids)?;
    objects.extend(form_writes);
    let delete_ids: Vec<ObjId> = plan
        .delete_ids
        .iter()
        .copied()
        .chain(emptied_parents)
        .collect();

    // Checked over the WHOLE list, after the emptied-parent cascade, because
    // the cascade adds the ids nobody named (Pass 191.1).
    refuse_in_page_tree(core, "the flattened field", &delete_ids)?;

    // The field/widget dictionaries go (§7.5.4); their /AP streams survive as
    // page resources.
    let removals: Vec<Removal> = delete_ids
        .into_iter()
        .filter(|id| core.base.get(*id).is_some() || core.state.contains_key(id))
        .map(|id| Removal {
            id,
            was_deleted: core.deleted.contains(&id),
            is_deleted: true,
        })
        .collect();

    if objects.is_empty() && removals.is_empty() {
        return Ok(FlattenOutcome::new(0, 0, 0));
    }
    let outcome = FlattenOutcome::new(targets.len(), plan.widgets_burned, plan.per_page.len());
    apply::commit(
        host,
        Command {
            kind: CommandKind::FlattenFields {
                count: outcome.fields_flattened,
            },
            objects,
            removals,
            trailer: None,
        },
    );
    Ok(outcome)
}
