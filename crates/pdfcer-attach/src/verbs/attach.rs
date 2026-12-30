//! Embedding a file as a document-level attachment.

use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

use super::{AttachEditError, creation_catalog, name_tree_root, node_pairs, single_node};
use crate::embed::embedded_file_objects;

/// Workspace-internal body of `AttachmentsMut::attach_file_with`: write the
/// embedded file stream, its file specification and the patched
/// `/EmbeddedFiles` name tree as ONE command, returning the filespec's id.
/// The caller has already validated `modified`.
///
/// # Errors
///
/// As that verb.
pub fn attach_file_with<H: SessionHost + ?Sized>(
    host: &mut H,
    name: &str,
    bytes: &[u8],
    meta: (Option<&str>, Option<&str>),
) -> Result<ObjId, AttachEditError> {
    let core = host.core_mut();
    let (catalog_id, catalog) = creation_catalog(core)?;
    super::key_refusal::check_new_attachment(core)?;

    // Resolve the existing tree FIRST, so a refusal happens before any
    // object number is allocated.
    let names_dict = core.deref_dict(catalog.get(b"Names")).unwrap_or_default();
    let existing_tree = names_dict.get(b"EmbeddedFiles").cloned();
    let entries = match &existing_tree {
        Some(obj) => {
            let node = single_node(core, obj)?;
            node_pairs(core, &node).unwrap_or_default()
        }
        None => Vec::new(),
    };

    let file_id = ObjId::new(
        core.alloc_number()
            .ok_or(AttachEditError::ObjectNumbersExhausted)?,
        0,
    );
    let spec_id = ObjId::new(
        core.alloc_number()
            .ok_or(AttachEditError::ObjectNumbersExhausted)?,
        0,
    );

    let (file_stream, spec) = embedded_file_objects(core, name, bytes, meta, file_id);
    let tree_node = name_tree_root(
        entries,
        name.as_bytes().to_vec(),
        Object::Reference(spec_id),
    );

    let mut objects = vec![
        ObjectWrite {
            id: file_id,
            before: None,
            after: Some(file_stream),
        },
        ObjectWrite {
            id: spec_id,
            before: None,
            after: Some(Object::Dict(spec)),
        },
    ];

    objects.extend(tree_writes(
        core,
        existing_tree,
        (catalog_id, catalog),
        names_dict,
        tree_node,
    ));

    apply::commit(
        host,
        Command {
            kind: CommandKind::AttachFile,
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );
    Ok(spec_id)
}

/// The writes that put `tree_node` back where the `/EmbeddedFiles` tree was
/// found, plus the catalog patch.
fn tree_writes(
    core: &SessionCore,
    existing_tree: Option<Object>,
    (catalog_id, catalog): (ObjId, Dict),
    names_dict: Dict,
    tree_node: Dict,
) -> Vec<ObjectWrite> {
    // The tree node may be an object of its own (the usual shape) or inline
    // in /Names. Both are written back the way they were found, so this
    // never restructures a document to suit itself (rule 3).
    let mut objects = Vec::new();
    let mut new_names = names_dict.clone();
    if let Some(Object::Reference(node_id)) = existing_tree {
        objects.push(ObjectWrite {
            id: node_id,
            before: core.value(node_id).cloned(),
            after: Some(Object::Dict(tree_node)),
        });
    } else {
        new_names.insert(Name::from(b"EmbeddedFiles"), Object::Dict(tree_node));
    }
    let mut new_catalog = catalog.clone();
    new_catalog.insert(Name::from(b"Names"), Object::Dict(new_names));
    objects.push(ObjectWrite {
        id: catalog_id,
        before: Some(Object::Dict(catalog)),
        after: Some(Object::Dict(new_catalog)),
    });
    objects
}
