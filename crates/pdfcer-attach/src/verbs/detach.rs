//! Removing a document-level attachment.

use pdfcer_model::crypto::PermissionBit;
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::Command;
use pdfcer_session::kind::CommandKind;

use super::outcome::DetachOutcome;
use super::release::{self, Removing};
use super::tree::{AttachmentTree, TreeEntry};
use super::{
    AttachEditError, AttachmentKeyRefusal, catalog_dict, check_certification, check_encryption,
};

/// Workspace-internal body of `AttachmentsMut::detach_file_reporting`: drop
/// the name-tree entry, and free the file specification and the embedded
/// file streams nothing else uses, as ONE command.
///
/// # Errors
///
/// As that verb.
pub fn detach_file<H: SessionHost + ?Sized>(
    host: &mut H,
    key: &[u8],
) -> Result<DetachOutcome, AttachEditError> {
    remove(host, key, Removing::FromList)
}

/// Workspace-internal: [`detach_file`] for removing hidden information, which
/// frees the file specification and its embedded file streams even when
/// something else in the document uses them.
///
/// # Errors
///
/// Those of [`detach_file`].
pub fn purge_attachment<H: SessionHost + ?Sized>(
    host: &mut H,
    key: &[u8],
) -> Result<(), AttachEditError> {
    remove(host, key, Removing::FromDocument).map(drop)
}

/// The body of both verbs.
fn remove<H: SessionHost + ?Sized>(
    host: &mut H,
    key: &[u8],
    removing: Removing,
) -> Result<DetachOutcome, AttachEditError> {
    let core = host.core();
    check_encryption(core, PermissionBit::Annotate)?;
    check_certification(core)?;

    let catalog = catalog_dict(core)?;
    let mut tree = AttachmentTree::read(core, &catalog.1)?;
    let victim = take_sole(&mut tree.entries, key)?.value;
    release::refuse_page_tree(core, &victim)?;
    let edit = release::stage(core, catalog, tree, Some(&victim), Vec::new(), removing);

    apply::commit(
        host,
        Command {
            kind: CommandKind::DetachFile,
            objects: edit.objects,
            removals: edit.removals,
            trailer: None,
        },
    );
    Ok(DetachOutcome {
        still_in_document: edit.still_in_document,
    })
}

/// Take the entry filed under `key` out of `entries`. A key carried by two
/// entries is refused before anything is staged: dropping both would lose a
/// file, and ISO 32000-1 §7.9.6 gives no rule for which of them the key
/// names.
fn take_sole(entries: &mut Vec<TreeEntry>, key: &[u8]) -> Result<TreeEntry, AttachEditError> {
    let mut hits = entries
        .iter()
        .enumerate()
        .filter(|(_, entry)| entry.key.as_deref() == Some(key))
        .map(|(at, _)| at);
    let at = hits.next().ok_or(AttachEditError::AttachmentNotFound)?;
    if hits.next().is_some() {
        return Err(AttachEditError::AttachmentKey(
            AttachmentKeyRefusal::SharedTreeKey,
        ));
    }
    drop(hits);
    Ok(entries.remove(at))
}
