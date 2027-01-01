//! The refusals for layer data an edit cannot write over without losing what
//! a reader takes from it, checked before anything is staged and over exactly
//! the entries the edit writes.
//!
//! The reader takes a dictionary from a stream where the optional content
//! structures call for a dictionary (`/OCProperties`, `/D`, a `/Configs`
//! entry, a usage application, `/Usage` and its categories; ISO 32000-1
//! §8.11.2.1 Table 98 and §8.11.4 Tables 100–103). The edits write
//! dictionaries, so replacing such a stream would drop every other entry it
//! holds. A reference chain of [`MAX_HOPS`](super::layer_chain::MAX_HOPS)
//! or more references is not followed by the reader, but a value may be at
//! its end, so it is not replaced either. Null, a reference to a missing object (§7.3.10), a cycle
//! and a value of a type the reader takes nothing from stay writable: the
//! edit creates a value there, as before.

use std::collections::BTreeMap;

use pdfcer_model::object::{Dict, ObjId, Object};
use pdfcer_session::session::SessionCore;

use super::LayerEditError;
use super::layer_chain::{Chain, chain};

const STREAM: &str = "it is a stream, whose dictionary is where the layer data is read from";
const TOO_LONG: &str = "it is reached through a reference chain longer than pdfcer follows";

fn refused(entry: &'static str, reason: &'static str) -> LayerEditError {
    LayerEditError::LayerDataNotEditable { entry, reason }
}

/// The value `slot` leads to; `None` when absent, an error when the chain is
/// too long to follow.
fn value_at(
    core: &SessionCore,
    slot: Option<&Object>,
    entry: &'static str,
) -> Result<Option<Object>, LayerEditError> {
    let Some(slot) = slot else { return Ok(None) };
    let load = |id: ObjId| core.value(id).cloned();
    match chain(&load, &BTreeMap::new(), slot) {
        Chain::Direct => Ok(Some(slot.clone())),
        Chain::Indirect(ids) => Ok(ids.last().and_then(|id| load(*id))),
        Chain::Absent => Ok(None),
        Chain::TooLong => Err(refused(entry, TOO_LONG)),
    }
}

/// The dictionary at a slot an edit writes a dictionary into; `None` when the
/// edit may create one there.
pub(crate) fn dict_slot(
    core: &SessionCore,
    slot: Option<&Object>,
    entry: &'static str,
) -> Result<Option<Dict>, LayerEditError> {
    match value_at(core, slot, entry)? {
        Some(Object::Dict(d)) => Ok(Some(d)),
        Some(Object::Stream(_)) => Err(refused(entry, STREAM)),
        _ => Ok(None),
    }
}

/// The array at a slot an edit writes an array into; `None` when the edit may
/// create one there.
pub(crate) fn array_slot(
    core: &SessionCore,
    slot: Option<&Object>,
    entry: &'static str,
) -> Result<Option<Vec<Object>>, LayerEditError> {
    Ok(match value_at(core, slot, entry)? {
        Some(Object::Array(a)) => Some(a),
        _ => None,
    })
}

/// The `/D` entries an edit writes, with the name a refusal gives each.
pub(crate) const D_ON: (&[u8], &str) = (b"ON", "/OCProperties /D /ON");
pub(crate) const D_OFF: (&[u8], &str) = (b"OFF", "/OCProperties /D /OFF");
pub(crate) const D_LOCKED: (&[u8], &str) = (b"Locked", "/OCProperties /D /Locked");
pub(crate) const D_ORDER: (&[u8], &str) = (b"Order", "/OCProperties /D /Order");
pub(crate) const D_AS: (&[u8], &str) = (b"AS", "/OCProperties /D /AS");
const D_RBGROUPS: (&[u8], &str) = (b"RBGroups", "/OCProperties /D /RBGroups");
/// Every configuration array a layer delete edits.
pub(crate) const D_ALL: [(&[u8], &str); 6] = [D_ON, D_OFF, D_LOCKED, D_ORDER, D_RBGROUPS, D_AS];

/// Which parts of the catalog's optional content an edit writes.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct CatalogWrites<'a> {
    /// `/OCProperties /OCGs`.
    pub ocgs: bool,
    /// The `/D` arrays, by key and refusal name.
    pub d: &'a [(&'static [u8], &'static str)],
    /// Every `/Configs` entry and all its arrays.
    pub configs: bool,
}

/// Refuse before staging when an entry `writes` names cannot be written; the
/// `/OCProperties` dictionary when present. The catalog itself must be a
/// dictionary (`NotADictionary` otherwise), since `/OCProperties` hangs there.
pub(crate) fn check_catalog(
    core: &SessionCore,
    catalog_id: ObjId,
    writes: CatalogWrites<'_>,
) -> Result<Option<Dict>, LayerEditError> {
    let catalog = dict_slot(core, Some(&Object::Reference(catalog_id)), "/Root")?.ok_or(
        LayerEditError::NotADictionary {
            id: catalog_id,
            key: "OCProperties",
        },
    )?;
    let Some(ocp) = dict_slot(core, catalog.get(b"OCProperties"), "/OCProperties")? else {
        return Ok(None);
    };
    if writes.ocgs {
        array_slot(core, ocp.get(b"OCGs"), "/OCProperties /OCGs")?;
    }
    if let Some(d) = dict_slot(core, ocp.get(b"D"), "/OCProperties /D")? {
        check_config(core, &d, writes.d, None)?;
    }
    if writes.configs
        && let Some(configs) = array_slot(core, ocp.get(b"Configs"), "/OCProperties /Configs")?
    {
        for config in &configs {
            let entry = "/OCProperties /Configs";
            if let Some(c) = dict_slot(core, Some(config), entry)? {
                check_config(core, &c, &D_ALL, Some(entry))?;
            }
        }
    }
    Ok(Some(ocp))
}

/// The arrays of configuration `d` named by `keys`; under `/AS`, each usage
/// application and its `/OCGs`; under `/RBGroups`, each inner array. `name`
/// replaces each entry's own refusal name (an alternate configuration).
fn check_config(
    core: &SessionCore,
    d: &Dict,
    keys: &[(&'static [u8], &'static str)],
    name: Option<&'static str>,
) -> Result<(), LayerEditError> {
    for &(key, own) in keys {
        let entry = name.unwrap_or(own);
        let Some(items) = array_slot(core, d.get(key), entry)? else {
            continue;
        };
        if key == D_AS.0 {
            for app in &items {
                if let Some(app) = dict_slot(core, Some(app), entry)? {
                    array_slot(core, app.get(b"OCGs"), entry)?;
                }
            }
        } else if key == D_RBGROUPS.0 {
            for inner in &items {
                array_slot(core, Some(inner), entry)?;
            }
        }
    }
    Ok(())
}

/// Refuse before staging when the group's `/Usage`, or a category `categories`
/// names, cannot be written (§8.11.2.1 Table 98, §8.11.4.4 Table 102).
pub(crate) fn check_usage(
    core: &SessionCore,
    group: &Dict,
    categories: &[(&'static [u8], &'static str)],
) -> Result<(), LayerEditError> {
    if categories.is_empty() {
        return Ok(());
    }
    if let Some(usage) = dict_slot(core, group.get(b"Usage"), "/Usage")? {
        for &(category, entry) in categories {
            dict_slot(core, usage.get(category), entry)?;
        }
    }
    Ok(())
}
