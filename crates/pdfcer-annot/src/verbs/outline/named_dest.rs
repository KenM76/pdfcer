//! Adding a named destination to the catalog's `/Dests` name tree.

use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_session::apply;
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::encryption_forbids;

use super::error::not_a_dictionary;
use super::{OutlineEditError, OutlineHost, check_certification, explicit_destination};
use crate::outline::Destination;
use crate::verbs::AnnotEditError;

/// The existing `/Dests` tree's `(key, value)` pairs, or none when the
/// catalog has no tree.
///
/// # Errors
///
/// [`OutlineEditError::NameTreeUnsupported`] when the node is not a
/// dictionary or has `/Kids`: a multi-node tree is read but never
/// restructured, since a wrong `/Limits` fix-up makes lookups silently miss.
fn leaf_entries<H: OutlineHost>(
    host: &H,
    existing: Option<&Object>,
) -> Result<Vec<(Vec<u8>, Object)>, OutlineEditError> {
    let mut entries = Vec::new();
    let Some(obj) = existing else {
        return Ok(entries);
    };
    let core = host.core();
    let node = core
        .deref_dict(Some(obj))
        .ok_or(OutlineEditError::NameTreeUnsupported)?;
    if node.contains_key(b"Kids") {
        return Err(OutlineEditError::NameTreeUnsupported);
    }
    if let Some(Object::Array(arr)) = core.deref(node.get(b"Names")) {
        // Pairs per §7.9.6; a trailing orphan key is dropped, as the digest
        // (`NT-N2`) recommends.
        for pair in arr.as_chunks::<2>().0 {
            if let [Object::String(k), value] = pair {
                entries.push((k.clone(), value.clone()));
            }
        }
    }
    Ok(entries)
}

/// Workspace-internal body of `LinksMut::add_named_destination`: define
/// `name` as `destination` in the `/Names` `/Dests` name tree (§12.3.2.3,
/// §7.9.6), creating the tree if absent. One undo entry.
///
/// Keys are bytes: §7.9.6 imposes no encoding on them, so a caller passes a
/// key through untouched. Only the name tree is written (the PDF 1.1 `/Dests`
/// dictionary is deprecated); a collision is checked against both namespaces
/// through [`OutlineHost::named_destination_object`]. The tree is a single
/// root node carrying `Names` only, re-sorted by byte order on every insert
/// (§7.9.6), and an indirect node stays indirect.
///
/// # Errors
///
/// As that verb: encryption and certification, an empty key, an unsupported
/// destination, a taken name, a catalog that is not a dictionary and a
/// multi-node tree.
pub fn add_named_destination<H: OutlineHost>(
    host: &mut H,
    name: &[u8],
    destination: &Destination,
) -> Result<(), OutlineEditError> {
    if encryption_forbids(&host.core().base, &[PermissionBit::ModifyContents]) {
        return Err(AnnotEditError::DocumentEncrypted.into());
    }
    check_certification(host.core())?;
    if name.is_empty() {
        return Err(OutlineEditError::FieldNameEmpty);
    }
    // Resolve and refuse before allocating, so a refusal leaves the session
    // untouched.
    let array = explicit_destination(host.core(), destination)?;
    if host.named_destination_object(name).is_some() {
        return Err(OutlineEditError::NamedDestinationTaken {
            name: String::from_utf8_lossy(name).into_owned(),
        });
    }
    let core = host.core();
    let catalog_id = core
        .catalog_id()
        .ok_or_else(|| not_a_dictionary(ObjId::new(0, 0), "Root"))?;
    let Some(Object::Dict(catalog)) = core.value(catalog_id).cloned() else {
        return Err(not_a_dictionary(catalog_id, "Root"));
    };
    let names_dict = core.deref_dict(catalog.get(b"Names")).unwrap_or_default();
    let existing = names_dict.get(b"Dests").cloned();
    let mut entries = leaf_entries(host, existing.as_ref())?;
    entries.push((name.to_vec(), Object::Array(array)));
    // `[u8]`'s own Ord is §7.9.6's rule, so no comparator can drift from it.
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let mut flat = Vec::with_capacity(entries.len().saturating_mul(2));
    for (key, value) in entries {
        flat.push(Object::String(key));
        flat.push(value);
    }
    let mut tree_node = Dict::new();
    tree_node.insert(Name::from(b"Names"), Object::Array(flat));

    // Written back the way it was found: an indirect node stays indirect,
    // an inline one stays inline (ARCHITECTURE §5).
    let mut objects = Vec::new();
    let mut new_names = names_dict;
    if let Some(Object::Reference(node_id)) = existing {
        objects.push(ObjectWrite {
            id: node_id,
            before: core.state.get(&node_id).cloned(),
            after: Some(Object::Dict(tree_node)),
        });
    } else {
        new_names.insert(Name::from(b"Dests"), Object::Dict(tree_node));
    }
    let mut new_catalog = catalog;
    new_catalog.insert(Name::from(b"Names"), Object::Dict(new_names));
    objects.push(ObjectWrite {
        id: catalog_id,
        before: core.state.get(&catalog_id).cloned(),
        after: Some(Object::Dict(new_catalog)),
    });
    apply::commit(
        host,
        Command {
            kind: CommandKind::AddNamedDestination,
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );
    Ok(())
}
