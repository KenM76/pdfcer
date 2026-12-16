//! Z-order moves for page objects, with the `/ExtGState` resets they need.

use std::collections::{BTreeMap, HashSet};

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, ObjId, Object};
use pdfcer_model::page_tree::Page;
use pdfcer_session::apply;
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::kind::CommandKind;
use pdfcer_session::pending::PendingGraph;

use super::ObjectEditError;
use super::host::ObjectHost;
use super::resources::{bind_resource, ext_gstate};
use super::surgery::{guard, page_at};
use crate::restack::{GsResources, RestackOutcome, StackMove, plan_restack};

const RESET_PREFIX: &str = "pdfcerRS";

/// `n` unused `/ExtGState` names for graphics-state resets.
#[must_use]
pub fn free_names<G: ObjectGraph + ?Sized>(graph: &G, resources: &Dict, n: usize) -> Vec<Vec<u8>> {
    let present = resources
        .get(b"ExtGState")
        .map(|o| graph.resolve(o))
        .and_then(|o| o.as_dict().cloned())
        .unwrap_or_default();
    (1u32..)
        .map(|i| format!("{RESET_PREFIX}{i}").into_bytes())
        .filter(|c| present.get(c).is_none())
        .take(n)
        .collect()
}

fn bind_resets<H: ObjectHost + ?Sized>(
    host: &mut H,
    page: &Page,
    bind: Vec<(Vec<u8>, Dict)>,
) -> Result<Vec<ObjectWrite>, ObjectEditError> {
    let mut scratch: BTreeMap<ObjId, Object> = BTreeMap::new();
    let mut created = Vec::new();
    for (name, dict) in bind {
        let id = ObjId::new(
            host.core_mut()
                .alloc_number()
                .ok_or(ObjectEditError::ObjectNumbersExhausted)?,
            0,
        );
        created.push(id);
        scratch.insert(id, Object::Dict(dict));
        let removed = HashSet::new();
        let pending = PendingGraph {
            core: host.core(),
            scratch: &scratch,
            removed: &removed,
        };
        let (writes, _) = bind_resource(
            &pending,
            page.id,
            true,
            b"ExtGState",
            &name,
            Object::Reference(id),
        );
        scratch.extend(writes);
    }
    let core = host.core();
    Ok(scratch
        .into_iter()
        .map(|(id, after)| ObjectWrite {
            id,
            before: if created.contains(&id) {
                None
            } else {
                core.state.get(&id).cloned()
            },
            after: Some(after),
        })
        .collect())
}

/// Move page objects in z-order as one command. Moves that would change
/// how an object paints get a graphics-state reset bound in `/Resources`.
///
/// # Errors
///
/// A refused guard, a stale page, a page without content, or the planner's
/// refusal.
pub fn restack_objects<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    object_indices: &[usize],
    how: StackMove,
) -> Result<RestackOutcome, ObjectEditError> {
    guard(host.core())?;
    let page = page_at(host.core(), page_index)?;
    let content_id = *page
        .contents
        .first()
        .ok_or(ObjectEditError::VectorEditNoContents { page_index })?;
    let (stream, model) = host
        .page_content_and_objects(&page)
        .map_err(ObjectEditError::VectorEditContent)?;
    let planned = {
        let graph = host.core();
        let free = free_names(graph, &page.resources, object_indices.len());
        let lookup = |name: &[u8]| ext_gstate(graph, &page.resources, name);
        let res = GsResources {
            ext_gstate: &lookup,
            free_names: &free,
        };
        plan_restack(&stream, &model.objects, object_indices, how, &res)?
    };
    if planned.outcome.moved.is_empty() {
        return Ok(planned.outcome);
    }
    let prior = bind_resets(host, &page, planned.bind)?;
    let mut disclosures = Vec::new();
    let command = host.page_edit_command_with(
        CommandKind::RestackObjects,
        content_id,
        &page,
        planned.edit.content,
        prior,
        &mut disclosures,
    )?;
    apply::commit(host, command);
    Ok(planned.outcome)
}
