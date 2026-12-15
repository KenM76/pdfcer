//! The layer-properties verbs: create a layer, edit one's properties, and the
//! guards and staging every layer verb shares.

use std::collections::BTreeMap;

use pdfcer_fonts::textstring::encode_text_string;
use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;
use pdfcer_session::signature_status::census;

use super::layer_oc::edit_default_config;
use super::layer_order::layer_node;
use super::{AttachEditError, check_encryption};
use crate::layer_edit::{LayerEdit, LayerEditOutcome};

type Staged = BTreeMap<ObjId, Object>;

/// The refusals every layer verb opens with: encryption that forbids
/// modifying contents, then a certification signature's structural limit.
pub(super) fn layer_guard(core: &SessionCore) -> Result<(), AttachEditError> {
    check_encryption(core, PermissionBit::ModifyContents)?;
    match census(core).structural_refusal() {
        Some(permission) => Err(AttachEditError::CertificationForbidsChange { permission }),
        None => Ok(()),
    }
}

/// The catalog id; a missing `/Root` refuses as `NotADictionary` so layer
/// verbs never write an `/OCProperties` with nowhere to hang it.
pub(super) fn root_catalog(core: &SessionCore) -> Result<ObjId, AttachEditError> {
    core.catalog_id().ok_or(AttachEditError::NotADictionary {
        id: ObjId::new(0, 0),
        key: "Root",
    })
}

/// Commit `staged` as one command of `kind`, writing only what differs from
/// the session; whether anything was written.
pub(super) fn commit_staged<H: SessionHost + ?Sized>(
    host: &mut H,
    kind: CommandKind,
    staged: Staged,
) -> bool {
    let core = host.core();
    let objects: Vec<ObjectWrite> = staged
        .into_iter()
        .filter(|(id, after)| core.value(*id) != Some(after))
        .map(|(id, after)| ObjectWrite {
            id,
            before: core.state.get(&id).cloned(),
            after: Some(after),
        })
        .collect();
    let changed = !objects.is_empty();
    if changed {
        apply::commit(
            host,
            Command {
                kind,
                objects,
                removals: Vec::new(),
                trailer: None,
            },
        );
    }
    changed
}

/// The catalog id when `layer` is a registered group of this document, after
/// the guards.
pub(super) fn require_layer(core: &SessionCore, layer: ObjId) -> Result<ObjId, AttachEditError> {
    layer_guard(core)?;
    let catalog_id = root_catalog(core)?;
    let ocp = core
        .value(catalog_id)
        .and_then(Object::as_dict)
        .and_then(|c| core.deref_dict(c.get(b"OCProperties")));
    let registered = ocp
        .as_ref()
        .and_then(|o| core.deref(o.get(b"OCGs")))
        .and_then(|a| {
            a.as_array()
                .map(|a| a.iter().any(|o| o.as_reference() == Some(layer)))
        })
        .unwrap_or(false);
    if !registered || !matches!(core.value(layer), Some(Object::Dict(_))) {
        return Err(AttachEditError::LayerNotFound { id: layer });
    }
    Ok(catalog_id)
}

/// Body of `EditSession::set_layer_properties`.
///
/// # Errors
///
/// As that verb.
pub fn set_layer_properties<H: SessionHost + ?Sized>(
    host: &mut H,
    layer: ObjId,
    edit: &LayerEdit,
) -> Result<LayerEditOutcome, AttachEditError> {
    let core = host.core();
    layer_guard(core)?;
    if edit.name.as_deref().is_some_and(str::is_empty) {
        return Err(AttachEditError::EmptyLayerName);
    }
    let catalog_id = require_layer(core, layer)?;
    let mut staged = Staged::new();
    stage_layer_edit(core, catalog_id, layer, edit, &mut staged);
    let changed = commit_staged(host, CommandKind::SetLayerProperties { layer }, staged);
    Ok(LayerEditOutcome { changed })
}

/// Stage `edit` for `layer`: the group's own entries and the default
/// configuration's `/ON`, `/OFF`, `/Locked` and `/AS`. Reads `staged` before
/// the document, so a group staged earlier in the same command is edited,
/// not re-read.
pub(super) fn stage_layer_edit(
    core: &SessionCore,
    catalog_id: ObjId,
    layer: ObjId,
    edit: &LayerEdit,
    staged: &mut Staged,
) {
    let load = |id: ObjId| core.value(id).cloned();
    let me = Object::Reference(layer);
    let mut group = Object::Reference(layer);
    layer_node(&load, staged, &mut group, |staged, g| {
        if let Object::Dict(g) = g {
            edit_group_entries(&load, staged, g, edit);
        }
    });
    let touches_d = edit.visible_by_default.is_some()
        || edit.locked.is_some()
        || edit.print.is_some()
        || edit.export.is_some();
    if !touches_d {
        return;
    }
    let mut catalog = Object::Reference(catalog_id);
    layer_node(&load, staged, &mut catalog, |staged, c| {
        let Object::Dict(c) = c else { return };
        let mut ocp = c.get(b"OCProperties").cloned().unwrap_or(Object::Null);
        layer_node(&load, staged, &mut ocp, |staged, o| {
            let Object::Dict(o) = o else { return };
            let mut d = o.get(b"D").cloned().unwrap_or(Object::Dict(Dict::new()));
            layer_node(&load, staged, &mut d, |staged, d| {
                let Object::Dict(d) = d else { return };
                edit_default_config(&load, staged, d, &me, edit);
            });
            o.insert(Name::from(b"D"), d);
        });
        c.insert(Name::from(b"OCProperties"), ocp);
    });
}

/// The group dictionary's own `/Name`, `/Intent` and `/Usage` entries.
fn edit_group_entries(
    load: &dyn Fn(ObjId) -> Option<Object>,
    staged: &mut Staged,
    g: &mut Dict,
    edit: &LayerEdit,
) {
    if let Some(name) = &edit.name {
        g.insert(
            Name::from(b"Name"),
            Object::String(encode_text_string(name)),
        );
    }
    if let Some(intent) = edit.intent {
        let current: Vec<Vec<u8>> = match g.get(b"Intent") {
            Some(Object::Name(n)) => vec![n.as_bytes().to_vec()],
            Some(Object::Array(a)) => a
                .iter()
                .filter_map(Object::as_name)
                .map(|n| n.as_bytes().to_vec())
                .collect(),
            _ => vec![b"View".to_vec()],
        };
        let has = |n: &[u8]| current.iter().any(|c| c == n);
        if !intent.is_named_by(has) {
            g.insert(Name::from(b"Intent"), intent.to_object());
        }
    }
    for (state, category, key) in [
        (edit.print, &b"Print"[..], &b"PrintState"[..]),
        (edit.export, &b"Export"[..], &b"ExportState"[..]),
    ] {
        if let Some(state) = state {
            edit_usage(load, staged, g, (category, key), state.as_name());
        }
    }
}

/// Set or clear one `/Usage` category's state entry.
fn edit_usage(
    load: &dyn Fn(ObjId) -> Option<Object>,
    staged: &mut Staged,
    g: &mut Dict,
    (category, key): (&[u8], &[u8]),
    on_off: Option<&[u8]>,
) {
    let mut usage = g
        .get(b"Usage")
        .cloned()
        .unwrap_or(Object::Dict(Dict::new()));
    layer_node(load, staged, &mut usage, |staged, u| {
        let Object::Dict(u) = u else { return };
        let Some(on_off) = on_off else {
            u.remove(category);
            return;
        };
        let mut sub = u
            .get(category)
            .cloned()
            .unwrap_or(Object::Dict(Dict::new()));
        layer_node(load, staged, &mut sub, |_, s| {
            if let Object::Dict(s) = s {
                s.insert(Name(key.to_vec()), Object::Name(Name::from(on_off)));
            } else {
                let mut d = Dict::new();
                d.insert(Name(key.to_vec()), Object::Name(Name::from(on_off)));
                *s = Object::Dict(d);
            }
        });
        u.insert(Name(category.to_vec()), sub);
    });
    match &usage {
        Object::Dict(u) if u.is_empty() => {
            g.remove(b"Usage");
        }
        _ => g.insert(Name::from(b"Usage"), usage),
    };
}

/// Body of `EditSession::add_layer`.
///
/// # Errors
///
/// As that verb.
pub fn add_layer<H: SessionHost + ?Sized>(
    host: &mut H,
    name: &str,
    edit: &LayerEdit,
) -> Result<ObjId, AttachEditError> {
    layer_guard(host.core())?;
    if name.is_empty() {
        return Err(AttachEditError::EmptyLayerName);
    }
    let core = host.core_mut();
    let catalog_id = root_catalog(core)?;
    let layer = ObjId::new(
        core.alloc_number()
            .ok_or(AttachEditError::ObjectNumbersExhausted)?,
        0,
    );
    let mut staged = Staged::new();
    let mut group = Dict::new();
    group.insert(Name::from(b"Type"), Object::Name(Name::from(b"OCG")));
    group.insert(
        Name::from(b"Name"),
        Object::String(encode_text_string(name)),
    );
    staged.insert(layer, Object::Dict(group));
    register_layer(core, catalog_id, layer, &mut staged);

    let mut rest = edit.clone();
    rest.name = None;
    if rest.visible_by_default.is_none() {
        rest.visible_by_default = Some(true);
    }
    stage_layer_edit(core, catalog_id, layer, &rest, &mut staged);
    commit_staged(host, CommandKind::AddLayer { layer }, staged);
    Ok(layer)
}

/// Append `layer` to `/OCProperties /OCGs` and to the root of `/D /Order`,
/// creating either when absent (an absent `/Order` presents no groups).
fn register_layer(core: &SessionCore, catalog_id: ObjId, layer: ObjId, staged: &mut Staged) {
    let load = |id: ObjId| core.value(id).cloned();
    let me = Object::Reference(layer);
    let append = |staged: &mut Staged, slot: Option<&Object>| {
        let mut list = slot.cloned().unwrap_or(Object::Array(Vec::new()));
        layer_node(&load, staged, &mut list, |_, a| match a {
            Object::Array(a) => a.push(me.clone()),
            other => *other = Object::Array(vec![me.clone()]),
        });
        list
    };
    let mut catalog = Object::Reference(catalog_id);
    layer_node(&load, staged, &mut catalog, |staged, c| {
        let Object::Dict(c) = c else { return };
        let mut ocp = c
            .get(b"OCProperties")
            .cloned()
            .unwrap_or(Object::Dict(Dict::new()));
        layer_node(&load, staged, &mut ocp, |staged, o| {
            if !matches!(o, Object::Dict(_)) {
                *o = Object::Dict(Dict::new());
            }
            let Object::Dict(o) = o else { return };
            let ocgs = append(staged, o.get(b"OCGs"));
            o.insert(Name::from(b"OCGs"), ocgs);
            let mut d = o.get(b"D").cloned().unwrap_or(Object::Dict(Dict::new()));
            layer_node(&load, staged, &mut d, |staged, d| {
                if !matches!(d, Object::Dict(_)) {
                    *d = Object::Dict(Dict::new());
                }
                let Object::Dict(d) = d else { return };
                let order = append(staged, d.get(b"Order"));
                d.insert(Name::from(b"Order"), order);
            });
            o.insert(Name::from(b"D"), d);
        });
        c.insert(Name::from(b"OCProperties"), ocp);
    });
}
