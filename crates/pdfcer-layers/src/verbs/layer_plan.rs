//! The reading halves of `merge_layers` and `delete_layer`: everything outside
//! the configuration that names a layer, found without writing anything.
//!
//! Workspace-internal: `pdfcer_core::edit::EditSession` stages and commits
//! what these compute.

use std::collections::{BTreeMap, BTreeSet};

use pdfcer_model::content::ContentStream;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree;
use pdfcer_session::session::SessionCore;

use super::LayerEditError;
use super::layer_chain::resolved;
use super::layer_oc::{OcNames, OcRewrite, rewrite_oc_sections};

type Plan<T> = Result<T, LayerEditError>;

/// The reading half of `LayersMut::merge_layers`.
#[derive(Default)]
pub(crate) struct LayerMergePlan {
    /// Objects whose `/Resources /Properties` bind a name to a merged group.
    pub owners: Vec<ObjId>,
    /// Annotations whose `/OC` is a merged group.
    pub annots: Vec<ObjId>,
    /// XObjects whose `/OC` is a merged group.
    pub xobjects: Vec<ObjId>,
    /// Membership dictionaries naming a merged group.
    pub memberships: Vec<ObjId>,
}

/// The reading half of `LayersMut::delete_layer`.
#[derive(Default)]
pub(crate) struct LayerDeletePlan {
    /// Objects whose `/Resources /Properties` bind a name to the layer.
    pub owners: Vec<ObjId>,
    /// Rewritten content: stream, new decoded bytes, what changed.
    pub rewrites: Vec<(ObjId, Vec<u8>, OcRewrite)>,
    /// XObjects whose `/OC` is the layer.
    pub xobject_oc: Vec<ObjId>,
    /// Annotations whose `/OC` is the layer, to keep unlayered.
    pub annots: Vec<ObjId>,
    /// Annotations on the layer to remove: page, annotation, its pop-up.
    pub removed_annots: Vec<(ObjId, ObjId, Option<ObjId>)>,
}

/// Everything `LayersMut::merge_layers` must retarget outside the
/// configuration: resource owners binding a merged group, annotations
/// and XObjects whose `/OC` is one, and membership dictionaries naming
/// one.
pub(crate) fn plan_layer_merge(core: &SessionCore, set: &BTreeSet<ObjId>) -> Plan<LayerMergePlan> {
    let pages = page_tree::pages_in(&core.view())?;
    let mut plan = LayerMergePlan::default();
    let mut owners: BTreeSet<ObjId> = BTreeSet::new();
    let mut memberships: BTreeSet<ObjId> = BTreeSet::new();
    let mut visited: BTreeSet<ObjId> = BTreeSet::new();
    let mut queue: Vec<(Dict, Option<ObjId>)> = Vec::new();
    let names_merged = |oc: ObjId| {
        matches!(core.value(oc), Some(Object::Dict(d))
            if d.get(b"Type").and_then(Object::as_name).map(Name::as_bytes) == Some(b"OCMD")
                && set.iter().any(|&m| mentions_ref(core, &Object::Dict(d.clone()), m, 0)))
    };
    let classify =
        |oc: ObjId, holder: ObjId, list: &mut Vec<ObjId>, memberships: &mut BTreeSet<ObjId>| {
            if set.contains(&oc) {
                list.push(holder);
            } else if names_merged(oc) {
                memberships.insert(oc);
            }
        };

    for page in &pages {
        let annots = core
            .value(page.id)
            .and_then(Object::as_dict)
            .and_then(|d| core.deref(d.get(b"Annots")))
            .and_then(|a| a.as_array().map(<[Object]>::to_vec))
            .unwrap_or_default();
        for annot in annots.iter().filter_map(Object::as_reference) {
            let Some(Object::Dict(a)) = core.value(annot) else {
                continue;
            };
            if let Some(oc) = a.get(b"OC").and_then(Object::as_reference) {
                classify(oc, annot, &mut plan.annots, &mut memberships);
            }
            let Some(ap) = core.deref_dict(a.get(b"AP")) else {
                continue;
            };
            for (_, v) in &ap.0 {
                let ids: Vec<ObjId> = match v {
                    Object::Reference(id) => vec![*id],
                    Object::Dict(states) => states
                        .0
                        .iter()
                        .filter_map(|(_, v)| v.as_reference())
                        .collect(),
                    _ => Vec::new(),
                };
                for id in ids {
                    if visited.insert(id)
                        && let Some(Object::Stream(s)) = core.value(id)
                        && let Some(res) = core.deref_dict(s.dict.get(b"Resources"))
                    {
                        queue.push((res, Some(id)));
                    }
                }
            }
        }
        queue.push(((*page.resources).clone(), resources_owner(core, page.id)));
    }

    let mut budget = 10_000_usize;
    while let Some((resources, owner)) = queue.pop() {
        budget = budget.saturating_sub(1);
        if budget == 0 {
            return Err(LayerEditError::LayerContentNotRewritable {
                stream: owner.unwrap_or(ObjId::new(0, 0)),
                reason: "more than 10000 resource dictionaries",
            });
        }
        if let Some(props) = core.deref_dict(resources.get(b"Properties")) {
            let mut binds = false;
            for id in props.0.iter().filter_map(|(_, v)| v.as_reference()) {
                if set.contains(&id) {
                    binds = true;
                } else if names_merged(id) {
                    memberships.insert(id);
                }
            }
            if binds && let Some(owner) = owner {
                owners.insert(owner);
            }
        }
        for key in [b"XObject".as_slice(), b"Pattern"] {
            let Some(entries) = core.deref_dict(resources.get(key)) else {
                continue;
            };
            for id in entries.0.iter().filter_map(|(_, v)| v.as_reference()) {
                if !visited.insert(id) {
                    continue;
                }
                let Some(Object::Stream(s)) = core.value(id) else {
                    continue;
                };
                if let Some(oc) = s.dict.get(b"OC").and_then(Object::as_reference) {
                    classify(oc, id, &mut plan.xobjects, &mut memberships);
                }
                if let Some(res) = core.deref_dict(s.dict.get(b"Resources")) {
                    queue.push((res, Some(id)));
                }
            }
        }
    }
    plan.owners = owners.into_iter().collect();
    plan.memberships = memberships.into_iter().collect();
    Ok(plan)
}

/// Everything `LayersMut::delete_layer` must touch outside the
/// configuration, found without writing anything: the refusals happen
/// here.
pub(crate) fn plan_layer_delete(
    core: &SessionCore,
    layer: ObjId,
    remove: bool,
) -> Plan<LayerDeletePlan> {
    let view = core.view();
    let pages = page_tree::pages_in(&view)?;
    let me = Object::Reference(layer);
    let check_oc = |oc: ObjId| -> Result<(), LayerEditError> {
        if oc == layer {
            return Ok(());
        }
        if let Some(Object::Dict(d)) = core.value(oc)
            && d.get(b"Type").and_then(Object::as_name).map(Name::as_bytes) == Some(b"OCMD")
            && mentions_ref(core, &Object::Dict(d.clone()), layer, 0)
        {
            return Err(LayerEditError::LayerInMembership { layer, ocmd: oc });
        }
        Ok(())
    };
    let mut plan = LayerDeletePlan::default();
    let mut owners: BTreeSet<ObjId> = BTreeSet::new();
    let mut streams: BTreeMap<ObjId, OcNames> = BTreeMap::new();
    let mut visited: BTreeSet<ObjId> = BTreeSet::new();
    // (resources, the object whose /Resources entry holds them, the
    // content streams those resources serve)
    let mut queue: Vec<(Dict, Option<ObjId>, Vec<ObjId>)> = Vec::new();
    let mut appearances: Vec<ObjId> = Vec::new();
    for page in &pages {
        let page_dict = core.value(page.id).and_then(Object::as_dict).cloned();
        let annots = page_dict
            .as_ref()
            .and_then(|d| core.deref(d.get(b"Annots")))
            .and_then(|a| a.as_array().map(<[Object]>::to_vec))
            .unwrap_or_default();
        for annot in annots.iter().filter_map(Object::as_reference) {
            let Some(Object::Dict(a)) = core.value(annot) else {
                continue;
            };
            if let Some(oc) = a.get(b"OC").and_then(Object::as_reference) {
                check_oc(oc)?;
                if oc == layer && !remove {
                    plan.annots.push(annot);
                } else if oc == layer {
                    let subtype = a.get(b"Subtype").and_then(Object::as_name);
                    if subtype.map(Name::as_bytes) == Some(b"Widget") {
                        return Err(LayerEditError::LayerHasWidget { layer, annot });
                    }
                    let popup = a.get(b"Popup").and_then(Object::as_reference);
                    plan.removed_annots.push((page.id, annot, popup));
                    continue;
                }
            }
            if let Some(ap) = core.deref_dict(a.get(b"AP")) {
                for (_, v) in &ap.0 {
                    match v {
                        Object::Reference(id) => appearances.push(*id),
                        Object::Dict(states) => appearances.extend(
                            states
                                .0
                                .iter()
                                .map(|(_, v)| v)
                                .filter_map(Object::as_reference),
                        ),
                        _ => {}
                    }
                }
            }
        }
        queue.push((
            (*page.resources).clone(),
            resources_owner(core, page.id),
            page.contents.clone(),
        ));
    }
    for id in appearances {
        if visited.insert(id)
            && let Some(Object::Stream(s)) = core.value(id)
            && let Some(res) = core.deref_dict(s.dict.get(b"Resources"))
        {
            queue.push((res, Some(id), vec![id]));
        }
    }
    let mut budget = 10_000_usize;
    while let Some((resources, owner, contents)) = queue.pop() {
        budget = budget.saturating_sub(1);
        if budget == 0 {
            return Err(LayerEditError::LayerContentNotRewritable {
                stream: contents.first().copied().unwrap_or(ObjId::new(0, 0)),
                reason: "more than 10000 resource dictionaries",
            });
        }
        let mut names = OcNames::default();
        if let Some(props) = core.deref_dict(resources.get(b"Properties")) {
            for (name, value) in &props.0 {
                if *value == me {
                    names.props.insert(name.as_bytes().to_vec());
                } else if let Some(id) = value.as_reference() {
                    check_oc(id)?;
                }
            }
        }
        if remove && let Some(xobjects) = core.deref_dict(resources.get(b"XObject")) {
            for (name, value) in &xobjects.0 {
                let on_layer = value
                    .as_reference()
                    .and_then(|id| core.value(id))
                    .is_some_and(
                        |o| matches!(o, Object::Stream(x) if x.dict.get(b"OC") == Some(&me)),
                    );
                if on_layer {
                    names.xobjects.insert(name.as_bytes().to_vec());
                }
            }
        }
        if !names.props.is_empty() {
            let Some(owner) = owner else {
                return Err(LayerEditError::LayerContentNotRewritable {
                    stream: contents.first().copied().unwrap_or(ObjId::new(0, 0)),
                    reason: "its resources have no owning object",
                });
            };
            owners.insert(owner);
        }
        if names != OcNames::default() {
            for id in &contents {
                match streams.get(id) {
                    Some(existing) if *existing != names => {
                        return Err(LayerEditError::LayerContentNotRewritable {
                            stream: *id,
                            reason: "two pages draw it with different /Properties bindings",
                        });
                    }
                    _ => {
                        streams.insert(*id, names.clone());
                    }
                }
            }
        }
        for key in [b"XObject".as_slice(), b"Pattern"] {
            let Some(entries) = core.deref_dict(resources.get(key)) else {
                continue;
            };
            for id in entries
                .0
                .iter()
                .map(|(_, v)| v)
                .filter_map(Object::as_reference)
            {
                if !visited.insert(id) {
                    continue;
                }
                let Some(Object::Stream(s)) = core.value(id) else {
                    continue;
                };
                if let Some(oc) = s.dict.get(b"OC").and_then(Object::as_reference) {
                    check_oc(oc)?;
                    if oc == layer {
                        plan.xobject_oc.push(id);
                    }
                }
                if let Some(res) = core.deref_dict(s.dict.get(b"Resources")) {
                    queue.push((res, Some(id), vec![id]));
                }
            }
        }
    }
    for (id, names) in streams {
        let unreadable = |reason| LayerEditError::LayerContentNotRewritable { stream: id, reason };
        let Object::Stream(stream) = view.resolved(id) else {
            return Err(unreadable("it is not a stream"));
        };
        let raw = view
            .slice(stream.data_span)
            .ok_or_else(|| unreadable("its bytes are out of range"))?;
        let decoded = pdfcer_model::filters::decode_stream(&stream.dict, raw)
            .map_err(|_| unreadable("it could not be decoded"))?;
        let cs = ContentStream::parse(decoded).map_err(|_| unreadable("it could not be parsed"))?;
        if let Some((bytes, count)) =
            rewrite_oc_sections(&cs, &names, remove).map_err(unreadable)?
        {
            plan.rewrites.push((id, bytes, count));
        }
    }
    plan.owners = owners.into_iter().collect();
    Ok(plan)
}

/// The page or `/Pages` ancestor whose dictionary holds the `/Resources`
/// `page` inherits (§7.7.3.4), or `None` when there is none.
fn resources_owner(core: &SessionCore, page: ObjId) -> Option<ObjId> {
    let mut at = page;
    for _ in 0..64 {
        let d = core.value(at).and_then(Object::as_dict)?;
        if d.contains_key(b"Resources") {
            return Some(at);
        }
        at = d.get(b"Parent").and_then(Object::as_reference)?;
    }
    None
}

/// Whether `obj` contains a reference to `target`, looking through
/// nested arrays and arrays reached through a reference chain (a `/VE`
/// expression or `/OCGs`, §8.11.2.2) but not through dictionaries it only
/// references.
fn mentions_ref(core: &SessionCore, obj: &Object, target: ObjId, depth: usize) -> bool {
    if depth > 32 {
        return false;
    }
    match obj {
        Object::Reference(r) if *r == target => true,
        Object::Reference(_) => {
            let load = |id: ObjId| core.value(id).cloned();
            match resolved(&load, &BTreeMap::new(), obj) {
                Some(a @ Object::Array(_)) => {
                    mentions_ref(core, &a, target, depth.saturating_add(1))
                }
                _ => false,
            }
        }
        Object::Array(a) => a
            .iter()
            .any(|o| mentions_ref(core, o, target, depth.saturating_add(1))),
        Object::Dict(d) => {
            d.0.iter()
                .map(|(_, v)| v)
                .any(|o| mentions_ref(core, o, target, depth.saturating_add(1)))
        }
        _ => false,
    }
}
