//! Embedding a file as a document-level attachment.

use pdfcer_model::object::{ObjId, Object};
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

use super::outcome::{AttachOutcome, replaced_row};
use super::release::{self, Removing};
use super::tree::{AttachmentTree, TreeEntry};
use super::{AttachEditError, creation_catalog};
use crate::embed::embedded_file_objects;
use crate::{Attachment, list_attachments};

/// Workspace-internal body of `AttachmentsMut::attach_file_reporting`: write
/// the embedded file stream, its file specification and the patched
/// `/EmbeddedFiles` name tree as ONE command, which also releases the
/// attachment showing the same name. The caller has already validated
/// `modified`.
///
/// # Errors
///
/// As that verb.
pub fn attach_file_with<H: SessionHost + ?Sized>(
    host: &mut H,
    name: &str,
    bytes: &[u8],
    meta: (Option<&str>, Option<&str>),
) -> Result<AttachOutcome, AttachEditError> {
    let core = host.core_mut();
    let catalog = creation_catalog(core)?;
    super::key_refusal::check_new_attachment(core)?;

    // Read the existing tree FIRST, so a refusal happens before any object
    // number is allocated.
    let mut tree = AttachmentTree::read(core, &catalog.1)?;
    let (replaced, victim) = take_replaced(core, &mut tree, name).unzip();
    let tree_key = new_key(&tree, victim.as_ref(), name);

    let file_id = new_object(core)?;
    let spec_id = new_object(core)?;
    let (file_stream, spec) = embedded_file_objects(core, name, bytes, meta, file_id);
    tree.insert(TreeEntry::new(tree_key.clone(), Object::Reference(spec_id)));
    let written = [(file_id, file_stream), (spec_id, Object::Dict(spec))]
        .into_iter()
        .map(|(id, value)| ObjectWrite {
            id,
            before: None,
            after: Some(value),
        })
        .collect();
    let edit = release::stage(
        core,
        catalog,
        tree,
        victim.as_ref().map(|entry| &entry.value),
        written,
        Removing::FromList,
    );

    apply::commit(
        host,
        Command {
            kind: CommandKind::AttachFile,
            objects: edit.objects,
            removals: edit.removals,
            trailer: None,
        },
    );
    Ok(AttachOutcome {
        spec_id,
        tree_key,
        replaced,
        replaced_still_in_document: edit.still_in_document,
    })
}

/// An unused object number.
fn new_object(core: &mut SessionCore) -> Result<ObjId, AttachEditError> {
    core.alloc_number()
        .map(|number| ObjId::new(number, 0))
        .ok_or(AttachEditError::ObjectNumbersExhausted)
}

/// Take the entry a file named `name` replaces out of `tree`, with its row
/// in the listing.
fn take_replaced(
    core: &SessionCore,
    tree: &mut AttachmentTree,
    name: &str,
) -> Option<(Attachment, TreeEntry)> {
    let listed = list_attachments(core);
    let (row, attachment) = replaced_row(&listed, name)?;
    // The listing and `entries` walk the same single node, so the listed
    // entries pair up with the rows in order. The key alone would not do:
    // two entries may carry it.
    let (at, _) = tree
        .entries
        .iter()
        .enumerate()
        .filter(|(_, entry)| entry.is_listed(core))
        .nth(row)?;
    Some((attachment.clone(), tree.entries.remove(at)))
}

/// The key a file named `name` is filed under: the replaced entry's, so that
/// a link by key opens the new file, or else the name, or the name with the
/// first free number. `tree` no longer holds the replaced entry; a key
/// another entry has is never used.
fn new_key(tree: &AttachmentTree, replaced: Option<&TreeEntry>, name: &str) -> Vec<u8> {
    replaced
        .and_then(|entry| entry.key.clone())
        .into_iter()
        .chain(std::iter::once(name.as_bytes().to_vec()))
        .chain((2_u32..).map(|n| format!("{name} ({n})").into_bytes()))
        .find(|key| !tree.has_key(key))
        .unwrap_or_default()
}
