//! The layer verbs that remove or fold groups away: delete, flatten, merge.

use std::collections::{BTreeMap, BTreeSet};

use pdfcer_fonts::textstring::decode_text_string;
use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::span::ByteSpan;
use pdfcer_session::apply::SessionHost;
use pdfcer_session::checkpoint::{abandon, checkpoint, pushed_since};
use pdfcer_session::fold;
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

use super::layer_oc::{forget_group_in_config, retarget_group_refs};
use super::layer_order::{dict_mut, layer_node};
use super::layer_plan::{LayerDeletePlan, plan_layer_delete, plan_layer_merge};
use super::layer_props::{commit_staged, require_layer};
use super::layer_writable::{CatalogWrites, D_ALL, check_catalog};
use super::{LayerEditError, check_encryption};
use crate::layer_edit::{
    HiddenLayerPolicy, LayerContentPolicy, LayerDeleteOutcome, LayerFlattenOutcome,
    LayerMergeOutcome,
};
use crate::layers::{Layer, read_layers};

type Staged = BTreeMap<ObjId, Object>;
type Load<'a> = &'a dyn Fn(ObjId) -> Option<Object>;

/// Body of `LayersMut::delete_layer`.
///
/// # Errors
///
/// As that verb.
pub fn delete_layer<H: SessionHost + ?Sized>(
    host: &mut H,
    layer: ObjId,
    policy: LayerContentPolicy,
) -> Result<LayerDeleteOutcome, LayerEditError> {
    let remove = matches!(policy, LayerContentPolicy::RemoveContent);
    let catalog_id = require_layer(host.core(), layer)?;
    check_catalog(host.core(), catalog_id, FORGET_WRITES)?;
    let plan = plan_layer_delete(host.core(), layer, remove)?;
    let mut outcome = LayerDeleteOutcome {
        annotations: plan.annots.len().saturating_add(plan.removed_annots.len()),
        xobjects: plan.xobject_oc.len(),
        ..LayerDeleteOutcome::default()
    };
    let mut rewrites: Vec<(ObjId, ByteSpan, usize)> = Vec::new();
    for (id, bytes, count) in &plan.rewrites {
        outcome.sections = outcome.sections.saturating_add(count.sections);
        outcome.paints = outcome.paints.saturating_add(count.paints);
        outcome.xobject_calls = outcome.xobject_calls.saturating_add(count.calls);
        outcome.streams = outcome.streams.saturating_add(1);
        rewrites.push((*id, host.core_mut().stage_bytes(bytes), bytes.len()));
    }
    let core = host.core();
    let load = |id: ObjId| core.value(id).cloned();
    let mut staged = Staged::new();
    stage_rewritten_streams(&load, &mut staged, rewrites);
    strip_layer_bindings(&load, &mut staged, &plan, layer);
    strip_layer_annotations(&load, &mut staged, &plan);
    forget_layer_in_catalog(&load, &mut staged, catalog_id, &BTreeSet::from([layer]));
    outcome.changed = commit_staged(host, CommandKind::DeleteLayer { layer }, staged);
    Ok(outcome)
}

/// What forgetting a group in the catalog writes: `/OCGs` and every
/// configuration array.
const FORGET_WRITES: CatalogWrites<'static> = CatalogWrites {
    ocgs: true,
    d: &D_ALL,
    configs: true,
};

/// Point each rewritten content stream at its new bytes, unfiltered.
fn stage_rewritten_streams(
    load: Load<'_>,
    staged: &mut Staged,
    rewrites: Vec<(ObjId, ByteSpan, usize)>,
) {
    for (id, span, len) in rewrites {
        let Some(Object::Stream(mut stream)) = load(id) else {
            continue;
        };
        for key in [b"Filter".as_slice(), b"DecodeParms", b"DL"] {
            stream.dict.remove(key);
        }
        stream.dict.insert(
            Name::from(b"Length"),
            Object::Integer(i64::try_from(len).unwrap_or(i64::MAX)),
        );
        stream.data_span = span;
        staged.insert(id, Object::Stream(stream));
    }
}

/// Drop the layer's names from each owner's `/Resources /Properties`.
fn strip_layer_bindings(load: Load<'_>, staged: &mut Staged, plan: &LayerDeletePlan, layer: ObjId) {
    let me = Object::Reference(layer);
    for owner in &plan.owners {
        let mut slot = Object::Reference(*owner);
        layer_node(load, staged, &mut slot, |staged, o| {
            let Some(o) = dict_mut(o) else { return };
            let Some(mut res) = o.get(b"Resources").cloned() else {
                return;
            };
            layer_node(load, staged, &mut res, |staged, r| {
                let Some(r) = dict_mut(r) else { return };
                let Some(mut props) = r.get(b"Properties").cloned() else {
                    return;
                };
                layer_node(load, staged, &mut props, |_, p| {
                    if let Some(p) = dict_mut(p) {
                        p.0.retain(|(_, v)| *v != me);
                    }
                });
                r.insert(Name::from(b"Properties"), props);
            });
            o.insert(Name::from(b"Resources"), res);
        });
    }
}

/// Remove the layer's annotations from their pages and clear `/OC` from the
/// annotations and XObjects that stay.
fn strip_layer_annotations(load: Load<'_>, staged: &mut Staged, plan: &LayerDeletePlan) {
    for (page, annot, popup) in &plan.removed_annots {
        let gone = |x: &Object| {
            let r = x.as_reference();
            r == Some(*annot) || (popup.is_some() && r == *popup)
        };
        let mut slot = Object::Reference(*page);
        layer_node(load, staged, &mut slot, |staged, p| {
            let Object::Dict(p) = p else { return };
            let Some(mut annots) = p.get(b"Annots").cloned() else {
                return;
            };
            layer_node(load, staged, &mut annots, |_, a| {
                if let Object::Array(a) = a {
                    a.retain(|x| !gone(x));
                }
            });
            p.insert(Name::from(b"Annots"), annots);
        });
    }
    for id in plan.xobject_oc.iter().chain(&plan.annots) {
        let mut slot = Object::Reference(*id);
        layer_node(load, staged, &mut slot, |_, o| {
            if let Some(o) = dict_mut(o) {
                o.remove(b"OC");
            }
        });
    }
}

/// Remove every group in `gone` from `/OCGs` and from the default and
/// alternate configurations.
fn forget_layer_in_catalog(
    load: Load<'_>,
    staged: &mut Staged,
    catalog_id: ObjId,
    gone: &BTreeSet<ObjId>,
) {
    let mut catalog = Object::Reference(catalog_id);
    layer_node(load, staged, &mut catalog, |staged, c| {
        let Object::Dict(c) = c else { return };
        let Some(mut ocp) = c.get(b"OCProperties").cloned() else {
            return;
        };
        layer_node(load, staged, &mut ocp, |staged, o| {
            let Object::Dict(o) = o else { return };
            if let Some(mut ocgs) = o.get(b"OCGs").cloned() {
                layer_node(load, staged, &mut ocgs, |_, a| {
                    if let Object::Array(a) = a {
                        a.retain(|x| !x.as_reference().is_some_and(|r| gone.contains(&r)));
                    }
                });
                o.insert(Name::from(b"OCGs"), ocgs);
            }
            for &layer in gone {
                forget_in_configs(load, staged, o, &Object::Reference(layer));
            }
        });
        c.insert(Name::from(b"OCProperties"), ocp);
    });
}

/// Forget group `me` in `/D` and in every `/Configs` entry.
fn forget_in_configs(load: Load<'_>, staged: &mut Staged, o: &mut Dict, me: &Object) {
    if let Some(mut d) = o.get(b"D").cloned() {
        layer_node(load, staged, &mut d, |staged, d| {
            forget_group_in_config(load, staged, d, me);
        });
        o.insert(Name::from(b"D"), d);
    }
    if let Some(mut configs) = o.get(b"Configs").cloned() {
        layer_node(load, staged, &mut configs, |staged, a| {
            let Object::Array(a) = a else { return };
            for d in a.iter_mut() {
                layer_node(load, staged, d, |staged, d| {
                    forget_group_in_config(load, staged, d, me);
                });
            }
        });
        o.insert(Name::from(b"Configs"), configs);
    }
}

/// The name a layer is told to the operator by: quoted when declared, else
/// its object id.
fn layer_label(l: &Layer) -> String {
    if l.name_declared {
        format!("{:?}", l.name)
    } else {
        l.id.to_string()
    }
}

fn joined_labels(layers: &[&Layer]) -> String {
    layers
        .iter()
        .map(|l| layer_label(l))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Body of `LayersMut::flatten_layers`.
///
/// # Errors
///
/// As that verb.
pub fn flatten_layers<H: SessionHost + ?Sized>(
    host: &mut H,
    hidden: HiddenLayerPolicy,
) -> Result<LayerFlattenOutcome, LayerEditError> {
    check_encryption(host.core(), PermissionBit::ModifyContents)?;
    let read = read_layers(host.core());
    let registered: Vec<&Layer> = read.layers.iter().filter(|l| l.in_default_config).collect();
    let (visible, hidden_layers): (Vec<&Layer>, Vec<&Layer>) =
        registered.iter().partition(|l| l.visible_by_default);
    if hidden == HiddenLayerPolicy::Refuse && !hidden_layers.is_empty() {
        return Err(LayerEditError::HiddenLayersNeedPolicy {
            layers: hidden_layers.iter().map(|l| l.id).collect(),
        });
    }
    let hidden_content = match hidden {
        HiddenLayerPolicy::Remove => LayerContentPolicy::RemoveContent,
        _ => LayerContentPolicy::KeepUnlayered,
    };
    let steps = visible
        .iter()
        .map(|l| (l.id, LayerContentPolicy::KeepUnlayered))
        .chain(hidden_layers.iter().map(|l| (l.id, hidden_content)));

    let before = checkpoint(host.core());
    let mut outcome = LayerFlattenOutcome::default();
    for (layer, policy) in steps {
        match delete_layer(host, layer, policy) {
            Ok(d) => {
                outcome.layers = outcome.layers.saturating_add(1);
                outcome.sections = outcome.sections.saturating_add(d.sections);
                outcome.annotations = outcome.annotations.saturating_add(d.annotations);
                outcome.xobjects = outcome.xobjects.saturating_add(d.xobjects);
                outcome.paints = outcome
                    .paints
                    .saturating_add(d.paints.saturating_add(d.xobject_calls));
            }
            Err(err) => {
                abandon(host, before);
                return Err(err);
            }
        }
    }
    let pushed = pushed_since(host.core(), &before);
    outcome.changed = pushed > 0;
    if !visible.is_empty() {
        outcome.disclosures.push(format!(
            "kept what {} drew, now on no layer",
            joined_labels(&visible)
        ));
    }
    if !hidden_layers.is_empty() {
        outcome.hidden_layers = hidden_layers.len();
        let names = joined_labels(&hidden_layers);
        outcome.disclosures.push(match hidden {
            HiddenLayerPolicy::Remove => format!(
                "removed what hidden {names} drew; an incremental save keeps it in the previous revision"
            ),
            _ => format!("hidden {names} now always show"),
        });
    }
    let unregistered = read.layers.iter().filter(|l| !l.in_default_config).count();
    if unregistered > 0 {
        outcome.unregistered = unregistered;
        outcome.disclosures.push(format!(
            "left {unregistered} group(s) missing from the layer list in place"
        ));
    }
    if pushed > 1 && !fold::coalesce(host, pushed, CommandKind::FlattenLayers) {
        outcome
            .disclosures
            .push(format!("undoing this takes {pushed} undo steps"));
    } else if pushed == 1 {
        fold::coalesce(host, 1, CommandKind::FlattenLayers);
    }
    Ok(outcome)
}

/// Body of `LayersMut::merge_layers`.
///
/// # Errors
///
/// As that verb.
pub fn merge_layers<H: SessionHost + ?Sized>(
    host: &mut H,
    target: ObjId,
    merged: &[ObjId],
) -> Result<LayerMergeOutcome, LayerEditError> {
    let core = host.core();
    let catalog_id = require_layer(core, target)?;
    check_catalog(core, catalog_id, FORGET_WRITES)?;
    let mut set: BTreeSet<ObjId> = BTreeSet::new();
    for &layer in merged {
        require_layer(core, layer)?;
        if layer != target {
            set.insert(layer);
        }
    }
    let mut outcome = LayerMergeOutcome::default();
    if set.is_empty() {
        return Ok(outcome);
    }
    let plan = plan_layer_merge(core, &set)?;
    outcome.layers = set.len();
    outcome
        .disclosures
        .push(merge_disclosure(core, target, &set));

    let load = |id: ObjId| core.value(id).cloned();
    let to = Object::Reference(target);
    let mut staged = Staged::new();
    let none = BTreeSet::new();
    let owners = plan.owners.iter().chain(plan.inline_props.keys());
    for owner in owners.collect::<BTreeSet<_>>() {
        let mut slot = Object::Reference(*owner);
        let bindings = &mut outcome.bindings;
        let inline = plan.inline_props.get(owner).unwrap_or(&none);
        layer_node(&load, &mut staged, &mut slot, |staged, o| {
            let rebound = rebind_properties(&load, staged, o, &set, &to, inline);
            *bindings = bindings.saturating_add(rebound);
        });
    }
    for id in plan.annots.iter().chain(&plan.xobjects) {
        let mut slot = Object::Reference(*id);
        layer_node(&load, &mut staged, &mut slot, |_, o| {
            if let Some(o) = dict_mut(o) {
                o.insert(Name::from(b"OC"), to.clone());
            }
        });
    }
    outcome.annotations = plan.annots.len();
    outcome.xobjects = plan.xobjects.len();
    for id in &plan.memberships {
        let mut slot = Object::Reference(*id);
        layer_node(&load, &mut staged, &mut slot, |staged, o| {
            retarget_membership(&load, staged, o, &set, &to);
        });
    }
    for id in &plan.inline_oc {
        let mut slot = Object::Reference(*id);
        layer_node(&load, &mut staged, &mut slot, |staged, o| {
            let Some(o) = dict_mut(o) else { return };
            if let Some(mut oc) = o.get(b"OC").cloned() {
                retarget_membership(&load, staged, &mut oc, &set, &to);
                o.insert(Name::from(b"OC"), oc);
            }
        });
    }
    let inline: usize = plan.inline_props.values().map(BTreeSet::len).sum();
    outcome.memberships = plan
        .memberships
        .len()
        .saturating_add(plan.inline_oc.len())
        .saturating_add(inline);
    forget_layer_in_catalog(&load, &mut staged, catalog_id, &set);
    outcome.changed = commit_staged(host, CommandKind::MergeLayers { target }, staged);
    Ok(outcome)
}

/// What the operator is told a merge did: the merged layers took the target's
/// properties.
fn merge_disclosure(core: &SessionCore, target: ObjId, set: &BTreeSet<ObjId>) -> String {
    let name_of = |id: ObjId| {
        core.value(id)
            .and_then(Object::as_dict)
            .and_then(|d| match d.get(b"Name") {
                Some(Object::String(b)) => Some(decode_text_string(b).text),
                _ => None,
            })
            .unwrap_or_else(|| id.to_string())
    };
    let names: Vec<String> = set.iter().map(|&id| format!("{:?}", name_of(id))).collect();
    format!(
        "merged {} into {:?}: what they drew now shows, hides, locks, prints and exports as {:?} does",
        names.join(", "),
        name_of(target),
        name_of(target),
    )
}

/// Retarget a membership dictionary's `/OCGs` and `/VE` from the merged
/// groups to `to` (§8.11.2.2), writing through reference chains.
fn retarget_membership(
    load: Load<'_>,
    staged: &mut Staged,
    ocmd: &mut Object,
    set: &BTreeSet<ObjId>,
    to: &Object,
) {
    let Some(o) = dict_mut(ocmd) else { return };
    for key in [b"OCGs".as_slice(), b"VE"] {
        if let Some(mut v) = o.get(key).cloned() {
            retarget_group_refs(load, staged, &mut v, set, to, 0);
            o.insert(Name::from(key), v);
        }
    }
}

/// Rebind every `/Resources /Properties` entry naming a merged group to
/// `to`, and retarget inside the membership dictionaries written in place
/// under the names in `inline`; how many entries were rebound.
fn rebind_properties(
    load: Load<'_>,
    staged: &mut Staged,
    owner: &mut Object,
    set: &BTreeSet<ObjId>,
    to: &Object,
    inline: &BTreeSet<Vec<u8>>,
) -> usize {
    let mut bindings: usize = 0;
    let Some(o) = dict_mut(owner) else { return 0 };
    let Some(mut res) = o.get(b"Resources").cloned() else {
        return 0;
    };
    layer_node(load, staged, &mut res, |staged, r| {
        let Some(r) = dict_mut(r) else { return };
        let Some(mut props) = r.get(b"Properties").cloned() else {
            return;
        };
        layer_node(load, staged, &mut props, |staged, p| {
            let Some(p) = dict_mut(p) else { return };
            for (name, v) in &mut p.0 {
                if v.as_reference().is_some_and(|r| set.contains(&r)) {
                    *v = to.clone();
                    bindings = bindings.saturating_add(1);
                } else if inline.contains(name.as_bytes()) {
                    retarget_membership(load, staged, v, set, to);
                }
            }
        });
        r.insert(Name::from(b"Properties"), props);
    });
    o.insert(Name::from(b"Resources"), res);
    bindings
}
