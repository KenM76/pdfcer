//! Taking a file off the attachment list: freeing what only the list used,
//! keeping what the document still uses.

use std::collections::{BTreeMap, HashSet};

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, ObjId, Object};
use pdfcer_session::history::{ObjectWrite, Removal};
use pdfcer_session::pending::PendingGraph;
use pdfcer_session::session::SessionCore;

use super::outcome::StillInDocument;
use super::still_used::InUse;
use super::tree::AttachmentTree;
use super::{AttachEditError, associated};
use crate::list_attachments;

/// The `/EF` keys (ISO 32000-1 §7.11.3, Table 44), each an embedded file
/// stream.
const EF_KEYS: [&[u8]; 5] = [b"F", b"UF", b"DOS", b"Mac", b"Unix"];

/// How much of a file leaves with its name-tree entry.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Removing {
    /// The file specification and streams go only when nothing uses them.
    FromList,
    /// They go whatever uses them: removing hidden information.
    FromDocument,
}

/// The writes of an attachment edit, ready to commit as one command.
pub(super) struct Edit {
    pub(super) objects: Vec<ObjectWrite>,
    pub(super) removals: Vec<Removal>,
    pub(super) still_in_document: Option<StillInDocument>,
}

/// The objects one attachment consists of, each once.
struct FileObjects {
    spec: Option<ObjId>,
    /// The `/EF` streams: the file itself.
    streams: Vec<ObjId>,
    /// The `/RF` related files' streams (ISO 32000-1 §7.11.4.2).
    related: Vec<ObjId>,
}

/// Write `tree` back into the catalog with the file `victim` (a name-tree
/// value already taken out of `tree`) released. `objects` are the edit's
/// other writes; everything in them counts as a use.
pub(super) fn stage(
    core: &SessionCore,
    (catalog_id, before): (ObjId, Dict),
    tree: AttachmentTree,
    victim: Option<&Object>,
    mut objects: Vec<ObjectWrite>,
    removing: Removing,
) -> Edit {
    let mut catalog = before.clone();
    let associated_spec = victim
        .filter(|v| {
            removing == Removing::FromDocument || tree.entries.iter().all(|e| e.value != **v)
        })
        .and_then(Object::as_reference);
    objects.extend(tree.write(core, &mut catalog));
    let emptied = associated_spec.and_then(|spec| {
        dissociate(
            core,
            (catalog_id, &mut catalog),
            spec,
            &mut objects,
            removing,
        )
    });
    if catalog != before {
        objects.push(core.dict_write(catalog_id, catalog));
    }
    let Some(victim) = victim else {
        return Edit {
            objects,
            removals: Vec::new(),
            still_in_document: None,
        };
    };

    let file = file_objects(core, victim);
    let pending = values(&objects);
    let in_use = InUse::after(core, &pending);
    let kept = |id: &ObjId| removing == Removing::FromList && in_use.holds(*id);
    let own = || file.spec.iter().chain(&file.streams);
    let freed: Vec<ObjId> = own()
        .filter(|id| !kept(id))
        .chain(file.related.iter().filter(|id| !in_use.holds(**id)))
        .chain(&emptied)
        .copied()
        .collect();
    let still_in_document = own().any(kept).then(|| {
        let graph = PendingGraph {
            core,
            scratch: &pending,
            removed: &freed.iter().copied().collect(),
        };
        StillInDocument::locate(&list_attachments(&graph), file.spec, &file.streams)
    });
    Edit {
        removals: removals(core, freed),
        objects,
        still_in_document,
    }
}

/// Take the file specification `spec` out of the catalog's `/AF` array, the
/// association with the document as a whole, which the attachment list entry
/// was too. Returns an array object left empty, to free.
fn dissociate(
    core: &SessionCore,
    (catalog_id, catalog): (ObjId, &mut Dict),
    spec: ObjId,
    objects: &mut Vec<ObjectWrite>,
    removing: Removing,
) -> Option<ObjId> {
    let shared = |array: ObjId, catalog: &Dict| {
        if removing == Removing::FromDocument {
            return false;
        }
        let mut pending = values(objects);
        pending.insert(catalog_id, Object::Dict(catalog.clone()));
        InUse::after(core, &pending).holds(array)
    };
    let (write, emptied) = associated::unlist(core, catalog, spec, shared);
    objects.extend(write);
    emptied
}

/// Refuse a name-tree value that is part of the page tree: it is no file
/// specification (ISO 32000-1 §7.11.3), and detaching it would report
/// success for a file that was never there.
pub(super) fn refuse_page_tree(core: &SessionCore, victim: &Object) -> Result<(), AttachEditError> {
    if let Object::Reference(spec) = victim
        && let Some(id) = core.first_in_page_tree(&[*spec])?
    {
        return Err(AttachEditError::FieldObjectIsInPageTree {
            name: "the embedded file".to_owned(),
            object: id.num,
        });
    }
    Ok(())
}

/// The values `objects` leaves behind, by object.
fn values(objects: &[ObjectWrite]) -> BTreeMap<ObjId, Object> {
    objects
        .iter()
        .filter_map(|write| Some((write.id, write.after.clone()?)))
        .collect()
}

/// A removal for each of `freed` the document has.
fn removals(core: &SessionCore, freed: Vec<ObjId>) -> Vec<Removal> {
    freed
        .into_iter()
        .filter(|id| core.base.get(*id).is_some() || core.state.contains_key(id))
        .map(|id| Removal {
            id,
            was_deleted: core.deleted.contains(&id),
            is_deleted: true,
        })
        .collect()
}

/// The objects of the file the name-tree value `victim` names, whether the
/// specification is an object of its own or written in the tree. Anything
/// under `/EF` or `/RF` that is not a stream is not this file's to free.
fn file_objects(core: &SessionCore, victim: &Object) -> FileObjects {
    let mut file = FileObjects {
        spec: victim.as_reference(),
        streams: Vec::new(),
        related: Vec::new(),
    };
    let Some(spec) = ObjectGraph::resolve(core, victim).as_dict() else {
        return file;
    };
    let part = |key: &[u8]| ObjectGraph::resolve(core, spec.get(key)?).as_dict();
    let (embedded, related) = (part(b"EF"), part(b"RF"));
    let mut seen: HashSet<ObjId> = file.spec.into_iter().collect();
    let mut stream = |value: &Object| {
        value
            .as_reference()
            .filter(|id| core.resolves_to_stream(*id) && seen.insert(*id))
    };
    for value in EF_KEYS.iter().filter_map(|key| embedded?.get(key)) {
        file.streams.extend(stream(value));
    }
    for value in EF_KEYS.iter().filter_map(|key| related?.get(key)) {
        if let Object::Array(pairs) = ObjectGraph::resolve(core, value) {
            file.related.extend(pairs.iter().filter_map(&mut stream));
        }
    }
    file
}
