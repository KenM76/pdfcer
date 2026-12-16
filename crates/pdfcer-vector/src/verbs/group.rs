//! Group page objects into a form XObject, and dissolve one back.

use std::collections::{BTreeMap, HashSet};

use pdfcer_model::content::ContentStream;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree::Page;
use pdfcer_session::apply;
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::kind::CommandKind;
use pdfcer_session::pending::PendingGraph;

use super::ObjectEditError;
use super::host::ObjectHost;
use super::resources::{bind_resource, ext_gstate, free_name_in};
use super::restack::free_names;
use super::surgery::{guard, page_at, page_objects};
use crate::Matrix;
use crate::group::GroupError;
use crate::group::{ResourceKey, inlined, plan_group, used_resources};
use crate::group_shape::{
    GROUP_PREFIX, GroupOutcome, Merge, UngroupOutcome, fits, form_at, form_shape, group_form_dict,
};
use crate::rename::ResourceUse;
use crate::restack::GsResources;

fn group_target<H: ObjectHost + ?Sized>(
    host: &H,
    page_index: usize,
) -> Result<(Page, ObjId), ObjectEditError> {
    guard(host.core())?;
    let page = page_at(host.core(), page_index)?;
    let content_id = *page
        .contents
        .first()
        .ok_or(ObjectEditError::VectorEditNoContents { page_index })?;
    Ok((page, content_id))
}

/// The `/Resources` a new group form needs: only what its content names,
/// with `resets` standing in for the page's graphics states of those names.
///
/// # Errors
///
/// The form content does not parse.
pub fn group_resources<G: ObjectGraph + ?Sized>(
    graph: &G,
    page: &Dict,
    form_content: &[u8],
    resets: Vec<(Vec<u8>, Dict)>,
) -> Result<Dict, GroupError> {
    let mut out: BTreeMap<&'static [u8], Dict> = BTreeMap::new();
    for (category, name) in used_resources(form_content)? {
        let value = resets
            .iter()
            .find(|(n, _)| category == b"ExtGState" && *n == name)
            .map(|(_, d)| Object::Dict(d.clone()))
            .or_else(|| {
                graph
                    .resolve(page.get(category)?)
                    .as_dict()?
                    .get(&name)
                    .cloned()
            });
        if let Some(value) = value {
            out.entry(category).or_default().insert(Name(name), value);
        }
    }
    let mut resources = Dict::new();
    for (category, d) in out {
        resources.insert(Name(category.to_vec()), Object::Dict(d));
    }
    Ok(resources)
}

fn bind_on_page<H: ObjectHost + ?Sized>(
    host: &H,
    page: &Page,
    binds: Vec<(ResourceKey, Object)>,
) -> Vec<ObjectWrite> {
    let mut scratch: BTreeMap<ObjId, Object> = BTreeMap::new();
    let removed = HashSet::new();
    for ((category, name), value) in binds {
        let pending = PendingGraph {
            core: host.core(),
            scratch: &scratch,
            removed: &removed,
        };
        let (writes, _) = bind_resource(&pending, page.id, true, category, &name, value);
        scratch.extend(writes);
    }
    let core = host.core();
    scratch
        .into_iter()
        .map(|(id, after)| ObjectWrite {
            id,
            before: core.state.get(&id).cloned(),
            after: Some(after),
        })
        .collect()
}

/// Gather page objects into one form XObject placed where the front-most
/// member was, as one command.
///
/// # Errors
///
/// A refused guard, a stale page or index, or the planner's refusal.
pub fn group_objects<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    object_indices: &[usize],
) -> Result<GroupOutcome, ObjectEditError> {
    let (page, content_id) = group_target(host, page_index)?;
    let (stream, model) = host
        .page_content_and_objects(&page)
        .map_err(ObjectEditError::VectorEditContent)?;
    let plan = {
        let graph = host.core();
        let free = free_names(graph, &page.resources, object_indices.len());
        let name = free_name_in(graph, &page.resources, b"XObject", GROUP_PREFIX);
        let lookup = |n: &[u8]| ext_gstate(graph, &page.resources, n);
        let res = GsResources {
            ext_gstate: &lookup,
            free_names: &free,
        };
        let plan = plan_group(
            &stream,
            &model.objects,
            model.initial,
            object_indices,
            &res,
            &name,
        )?;
        (plan, name)
    };
    let (plan, name) = plan;
    let resources = group_resources(host.core(), &page.resources, &plan.form_content, plan.bind)?;
    let dict = group_form_dict(plan.bbox, resources);
    let mut prior = Vec::new();
    let form = host
        .core_mut()
        .new_stream(dict, &plan.form_content, &mut prior)
        .ok_or(ObjectEditError::ObjectNumbersExhausted)?;
    let binds = vec![((&b"XObject"[..], name), Object::Reference(form))];
    prior.extend(bind_on_page(host, &page, binds));
    let mut disclosures = Vec::new();
    let command = host.page_edit_command_with(
        CommandKind::GroupObjects,
        content_id,
        &page,
        plan.content,
        prior,
        &mut disclosures,
    )?;
    apply::commit(host, command);
    Ok(GroupOutcome::new(plan.index, form, plan.members))
}

/// Dissolve a group form back into the page's own content, as one command.
///
/// # Errors
///
/// A refused guard, a stale page or index, an object that is not a form, or
/// a form whose content cannot be ported.
pub fn ungroup_form<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    object_index: usize,
) -> Result<UngroupOutcome, ObjectEditError> {
    let (page, content_id) = group_target(host, page_index)?;
    let (stream, model) = host
        .page_content_and_objects(&page)
        .map_err(ObjectEditError::VectorEditContent)?;
    let (form, do_ctm, span) = form_at(&model, object_index)?;
    let shape = form_shape(host.core(), form)?;
    let content = ContentStream::from_form(&host.core().view(), form).map_err(|_| {
        GroupError::Unportable {
            reason: "its content does not parse",
        }
    })?;
    let placed = Matrix::new(
        shape.matrix[0],
        shape.matrix[1],
        shape.matrix[2],
        shape.matrix[3],
        shape.matrix[4],
        shape.matrix[5],
    )
    .post_concat(do_ctm)
    .post_concat(model.initial);
    let clipped = !(shape.group && fits(&model, object_index, placed, shape.bbox));
    let (body, bind, renamed) = {
        let mut merge = Merge {
            graph: host.core(),
            own: shape.resources,
            page: &page.resources,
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
    let mut out = buf.get(..span.start).unwrap_or_default().to_vec();
    out.extend_from_slice(&body);
    out.extend_from_slice(
        buf.get(span.start.saturating_add(span.len)..)
            .unwrap_or_default(),
    );
    let prior = bind_on_page(host, &page, bind.into_iter().collect());
    let before = model.objects.len();
    let mut disclosures = Vec::new();
    let command = host.page_edit_command_with(
        CommandKind::UngroupForm,
        content_id,
        &page,
        out,
        prior,
        &mut disclosures,
    )?;
    apply::commit(host, command);
    let after = page_objects::<H, ObjectEditError>(host, page_index)?
        .objects
        .len();
    Ok(UngroupOutcome::new(
        object_index
            ..object_index
                .saturating_add(after)
                .saturating_add(1)
                .saturating_sub(before),
        form,
        clipped,
        renamed,
    ))
}
