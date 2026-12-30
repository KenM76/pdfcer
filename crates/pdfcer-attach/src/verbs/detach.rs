//! Removing a document-level attachment.

use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::object::{Name, ObjId, Object};
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, ObjectWrite, Removal};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

use super::{
    AttachEditError, AttachmentKeyRefusal, NameTreeEntry, catalog_dict, check_certification,
    check_encryption, names_node, node_pairs, single_node,
};

/// Workspace-internal body of `AttachmentsMut::detach_file`: free the
/// name-tree entry, the file specification and the embedded file stream as
/// ONE command.
///
/// # Errors
///
/// As that verb.
pub fn detach_file<H: SessionHost + ?Sized>(
    host: &mut H,
    key: &[u8],
) -> Result<(), AttachEditError> {
    let core = host.core();
    check_encryption(core, PermissionBit::Annotate)?;
    check_certification(core)?;

    let (catalog_id, catalog) = catalog_dict(core)?;
    let names_dict = core.deref_dict(catalog.get(b"Names")).unwrap_or_default();
    let tree_obj = names_dict
        .get(b"EmbeddedFiles")
        .cloned()
        .ok_or(AttachEditError::AttachmentNotFound)?;
    let node = single_node(core, &tree_obj)?;
    let entries = node_pairs(core, &node).ok_or(AttachEditError::AttachmentNotFound)?;

    let (victim, kept) = take_sole(entries, key)?;

    let doomed = match victim {
        Object::Reference(spec_id) => doomed_objects(core, spec_id)?,
        _ => Vec::new(),
    };

    let new_node = names_node(kept, node);
    let mut objects = Vec::new();
    if let Object::Reference(node_id) = tree_obj {
        objects.push(ObjectWrite {
            id: node_id,
            before: core.value(node_id).cloned(),
            after: Some(Object::Dict(new_node)),
        });
    } else {
        let mut new_names = names_dict;
        new_names.insert(Name::from(b"EmbeddedFiles"), Object::Dict(new_node));
        let mut new_catalog = catalog.clone();
        new_catalog.insert(Name::from(b"Names"), Object::Dict(new_names));
        objects.push(ObjectWrite {
            id: catalog_id,
            before: Some(Object::Dict(catalog)),
            after: Some(Object::Dict(new_catalog)),
        });
    }

    let removals: Vec<Removal> = doomed
        .into_iter()
        .filter(|id| core.base.get(*id).is_some() || core.state.contains_key(id))
        .map(|id| Removal {
            id,
            was_deleted: core.deleted.contains(&id),
            is_deleted: true,
        })
        .collect();

    apply::commit(
        host,
        Command {
            kind: CommandKind::DetachFile,
            objects,
            removals,
            trailer: None,
        },
    );
    Ok(())
}

/// Split `entries` into the value filed under `key` and every other pair.
/// A key carried by two entries is refused before anything is staged:
/// dropping both would lose a file, and ISO 32000-1 §7.9.6 gives no rule
/// for which of them the key names.
fn take_sole(
    entries: Vec<NameTreeEntry>,
    key: &[u8],
) -> Result<(Object, Vec<NameTreeEntry>), AttachEditError> {
    let mut victim: Option<Object> = None;
    let mut kept = Vec::with_capacity(entries.len());
    for (k, value) in entries {
        if k.as_slice() != key {
            kept.push((k, value));
        } else if victim.replace(value).is_some() {
            return Err(AttachEditError::AttachmentKey(
                AttachmentKeyRefusal::SharedTreeKey,
            ));
        }
    }
    let victim = victim.ok_or(AttachEditError::AttachmentNotFound)?;
    Ok((victim, kept))
}

/// The file specification and its embedded streams: the objects freed along
/// with the name-tree entry. Only objects that actually resolve are freed: a
/// dangling reference is a malformed document pdfcer reports rather than
/// repairs.
fn doomed_objects(core: &SessionCore, spec_id: ObjId) -> Result<Vec<ObjId>, AttachEditError> {
    let mut doomed: Vec<ObjId> = Vec::new();
    // The name-tree value must be a file specification (§7.11.3). Refused
    // rather than filtered, because this id IS the target and detaching
    // nothing would report success for a no-op.
    if let Some(id) = core.first_in_page_tree(&[spec_id])? {
        return Err(AttachEditError::FieldObjectIsInPageTree {
            name: "the embedded file".to_owned(),
            object: id.num,
        });
    }
    doomed.push(spec_id);
    if let Some(spec) = core.deref_dict(Some(&Object::Reference(spec_id)))
        && let Some(ef) = core.deref_dict(spec.get(b"EF"))
    {
        // /F and /UF routinely point at the SAME stream, so dedup before
        // freeing: one object must not get two removal entries.
        for k in [&b"F"[..], &b"UF"[..]] {
            if let Some(Object::Reference(id)) = ef.get(k)
                && !doomed.contains(id)
                // §7.11.4 Table 45 defines `/EF` `/F` and `/UF` as embedded
                // file STREAMS. Anything else is not this attachment's to
                // free: COLLATERAL, so filtered rather than refused, so a
                // malformed `/EF` cannot make the attachment permanently
                // undetachable.
                && core.resolves_to_stream(*id)
            {
                doomed.push(*id);
            }
        }
    }
    Ok(doomed)
}
