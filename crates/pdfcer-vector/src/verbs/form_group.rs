//! Grouping and ungrouping **inside** a form XObject: groups within groups.
//!
//! The bodies behind `pdfcer_core::edit::ObjectsMut::group_objects_in_form`
//! and `ungroup_form_in_form`, which carry the operator-facing contract. The
//! edit is in place (decision 076): it changes every place the containing
//! form is drawn, and the outcome says how many.

use std::collections::{BTreeMap, HashSet};

use pdfcer_model::content::ContentStream;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::span::ByteSpan;
use pdfcer_session::apply;
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::kind::CommandKind;
use pdfcer_session::pending::PendingGraph;
use pdfcer_session::session::SessionCore;

use super::ObjectEditError;
use super::group::ungroup_form;
use super::host::ObjectHost;
use super::resources::{bind_resource, ext_gstate, free_name_in};
use super::restack::free_names;
use super::surgery::page_objects;
use super::surgery::{form_invocation_reach, form_leaf_at, form_model, guard, leaf_siblings};
use crate::group::{ResourceKey, form_box, inlined, plan_group};
use crate::group_shape::{
    self, FormGroupOutcome, FormUngroupOutcome, GROUP_PREFIX, Merge, form_shape, group_form_dict,
    leaves_fit, shared_note,
};
use crate::rename::ResourceUse;
use crate::restack::GsResources;
use crate::{FormLeaf, GroupError, ImageSource, Matrix, VectorObject};

/// Where a nested form is painted: its parent, the parent's placement on
/// the page, and the `Do`'s bytes in the parent's stream.
struct NestedDo {
    parent: ObjId,
    span: ByteSpan,
}

fn form_with_own_resources(
    core: &SessionCore,
    form: ObjId,
) -> Result<(ContentStream, Dict, Dict), ObjectEditError> {
    let stream =
        ContentStream::from_form(&core.view(), form).map_err(ObjectEditError::VectorEditContent)?;
    let Some(Object::Stream(s)) = core.value(form) else {
        return Err(ObjectEditError::NotADictionary {
            id: form,
            key: "Subtype",
        });
    };
    let dict = s.dict.clone();
    let resources = match dict.get(b"Resources") {
        Some(r) => core
            .view()
            .resolve(r)
            .as_dict()
            .cloned()
            .unwrap_or_default(),
        None => return Err(ObjectEditError::FormInheritsResources { form }),
    };
    Ok((stream, dict, resources))
}

/// Bind `binds` in the form's own `/Resources`: the writes, the form
/// dictionary with its patched `/Resources`, and whether a patched
/// dictionary may be shared with another owner.
fn bind_in_form(
    core: &SessionCore,
    form: ObjId,
    form_dict: &Dict,
    binds: Vec<(ResourceKey, Object)>,
) -> (Vec<ObjectWrite>, Dict, bool) {
    let mut scratch: std::collections::BTreeMap<ObjId, Object> = BTreeMap::new();
    let removed = HashSet::new();
    let mut any_shared = false;
    for ((category, name), value) in binds {
        let pending = PendingGraph {
            core,
            scratch: &scratch,
            removed: &removed,
        };
        let (writes, shared) = bind_resource(&pending, form, false, category, &name, value);
        any_shared |= shared;
        scratch.extend(writes);
    }
    let mut dict = form_dict.clone();
    if let Some(Object::Dict(bound)) = scratch.remove(&form)
        && let Some(r) = bound.get(b"Resources")
    {
        dict.insert(Name::from(b"Resources"), r.clone());
    }
    let writes = scratch
        .into_iter()
        .map(|(id, after)| ObjectWrite {
            id,
            before: core.state.get(&id).cloned(),
            after: Some(after),
        })
        .collect();
    (writes, dict, any_shared)
}

fn nested_do<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    leaf: &FormLeaf,
) -> Result<Option<NestedDo>, ObjectEditError> {
    let model = page_objects::<H, ObjectEditError>(host, page_index)?;
    let Some(VectorObject::Image(root)) = model.objects.get(leaf.paint_order) else {
        return Ok(None);
    };
    if root.xobject != leaf.containment.first().copied() {
        return Ok(None);
    }
    Ok(descend(host.core(), page_index, leaf, 0, root.ctm))
}

fn descend(
    core: &SessionCore,
    page_index: usize,
    leaf: &FormLeaf,
    depth: usize,
    placement: Matrix,
) -> Option<NestedDo> {
    let parent = *leaf.containment.get(depth)?;
    let next = *leaf.containment.get(depth.saturating_add(1))?;
    let last = depth.saturating_add(2) == leaf.containment.len();
    let stream = ContentStream::from_form(&core.view(), parent).ok()?;
    let Some(Object::Stream(s)) = core.value(parent) else {
        return None;
    };
    let at = FormLeaf {
        placement,
        ..leaf.clone()
    };
    let model = form_model(core, page_index, &stream, &s.dict, &at);
    for object in &model.objects {
        let VectorObject::Image(i) = object else {
            continue;
        };
        if i.source != ImageSource::Form || i.xobject != Some(next) {
            continue;
        }
        if last {
            if i.ctm == leaf.placement {
                return Some(NestedDo {
                    parent,
                    span: i.bytes,
                });
            }
        } else if let Some(found) = descend(core, page_index, leaf, depth.saturating_add(1), i.ctm)
        {
            return Some(found);
        }
    }
    None
}

fn invocation_fits<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    leaf: &FormLeaf,
    bbox: [f64; 4],
) -> Result<bool, ObjectEditError> {
    let model = page_objects::<H, ObjectEditError>(host, page_index)?;
    Ok(leaves_fit(
        model.leaves.iter().filter(|l| {
            l.paint_order == leaf.paint_order && l.containment.starts_with(&leaf.containment)
        }),
        leaf.placement,
        bbox,
    ))
}

/// Group the form leaves `leaf_indices` into a new form inside their
/// containing form, as one command ([`CommandKind::GroupObjects`]).
///
/// # Errors
///
/// Nothing changes on any error: an empty list, an out-of-range or
/// cross-form selection, a containing form with no `/Resources` of its own,
/// members already at the form-depth cap, a member that cannot join, a page
/// out of range, or a refused encryption or certification guard.
pub fn group_objects_in_form<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    leaf_indices: &[usize],
) -> Result<FormGroupOutcome, ObjectEditError> {
    guard(host.core())?;
    let Some(&first) = leaf_indices.first() else {
        return Err(GroupError::NoObjects.into());
    };
    let members = leaf_siblings::<H, ObjectEditError>(host, page_index, leaf_indices)?;
    let (leaf, container) = form_leaf_at::<H, ObjectEditError>(host, page_index, first)?;
    let limit = pdfcer_model::content::MAX_FORM_DEPTH;
    if leaf.containment.len() >= limit {
        return Err(GroupError::TooDeep { limit }.into());
    }
    let (stream, form_dict, resources) = form_with_own_resources(host.core(), container)?;
    let model = form_model(host.core(), page_index, &stream, &form_dict, &leaf);
    let free = free_names(host.core(), &resources, members.len());
    let name = free_name_in(host.core(), &resources, b"XObject", GROUP_PREFIX);
    let plan = {
        let core = host.core();
        let lookup = |n: &[u8]| ext_gstate(core, &resources, n);
        let res = GsResources {
            ext_gstate: &lookup,
            free_names: &free,
        };
        plan_group(
            &stream,
            &model.objects,
            model.initial,
            &members,
            &res,
            &name,
        )?
    };
    let inner =
        super::group::group_resources(host.core(), &resources, &plan.form_content, plan.bind)?;
    let mut writes = Vec::new();
    // The stroke state the members inherit at the container's `Do` is not
    // known in here, so a box measured from them could clip a wide stroke.
    // The container's own box, carried into the group's space, cannot clip
    // more than is clipped already.
    let bbox = group_shape::form_bbox(host.core(), &form_dict)
        .and_then(|b| form_box(b, leaf.placement.post_concat(plan.to_form)))
        .unwrap_or(plan.bbox);
    let group = host
        .core_mut()
        .new_stream(
            group_form_dict(bbox, inner),
            &plan.form_content,
            &mut writes,
        )
        .ok_or(ObjectEditError::ObjectNumbersExhausted)?;
    let binds = vec![((&b"XObject"[..], name), Object::Reference(group))];
    let (bound, form_dict, shared) = bind_in_form(host.core(), container, &form_dict, binds);
    writes.extend(bound);
    let (invocations, pages) = form_invocation_reach(host.core(), container);
    let mut command = host.form_edit_command(
        CommandKind::GroupObjects,
        container,
        &form_dict,
        plan.content,
    );
    command.objects.extend(writes);
    apply::commit(host, command);
    Ok(FormGroupOutcome::new(
        group,
        container,
        plan.members,
        invocations,
        pages,
        shared_note(shared),
    ))
}

/// Dissolve the group form painted at leaf `leaf_index` into the form that
/// contains it, as one command ([`CommandKind::UngroupForm`]); a leaf
/// painted by the page itself takes the page-level ungroup.
///
/// # Errors
///
/// Nothing changes on any error: a leaf out of range, a form that cannot be
/// ported (transparency group, optional content, unparsable content, a `Do`
/// not found in its container), a containing form with no `/Resources` of its
/// own, a page out of range, or a refused encryption or certification guard.
pub fn ungroup_form_in_form<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    leaf_index: usize,
) -> Result<FormUngroupOutcome, ObjectEditError> {
    guard(host.core())?;
    let (leaf, form) = form_leaf_at::<H, ObjectEditError>(host, page_index, leaf_index)?;
    if leaf.containment.len() < 2 {
        let done = ungroup_form(host, page_index, leaf.paint_order)?;
        return Ok(FormUngroupOutcome::new(
            done.form,
            None,
            (done.clipped, done.renamed),
            (1, 1),
            Vec::new(),
        ));
    }
    let at = nested_do(host, page_index, &leaf)?.ok_or(GroupError::Unportable {
        reason: "its Do was not found in the form that paints it",
    })?;
    let shape = form_shape(host.core(), form)?;
    let content = ContentStream::from_form(&host.core().view(), form).map_err(|_| {
        GroupError::Unportable {
            reason: "its content does not parse",
        }
    })?;
    let (stream, form_dict, resources) = form_with_own_resources(host.core(), at.parent)?;
    let clipped = !(shape.group && invocation_fits(host, page_index, &leaf, shape.bbox)?);
    let (body, bind, renamed) = {
        let mut merge = Merge {
            graph: host.core(),
            own: shape.resources,
            page: &resources,
            bind: BTreeMap::new(),
            renamed: BTreeMap::new(),
        };
        let body = inlined(
            &content,
            shape.matrix,
            clipped.then_some(shape.bbox),
            &mut |u: ResourceUse<'_>| merge.rename(&u),
        )?;
        (body, merge.bind, merge.renamed.len())
    };
    let buf = &stream.buf;
    let mut out = buf.get(..at.span.start).unwrap_or_default().to_vec();
    out.extend_from_slice(&body);
    out.extend_from_slice(
        buf.get(at.span.start.saturating_add(at.span.len)..)
            .unwrap_or_default(),
    );
    let (writes, form_dict, shared) = bind_in_form(
        host.core(),
        at.parent,
        &form_dict,
        bind.into_iter().collect(),
    );
    let (invocations, pages) = form_invocation_reach(host.core(), at.parent);
    let mut command = host.form_edit_command(CommandKind::UngroupForm, at.parent, &form_dict, out);
    command.objects.extend(writes);
    apply::commit(host, command);
    Ok(FormUngroupOutcome::new(
        form,
        Some(at.parent),
        (clipped, renamed),
        (invocations, pages),
        shared_note(shared),
    ))
}
