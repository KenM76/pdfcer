//! The reading halves of `merge_layers` and `delete_layer`: everything outside
//! the configuration that names a layer, found without writing anything.
//!
//! Workspace-internal: `pdfcer_core::edit::EditSession` stages and commits
//! what these compute.

use std::collections::{BTreeMap, BTreeSet};

use pdfcer_model::content::ContentStream;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::optional_content::is_ocmd;
use pdfcer_model::page_tree;
use pdfcer_model::view::DocumentView;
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
    /// Annotations and XObjects whose `/OC` is a membership dictionary
    /// written in place that names a merged group.
    pub inline_oc: Vec<ObjId>,
    /// Per resource owner, the `/Properties` names bound to a membership
    /// dictionary written in place that names a merged group.
    pub inline_props: BTreeMap<ObjId, BTreeSet<Vec<u8>>>,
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
    let view = core.view();
    let pages = page_tree::pages_in(&view)?;
    let mut scan = MergeScan {
        core,
        view: &view,
        set,
        plan: LayerMergePlan::default(),
        owners: BTreeSet::new(),
        memberships: BTreeSet::new(),
        visited: BTreeSet::new(),
    };
    let mut queue: Vec<(Dict, Option<ObjId>)> = Vec::new();
    for page in &pages {
        scan.annotations(page.id, &mut queue);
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
            scan.properties(&props, owner);
        }
        for key in [b"XObject".as_slice(), b"Pattern"] {
            let Some(entries) = core.deref_dict(resources.get(key)) else {
                continue;
            };
            for id in entries.0.iter().filter_map(|(_, v)| v.as_reference()) {
                if !scan.visited.insert(id) {
                    continue;
                }
                let Some(Object::Stream(s)) = core.value(id) else {
                    continue;
                };
                if let Some(oc) = s.dict.get(b"OC") {
                    scan.oc_entry(oc, id, OcHolder::XObject);
                }
                if let Some(res) = core.deref_dict(s.dict.get(b"Resources")) {
                    queue.push((res, Some(id)));
                }
            }
        }
    }
    let mut plan = scan.plan;
    plan.owners = scan.owners.into_iter().collect();
    plan.memberships = scan.memberships.into_iter().collect();
    Ok(plan)
}

/// What an `/OC` entry or a `/Properties` value names, read through its
/// reference chain (ISO 32000-2 §7.3.10).
enum OcTarget<'a> {
    /// A reference to anything but a membership dictionary.
    Group(ObjId),
    /// A membership dictionary (§8.11.2.2), with its reference unless it is
    /// written in place: §8.11.3.2 requires only a group to be indirect.
    Membership(&'a Dict, Option<ObjId>),
    /// A group written in place, or no dictionary at all.
    Other,
}

fn oc_target<'a, G: ObjectGraph + ?Sized>(graph: &'a G, value: &'a Object) -> OcTarget<'a> {
    match graph.resolve(value) {
        Object::Dict(d) if is_ocmd(graph, d) => OcTarget::Membership(d, value.as_reference()),
        _ => value
            .as_reference()
            .map_or(OcTarget::Other, OcTarget::Group),
    }
}

/// Which list of a [`LayerMergePlan`] an `/OC` entry's holder joins.
#[derive(Clone, Copy)]
enum OcHolder {
    Annotation,
    XObject,
}

/// The state of [`plan_layer_merge`]'s walk.
struct MergeScan<'a> {
    core: &'a SessionCore,
    view: &'a DocumentView<'a>,
    set: &'a BTreeSet<ObjId>,
    plan: LayerMergePlan,
    owners: BTreeSet<ObjId>,
    memberships: BTreeSet<ObjId>,
    visited: BTreeSet<ObjId>,
}

/// What a merge does with one `/OC` entry or `/Properties` value.
enum MergeHit {
    /// It is a merged group: retarget the entry.
    Group,
    /// It is a membership dictionary written in place that names one:
    /// retarget inside it.
    Inline,
    /// Nothing, or a referenced membership dictionary (now noted).
    None,
}

impl MergeScan<'_> {
    fn hit(&mut self, value: &Object) -> MergeHit {
        match oc_target(self.view, value) {
            OcTarget::Group(id) if self.set.contains(&id) => MergeHit::Group,
            OcTarget::Membership(d, id) => {
                let named = Object::Dict(d.clone());
                if !self
                    .set
                    .iter()
                    .any(|&m| mentions_ref(self.core, &named, m, 0))
                {
                    return MergeHit::None;
                }
                match id {
                    Some(id) if !self.set.contains(&id) => {
                        self.memberships.insert(id);
                        MergeHit::None
                    }
                    Some(_) => MergeHit::Group,
                    None => MergeHit::Inline,
                }
            }
            _ => MergeHit::None,
        }
    }

    fn oc_entry(&mut self, oc: &Object, holder: ObjId, kind: OcHolder) {
        match (self.hit(oc), kind) {
            (MergeHit::Group, OcHolder::Annotation) => self.plan.annots.push(holder),
            (MergeHit::Group, OcHolder::XObject) => self.plan.xobjects.push(holder),
            (MergeHit::Inline, _) => self.plan.inline_oc.push(holder),
            (MergeHit::None, _) => {}
        }
    }

    fn properties(&mut self, props: &Dict, owner: Option<ObjId>) {
        let mut binds = false;
        for (name, value) in &props.0 {
            match self.hit(value) {
                MergeHit::Group => binds = true,
                MergeHit::Inline => {
                    if let Some(owner) = owner {
                        let names = self.plan.inline_props.entry(owner).or_default();
                        names.insert(name.as_bytes().to_vec());
                    }
                }
                MergeHit::None => {}
            }
        }
        if binds && let Some(owner) = owner {
            self.owners.insert(owner);
        }
    }

    /// Note the page's annotations' `/OC` entries and queue their
    /// appearance streams' resources.
    fn annotations(&mut self, page: ObjId, queue: &mut Vec<(Dict, Option<ObjId>)>) {
        let core = self.core;
        let annots = core
            .value(page)
            .and_then(Object::as_dict)
            .and_then(|d| core.deref(d.get(b"Annots")))
            .and_then(|a| a.as_array().map(<[Object]>::to_vec))
            .unwrap_or_default();
        for annot in annots.iter().filter_map(Object::as_reference) {
            let Some(Object::Dict(a)) = core.value(annot) else {
                continue;
            };
            if let Some(oc) = a.get(b"OC") {
                self.oc_entry(oc, annot, OcHolder::Annotation);
            }
            let Some(ap) = core.deref_dict(a.get(b"AP")) else {
                continue;
            };
            for id in appearance_ids(&ap) {
                if self.visited.insert(id)
                    && let Some(Object::Stream(s)) = core.value(id)
                    && let Some(res) = core.deref_dict(s.dict.get(b"Resources"))
                {
                    queue.push((res, Some(id)));
                }
            }
        }
    }
}

/// The appearance streams an `/AP` dictionary references, directly or
/// through a state subdictionary (§12.5.5).
fn appearance_ids(ap: &Dict) -> Vec<ObjId> {
    ap.0.iter()
        .flat_map(|(_, v)| match v {
            Object::Reference(id) => vec![*id],
            Object::Dict(states) => states
                .0
                .iter()
                .filter_map(|(_, v)| v.as_reference())
                .collect(),
            _ => Vec::new(),
        })
        .collect()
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
    // `holder` stands for a membership dictionary written in place.
    let check_oc = |oc: &Object, holder: ObjId| -> Result<(), LayerEditError> {
        match oc_target(&view, oc) {
            OcTarget::Membership(d, id)
                if id != Some(layer) && mentions_ref(core, &Object::Dict(d.clone()), layer, 0) =>
            {
                let ocmd = id.unwrap_or(holder);
                Err(LayerEditError::LayerInMembership { layer, ocmd })
            }
            _ => Ok(()),
        }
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
            if let Some(value) = a.get(b"OC") {
                check_oc(value, annot)?;
            }
            if let Some(oc) = a.get(b"OC").and_then(Object::as_reference) {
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
                appearances.extend(appearance_ids(&ap));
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
                } else {
                    let holder = owner.or(contents.first().copied());
                    check_oc(value, holder.unwrap_or(ObjId::new(0, 0)))?;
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
                if let Some(oc) = s.dict.get(b"OC") {
                    check_oc(oc, id)?;
                    if oc.as_reference() == Some(layer) {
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
