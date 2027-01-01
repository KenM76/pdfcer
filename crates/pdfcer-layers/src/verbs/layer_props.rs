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

use super::layer_chain::{Values, edit_entry, set_membership, value_node};
use super::layer_oc::edit_default_config;
use super::layer_order::layer_node;
use super::layer_view_state::{stage_view_state, view_differs};
use super::layer_writable::{
    CatalogWrites, D_AS, D_LOCKED, D_OFF, D_ON, D_ORDER, check_catalog, check_usage,
};
use super::{LayerEditError, check_encryption};
use crate::layer_edit::{LayerEdit, LayerEditOutcome};

type Staged = BTreeMap<ObjId, Object>;

/// The refusals every layer verb opens with: encryption that forbids
/// modifying contents, then a certification signature's structural limit.
pub(crate) fn layer_guard(core: &SessionCore) -> Result<(), LayerEditError> {
    check_encryption(core, PermissionBit::ModifyContents)?;
    match census(core).structural_refusal() {
        Some(permission) => Err(LayerEditError::CertificationForbidsChange { permission }),
        None => Ok(()),
    }
}

/// The catalog id; a missing `/Root` refuses as `NotADictionary` so layer
/// verbs never write an `/OCProperties` with nowhere to hang it.
pub(crate) fn root_catalog(core: &SessionCore) -> Result<ObjId, LayerEditError> {
    core.catalog_id().ok_or(LayerEditError::NotADictionary {
        id: ObjId::new(0, 0),
        key: "Root",
    })
}

/// Commit `staged` as one command of `kind`, writing only what differs from
/// the session; whether anything was written.
pub(crate) fn commit_staged<H: SessionHost + ?Sized>(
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
/// the guards. `/OCProperties` and `/OCGs` are read through reference chains.
pub(crate) fn require_layer(core: &SessionCore, layer: ObjId) -> Result<ObjId, LayerEditError> {
    layer_guard(core)?;
    let catalog_id = root_catalog(core)?;
    let v = Values::new(core);
    let none = Staged::new();
    let entry = |d: Option<&Object>, key: &[u8]| {
        d.and_then(Object::as_dict)
            .and_then(|d| d.get(key))
            .and_then(|o| v.resolved(&none, o))
    };
    let ocp = entry(core.value(catalog_id), b"OCProperties");
    let registered = entry(ocp.as_ref(), b"OCGs").is_some_and(|a| {
        a.as_array()
            .is_some_and(|a| a.iter().any(|o| o.as_reference() == Some(layer)))
    });
    if !registered || !matches!(core.value(layer), Some(Object::Dict(_))) {
        return Err(LayerEditError::LayerNotFound { id: layer });
    }
    Ok(catalog_id)
}

/// Body of `LayersMut::set_layer_properties`.
///
/// # Errors
///
/// As that verb.
pub fn set_layer_properties<H: SessionHost + ?Sized>(
    host: &mut H,
    layer: ObjId,
    edit: &LayerEdit,
) -> Result<LayerEditOutcome, LayerEditError> {
    let core = host.core();
    layer_guard(core)?;
    if edit.name.as_deref().is_some_and(str::is_empty) {
        return Err(LayerEditError::EmptyLayerName);
    }
    let catalog_id = require_layer(core, layer)?;
    check_layer_edit(core, catalog_id, Some(layer), edit, false)?;
    let mut staged = Staged::new();
    stage_layer_edit(core, catalog_id, layer, edit, &mut staged);
    stage_view_state(core, layer, edit, &mut staged)?;
    let changed = commit_staged(host, CommandKind::SetLayerProperties { layer }, staged);
    Ok(LayerEditOutcome {
        changed,
        view_differs: view_differs(host.core(), layer, edit),
    })
}

/// Refuse before staging when an entry `edit` writes cannot be written
/// ([`super::layer_writable`]): `/Usage` and its categories for a print or
/// export change to `layer`, the default configuration for any state change,
/// and `/OCGs` and `/D /Order` too when `adding`.
fn check_layer_edit(
    core: &SessionCore,
    catalog_id: ObjId,
    layer: Option<ObjId>,
    edit: &LayerEdit,
    adding: bool,
) -> Result<(), LayerEditError> {
    let mut d = Vec::new();
    if adding {
        d.push(D_ORDER);
    }
    if edit.visible_by_default.is_some() {
        d.extend([D_ON, D_OFF]);
    }
    if edit.locked.is_some() {
        d.push(D_LOCKED);
    }
    let mut categories = Vec::new();
    if edit.print.is_some() {
        categories.push((&b"Print"[..], "/Usage /Print"));
    }
    if edit.export.is_some() {
        categories.push((&b"Export"[..], "/Usage /Export"));
    }
    if !categories.is_empty() {
        d.push(D_AS);
    }
    if adding || !d.is_empty() {
        let writes = CatalogWrites {
            ocgs: adding,
            d: &d,
            configs: false,
        };
        check_catalog(core, catalog_id, writes)?;
    }
    if let Some(Object::Dict(group)) = layer.and_then(|l| core.value(l)) {
        check_usage(core, group, &categories)?;
    }
    Ok(())
}

/// Stage `edit` for `layer`: the group's own entries and the default
/// configuration's `/ON`, `/OFF`, `/Locked` and `/AS`. Reads `staged` before
/// the document, so a group staged earlier in the same command is edited,
/// not re-read. Values are reached and copied as [`super::layer_chain`]
/// describes; a property already as asked writes nothing.
pub(crate) fn stage_layer_edit(
    core: &SessionCore,
    catalog_id: ObjId,
    layer: ObjId,
    edit: &LayerEdit,
    staged: &mut Staged,
) {
    let v = Values::new(core);
    let load = |id: ObjId| v.load(id);
    let me = Object::Reference(layer);
    let mut group = Object::Reference(layer);
    layer_node(&load, staged, &mut group, |staged, g| {
        if let Object::Dict(g) = g {
            edit_group_entries(&v, staged, g, edit);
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
        edit_entry(c, b"OCProperties", |ocp| {
            value_node(&v, staged, ocp, |staged, o| {
                let Object::Dict(o) = o else { return };
                edit_entry(o, b"D", |d| {
                    if !matches!(v.resolved(staged, d), Some(Object::Dict(_))) {
                        // Table 101 makes `/D` required; one is created only
                        // to hold a change.
                        let mut fresh = Dict::new();
                        edit_default_config(&v, staged, &mut fresh, &me, edit);
                        if !fresh.is_empty() {
                            *d = Object::Dict(fresh);
                        }
                        return;
                    }
                    value_node(&v, staged, d, |staged, d| {
                        if let Object::Dict(d) = d {
                            edit_default_config(&v, staged, d, &me, edit);
                        }
                    });
                });
            });
        });
    });
}

/// The group dictionary's own `/Name`, `/Intent` and `/Usage` entries.
fn edit_group_entries(v: &Values<'_>, staged: &mut Staged, g: &mut Dict, edit: &LayerEdit) {
    if let Some(name) = &edit.name {
        let name = Object::String(encode_text_string(name));
        let current = g.get(b"Name").and_then(|o| v.resolved(staged, o));
        if current.as_ref() != Some(&name) {
            g.insert(Name::from(b"Name"), name);
        }
    }
    if let Some(intent) = edit.intent {
        let current: Vec<Vec<u8>> = match g.get(b"Intent").and_then(|o| v.resolved(staged, o)) {
            Some(Object::Name(n)) => vec![n.as_bytes().to_vec()],
            Some(Object::Array(a)) => a
                .iter()
                .filter_map(|o| v.resolved(staged, o))
                .filter_map(|o| o.as_name().map(|n| n.as_bytes().to_vec()))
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
            edit_usage(v, staged, g, (category, key), state.as_name());
        }
    }
}

/// Set (`Some`) or clear (`None`) one `/Usage` category's state entry
/// (Table 102). Clearing removes only the state key; a sub-dictionary or
/// `/Usage` this edit leaves empty is removed with it.
pub(crate) fn edit_usage(
    v: &Values<'_>,
    staged: &mut Staged,
    g: &mut Dict,
    (category, key): (&[u8], &[u8]),
    on_off: Option<&[u8]>,
) {
    let fresh = |on_off: &[u8]| {
        let mut d = Dict::new();
        d.insert(Name(key.to_vec()), Object::Name(Name::from(on_off)));
        d
    };
    edit_entry(g, b"Usage", |usage| {
        if !matches!(v.resolved(staged, usage), Some(Object::Dict(_))) {
            if let Some(on_off) = on_off {
                let mut u = Dict::new();
                u.insert(Name(category.to_vec()), Object::Dict(fresh(on_off)));
                *usage = Object::Dict(u);
            }
            return;
        }
        let before = usage.clone();
        value_node(v, staged, usage, |staged, u| {
            let Object::Dict(u) = u else { return };
            edit_entry(u, category, |sub| {
                if !matches!(v.resolved(staged, sub), Some(Object::Dict(_))) {
                    if let Some(on_off) = on_off {
                        *sub = Object::Dict(fresh(on_off));
                    }
                    return;
                }
                let before = sub.clone();
                value_node(v, staged, sub, |staged, s| {
                    let Object::Dict(s) = s else { return };
                    let current = s.get(key).and_then(|o| v.resolved(staged, o));
                    match on_off {
                        Some(on_off) => {
                            let want = Object::Name(Name::from(on_off));
                            if current.as_ref() != Some(&want) {
                                s.insert(Name(key.to_vec()), want);
                            }
                        }
                        None => {
                            s.remove(key);
                        }
                    }
                });
                if *sub != before && matches!(sub, Object::Dict(s) if s.is_empty()) {
                    *sub = Object::Null;
                }
            });
        });
        if *usage != before && matches!(usage, Object::Dict(u) if u.is_empty()) {
            *usage = Object::Null;
        }
    });
}

/// Body of `LayersMut::add_layer`.
///
/// # Errors
///
/// As that verb.
pub fn add_layer<H: SessionHost + ?Sized>(
    host: &mut H,
    name: &str,
    edit: &LayerEdit,
) -> Result<ObjId, LayerEditError> {
    layer_guard(host.core())?;
    if name.is_empty() {
        return Err(LayerEditError::EmptyLayerName);
    }
    let mut rest = edit.clone();
    rest.name = None;
    if rest.visible_by_default.is_none() {
        rest.visible_by_default = Some(true);
    }
    let catalog_id = root_catalog(host.core())?;
    check_layer_edit(host.core(), catalog_id, None, &rest, true)?;
    let core = host.core_mut();
    let layer = ObjId::new(
        core.alloc_number()
            .ok_or(LayerEditError::ObjectNumbersExhausted)?,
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
    stage_layer_edit(core, catalog_id, layer, &rest, &mut staged);
    commit_staged(host, CommandKind::AddLayer { layer }, staged);
    Ok(layer)
}

/// Append `layer` to `/OCProperties /OCGs` and to the root of `/D /Order`
/// (Table 100, Table 101), reaching each through reference chains and
/// copying a shared array first. An entry that is absent, or leads to no
/// array or dictionary, is replaced by a direct value rather than written
/// through. An absent `/Order` presents no groups (Table 101: its default in
/// `/D` is the empty array), so it becomes `[layer]` and no earlier group is
/// added to it.
fn register_layer(core: &SessionCore, catalog_id: ObjId, layer: ObjId, staged: &mut Staged) {
    let v = Values::new(core);
    let load = |id: ObjId| v.load(id);
    let me = Object::Reference(layer);
    let dict_at =
        |staged: &mut Staged, slot: &mut Object, f: &mut dyn FnMut(&mut Staged, &mut Dict)| {
            if !matches!(v.resolved(staged, slot), Some(Object::Dict(_))) {
                *slot = Object::Dict(Dict::new());
            }
            value_node(&v, staged, slot, |staged, o| {
                if let Object::Dict(o) = o {
                    f(staged, o);
                }
            });
        };
    let mut catalog = Object::Reference(catalog_id);
    layer_node(&load, staged, &mut catalog, |staged, c| {
        let Object::Dict(c) = c else { return };
        edit_entry(c, b"OCProperties", |ocp| {
            dict_at(staged, ocp, &mut |staged, o| {
                edit_entry(o, b"OCGs", |a| set_membership(&v, staged, a, &me, true));
                edit_entry(o, b"D", |d| {
                    dict_at(staged, d, &mut |staged, d| {
                        edit_entry(d, b"Order", |a| set_membership(&v, staged, a, &me, true));
                    });
                });
            });
        });
    });
}
