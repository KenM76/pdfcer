//! The document-level structures a merge carries from the source: optional
//! content, named destinations and the outline's arrivals.

use std::collections::{BTreeMap, BTreeSet};

use pdfcer_attach::verbs::layer_order::{dict_mut, layer_node};
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::view::DocumentView;
use pdfcer_session::session::SessionCore;

use super::PageEditError;
use super::import::{PageImportHost, import_object, import_value};
use crate::references::DestinationResolver;

/// The optional-content half of a merge: groups registered and
/// configurations dropped.
#[derive(Debug, Default)]
pub struct OcMerge {
    /// Source groups now registered in the target's `/OCGs`.
    pub layers: usize,
    /// Source `/Configs` entries not carried.
    pub configs_dropped: usize,
}

/// The named-destination half of a merge.
///
/// `renames` is the map the outline carry must be given: a source bookmark
/// may name a key that had to be suffixed here.
#[derive(Debug, Default)]
pub struct DestMerge {
    /// Destinations that arrived.
    pub carried: usize,
    /// Of those, how many were suffixed to avoid a collision.
    pub renamed: usize,
    /// Old key to new key; empty means the outline needs no rewrite.
    pub renames: BTreeMap<Vec<u8>, Vec<u8>>,
}

/// How many outline items a single merge walks while rewriting
/// destinations; a cap because §12.3.3 forbids no `/First`/`/Next` cycle
/// (`ARCHITECTURE.md` §10).
const MAX_MERGED_OUTLINE_ITEMS: usize = 100_000;

/// A destination key not already in `taken`, derived from `base`.
///
/// Bytes, not text: §7.9.6 imposes no encoding on name-tree keys, so the
/// suffix is appended to the raw bytes.
pub fn unique_dest_key(base: &[u8], taken: &BTreeSet<Vec<u8>>) -> Vec<u8> {
    for n in 2..10_000u32 {
        let mut candidate = base.to_vec();
        candidate.extend_from_slice(format!("_{n}").as_bytes());
        if !taken.contains(&candidate) {
            return candidate;
        }
    }
    let mut candidate = base.to_vec();
    candidate.extend_from_slice(format!("_{}", taken.len()).as_bytes());
    candidate
}

fn oc_items(sg: &dyn ObjectGraph, value: Option<&Object>) -> Vec<Object> {
    value
        .and_then(|o| sg.resolve(o).as_array())
        .map(<[Object]>::to_vec)
        .unwrap_or_default()
}

fn oc_refs(sg: &dyn ObjectGraph, value: Option<&Object>) -> Vec<ObjId> {
    oc_items(sg, value)
        .iter()
        .filter_map(|o| match o {
            Object::Reference(r) => Some(*r),
            _ => None,
        })
        .collect()
}

/// The source's groups and `/D` entries, imported and ready to append.
struct OcFold {
    groups: Vec<Object>,
    on: Vec<Object>,
    off: Vec<Object>,
    carried: Vec<(&'static [u8], Vec<Object>)>,
}

/// Carry the source's optional content (§8.11.4, Tables 100 and 101).
///
/// Every source group is registered in the target's `/OCGs` through the page
/// mapping, so a group the pages already reference is not copied twice. With
/// no `/OCProperties` in the target, the source's is carried whole.
/// Otherwise the source's `/D` is folded into the target's: each group keeps
/// its initial state (`/OFF`, or `/ON` under a non-conforming `BaseState
/// /OFF`), and `/Order`, `/RBGroups`, `/Locked` and `/AS` are appended. The
/// target's `/BaseState`, `/Intent` and `/ListMode` stand; the source's
/// `/Configs` are dropped and counted.
///
/// An absent source `/Order` appends nothing: Table 101 presents no group a
/// configuration's `/Order` does not list.
///
/// # Errors
///
/// [`PageEditError::ObjectNumbersExhausted`].
pub fn merge_optional_content<H: PageImportHost + ?Sized>(
    host: &mut H,
    source: &DocumentView<'_>,
    mapping: &mut BTreeMap<ObjId, ObjId>,
    scratch: &mut BTreeMap<ObjId, Object>,
) -> Result<OcMerge, PageEditError> {
    let sg = source.graph();
    let Some(src_ocp) = sg
        .catalog_dict()
        .and_then(|c| c.get(b"OCProperties"))
        .and_then(|o| sg.resolve(o).as_dict())
        .cloned()
    else {
        return Ok(OcMerge::default());
    };
    let Some(catalog_id) = host.core().catalog_id() else {
        return Ok(OcMerge::default());
    };
    let src_groups = oc_refs(sg, src_ocp.get(b"OCGs"));
    let layers = src_groups.len();
    let configs = oc_items(sg, src_ocp.get(b"Configs")).len();

    let target = host.core().staged_dict(catalog_id, scratch);
    if !target.is_some_and(|c| c.contains_key(b"OCProperties")) {
        let whole = import_value(host, source, &Object::Dict(src_ocp), mapping, scratch)?;
        let Some(mut catalog) = host.core().staged_dict(catalog_id, scratch) else {
            return Ok(OcMerge::default());
        };
        catalog.insert(Name::from(b"OCProperties"), whole);
        scratch.insert(catalog_id, Object::Dict(catalog));
        return Ok(OcMerge {
            layers,
            configs_dropped: 0,
        });
    }

    let src_d = src_ocp
        .get(b"D")
        .and_then(|o| sg.resolve(o).as_dict())
        .cloned()
        .unwrap_or_default();
    let fold = read_oc_fold(host, source, &src_d, &src_groups, mapping, scratch)?;
    fold_oc(host.core(), catalog_id, scratch, fold);
    Ok(OcMerge {
        layers,
        configs_dropped: configs,
    })
}

/// Import the source groups and `/D` arrays, sorting groups by initial
/// state (§8.11.4.3: `BaseState` default ON, then `/ON` or `/OFF`).
fn read_oc_fold<H: PageImportHost + ?Sized>(
    host: &mut H,
    source: &DocumentView<'_>,
    src_d: &Dict,
    src_groups: &[ObjId],
    mapping: &mut BTreeMap<ObjId, ObjId>,
    scratch: &mut BTreeMap<ObjId, Object>,
) -> Result<OcFold, PageEditError> {
    let sg = source.graph();
    let base_off = src_d
        .get(b"BaseState")
        .and_then(|o| sg.resolve(o).as_name())
        .is_some_and(|n| n.as_bytes() == b"OFF");
    let src_on: BTreeSet<ObjId> = oc_refs(sg, src_d.get(b"ON")).into_iter().collect();
    let src_off: BTreeSet<ObjId> = oc_refs(sg, src_d.get(b"OFF")).into_iter().collect();
    let mut fold = OcFold {
        groups: Vec::with_capacity(src_groups.len()),
        on: Vec::new(),
        off: Vec::new(),
        carried: Vec::new(),
    };
    for g in src_groups {
        let id = Object::Reference(import_object(host, source, *g, mapping, scratch)?);
        let hidden = if base_off {
            !src_on.contains(g)
        } else {
            src_off.contains(g)
        };
        if hidden {
            fold.off.push(id.clone());
        } else {
            fold.on.push(id.clone());
        }
        fold.groups.push(id);
    }
    for key in [&b"Order"[..], b"RBGroups", b"Locked", b"AS"] {
        let mut out = Vec::new();
        for item in oc_items(sg, src_d.get(key)) {
            out.push(import_value(host, source, &item, mapping, scratch)?);
        }
        fold.carried.push((key, out));
    }
    Ok(fold)
}

/// Append the imported arrays to the target's `/OCProperties`.
fn fold_oc(
    core: &SessionCore,
    catalog_id: ObjId,
    scratch: &mut BTreeMap<ObjId, Object>,
    fold: OcFold,
) {
    let load = |id: ObjId| core.value(id).cloned();
    let append =
        |staged: &mut BTreeMap<ObjId, Object>, d: &mut Dict, key: &[u8], new: Vec<Object>| {
            if new.is_empty() {
                return;
            }
            let mut slot = d.get(key).cloned().unwrap_or(Object::Array(Vec::new()));
            layer_node(&load, staged, &mut slot, |_, a| match a {
                Object::Array(a) => a.extend(new),
                other => *other = Object::Array(new),
            });
            d.insert(Name::from(key), slot);
        };
    let OcFold {
        groups,
        on,
        off,
        carried,
    } = fold;
    let mut catalog = Object::Reference(catalog_id);
    layer_node(&load, scratch, &mut catalog, |staged, c| {
        let Some(c) = dict_mut(c) else { return };
        let mut ocp = c.get(b"OCProperties").cloned().unwrap_or(Object::Null);
        layer_node(&load, staged, &mut ocp, |staged, o| {
            if !matches!(o, Object::Dict(_)) {
                *o = Object::Dict(Dict::new());
            }
            let Object::Dict(o) = o else { return };
            append(staged, o, b"OCGs", groups);
            let mut d = o.get(b"D").cloned().unwrap_or(Object::Dict(Dict::new()));
            layer_node(&load, staged, &mut d, |staged, d| {
                if !matches!(d, Object::Dict(_)) {
                    *d = Object::Dict(Dict::new());
                }
                let Object::Dict(d) = d else { return };
                let target_base_off = matches!(
                    d.get(b"BaseState"),
                    Some(Object::Name(n)) if n.as_bytes() == b"OFF"
                );
                if target_base_off {
                    append(staged, d, b"ON", on);
                } else {
                    append(staged, d, b"OFF", off);
                }
                for (key, new) in carried {
                    append(staged, d, key, new);
                }
            });
            o.insert(Name::from(b"D"), d);
        });
        c.insert(Name::from(b"OCProperties"), ocp);
    });
}

/// Carry the source's named destinations (§12.3.2.3) into the target's
/// `/Names` → `/Dests` tree, renaming collisions.
///
/// `renames` is why this runs before the outline carry: a source bookmark may
/// point at a name that was suffixed here, and rewriting it is the only thing
/// that keeps it pointing anywhere.
///
/// Collisions are renamed rather than refused or merged. Two documents can
/// each define `chapter1` for different pages; keeping one silently re-aims
/// every bookmark and link in the other. A merge is not a single deliberate
/// act an operator can be asked about, so it renames and reports.
///
/// # Errors
///
/// [`PageEditError::ObjectNumbersExhausted`],
/// [`PageEditError::NotADictionary`] for an unusable catalog.
pub fn merge_named_destinations<H: PageImportHost + ?Sized>(
    host: &mut H,
    source: &DocumentView<'_>,
    mapping: &mut BTreeMap<ObjId, ObjId>,
    scratch: &mut BTreeMap<ObjId, Object>,
) -> Result<DestMerge, PageEditError> {
    let src = DestinationResolver::new(source.graph());
    // Sorted, so a rename suffix does not depend on hash order.
    let mut src_names: Vec<(Vec<u8>, Object)> =
        src.iter().map(|(k, v)| (k.to_vec(), v.clone())).collect();
    if src_names.is_empty() {
        return Ok(DestMerge::default());
    }
    src_names.sort_by(|a, b| a.0.cmp(&b.0));

    let mut taken: BTreeSet<Vec<u8>> = DestinationResolver::new(host.core())
        .iter()
        .map(|(k, _)| k.to_vec())
        .collect();

    let mut renames: BTreeMap<Vec<u8>, Vec<u8>> = BTreeMap::new();
    let mut entries: Vec<(Vec<u8>, Object)> = Vec::new();
    let mut renamed = 0usize;
    for (key, value) in src_names {
        let imported = import_value(host, source, &value, mapping, scratch)?;
        let final_key = if taken.contains(&key) {
            let k = unique_dest_key(&key, &taken);
            renames.insert(key.clone(), k.clone());
            renamed += 1;
            k
        } else {
            key.clone()
        };
        taken.insert(final_key.clone());
        entries.push((final_key, imported));
    }
    let carried = entries.len();
    append_named_destinations(host.core(), entries, scratch)?;
    Ok(DestMerge {
        carried,
        renamed,
        renames,
    })
}

/// Append `new_entries` to the target's `/Names` → `/Dests` tree, keeping
/// §7.9.6's lexical ordering. Writes into `scratch`.
///
/// A multi-node tree in the target is flattened into the single root node
/// this writes, which Table 36 permits (a root carrying `Names` alone).
///
/// # Errors
///
/// [`PageEditError::NotADictionary`] for an unusable catalog.
pub fn append_named_destinations(
    core: &SessionCore,
    new_entries: Vec<(Vec<u8>, Object)>,
    scratch: &mut BTreeMap<ObjId, Object>,
) -> Result<(), PageEditError> {
    if new_entries.is_empty() {
        return Ok(());
    }
    let catalog_id = core.catalog_id().ok_or(PageEditError::NotADictionary {
        id: ObjId::new(0, 0),
        key: "Root",
    })?;
    let Some(catalog) = core.staged_dict(catalog_id, scratch) else {
        return Err(PageEditError::NotADictionary {
            id: catalog_id,
            key: "Root",
        });
    };
    let names_dict = core.deref_dict(catalog.get(b"Names")).unwrap_or_default();
    let existing = names_dict.get(b"Dests").cloned();

    // Read through the resolver so a multi-node tree is flattened, not refused.
    let mut entries: Vec<(Vec<u8>, Object)> = DestinationResolver::new(core)
        .iter()
        .map(|(k, v)| (k.to_vec(), v.clone()))
        .collect();
    entries.extend(new_entries);
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    entries.dedup_by(|a, b| a.0 == b.0);

    let mut flat = Vec::with_capacity(entries.len() * 2);
    for (key, value) in entries {
        flat.push(Object::String(key));
        flat.push(value);
    }
    let mut tree_node = Dict::new();
    tree_node.insert(Name::from(b"Names"), Object::Array(flat));

    let mut new_names = names_dict.clone();
    if let Some(Object::Reference(node_id)) = existing {
        scratch.insert(node_id, Object::Dict(tree_node));
    } else {
        new_names.insert(Name::from(b"Dests"), Object::Dict(tree_node));
    }
    let mut new_catalog = catalog;
    new_catalog.insert(Name::from(b"Names"), Object::Dict(new_names));
    scratch.insert(catalog_id, Object::Dict(new_catalog));
    Ok(())
}

/// Import the source outline's top-level items (§12.3.3), rewrite their
/// named destinations through `renames`, and count what arrived.
///
/// Returns the new top-level ids, ready for the caller to append to this
/// document's outline root, and the item count. The source's items arrive as
/// siblings of this document's own: a generated heading would be a bookmark
/// pdfcer invented. An explicit destination's page reference is remapped by
/// the copy; a named one is a key, rewritten here.
///
/// # Errors
///
/// [`PageEditError::ObjectNumbersExhausted`].
pub fn import_outline_items<H: PageImportHost + ?Sized>(
    host: &mut H,
    source: &DocumentView<'_>,
    renames: &BTreeMap<Vec<u8>, Vec<u8>>,
    mapping: &mut BTreeMap<ObjId, ObjId>,
    scratch: &mut BTreeMap<ObjId, Object>,
) -> Result<(Vec<ObjId>, usize), PageEditError> {
    let src_top = source_outline_top(source);
    if src_top.is_empty() {
        return Ok((Vec::new(), 0));
    }
    // The copy follows `/First`/`/Next`, so a subtree arrives with one call.
    let mut new_top: Vec<ObjId> = Vec::with_capacity(src_top.len());
    for id in &src_top {
        new_top.push(import_object(host, source, *id, mapping, scratch)?);
    }
    let carried = rewrite_outline_dests(&new_top, renames, scratch);
    Ok((new_top, carried))
}

/// The source's top-level outline chain, walked forward. Cycle-guarded:
/// nothing in §12.3.3 forbids a `/Next` cycle.
fn source_outline_top(source: &DocumentView<'_>) -> Vec<ObjId> {
    let Some(src_root) = source
        .graph()
        .catalog_dict()
        .and_then(|c| c.get(b"Outlines").cloned())
    else {
        return Vec::new();
    };
    let Object::Dict(src_root) = source.graph().resolve(&src_root).clone() else {
        return Vec::new();
    };
    let next = |item: &Dict, key: &[u8]| match item.get(key) {
        Some(Object::Reference(r)) => Some(*r),
        _ => None,
    };
    let mut top: Vec<ObjId> = Vec::new();
    let mut cursor = next(&src_root, b"First");
    let mut seen: BTreeSet<ObjId> = BTreeSet::new();
    while let Some(id) = cursor {
        if !seen.insert(id) {
            break;
        }
        let Object::Dict(item) = source.graph().resolved(id) else {
            break;
        };
        top.push(id);
        cursor = next(&item, b"Next");
    }
    top
}

/// Walk the imported subtrees, rewriting renamed named destinations, and
/// return how many items were visited (bounded by
/// [`MAX_MERGED_OUTLINE_ITEMS`]).
fn rewrite_outline_dests(
    new_top: &[ObjId],
    renames: &BTreeMap<Vec<u8>, Vec<u8>>,
    scratch: &mut BTreeMap<ObjId, Object>,
) -> usize {
    let mut carried = 0usize;
    let mut stack: Vec<ObjId> = new_top.to_vec();
    let mut visited: BTreeSet<ObjId> = BTreeSet::new();
    let mut guard = 0usize;
    while let Some(id) = stack.pop() {
        guard += 1;
        if guard > MAX_MERGED_OUTLINE_ITEMS || !visited.insert(id) {
            continue;
        }
        let Some(Object::Dict(mut item)) = scratch.get(&id).cloned() else {
            continue;
        };
        carried += 1;
        if let Some(Object::String(key)) = item.get(b"Dest").cloned()
            && let Some(new_key) = renames.get(&key)
        {
            item.insert(Name::from(b"Dest"), Object::String(new_key.clone()));
        }
        for key in [&b"First"[..], b"Next"] {
            if let Some(Object::Reference(r)) = item.get(key) {
                stack.push(*r);
            }
        }
        scratch.insert(id, Object::Dict(item));
    }
    carried
}
