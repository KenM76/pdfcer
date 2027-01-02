//! Copying, cutting and pasting a document-level attachment.

use pdfcer_model::crypto::PermissionBit;
use pdfcer_session::apply::SessionHost;
use pdfcer_session::fold;
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

use super::key_refusal::AttachmentKeyRefusal;
use super::outcome::{AttachOutcome, CutAttachmentOutcome};
use super::{AttachEditError, attach_file_with, check_encryption, detach_file};
use crate::{Attachment, AttachmentClip, AttachmentKind, attachment_bytes, list_attachments};

/// Workspace-internal body of `Attachments::copy_attachment`: the DECODED
/// bytes, what `extract-attachment` gives and what an attach expects back,
/// so the clip carries no `/Filter` chain.
///
/// # Errors
///
/// As that verb.
pub fn copy_attachment(core: &SessionCore, key: &[u8]) -> Result<AttachmentClip, AttachEditError> {
    let listed = list_attachments(core);
    let found = sole_entry(&listed, key)?;
    super::key_refusal::check_readable(found)?;
    let bytes = attachment_bytes(&core.view(), found).ok_or(AttachEditError::AttachmentNotFound)?;
    Ok(AttachmentClip::new(
        found.name.clone(),
        bytes,
        found.description.clone(),
    ))
}

/// The one document-level attachment filed under name-tree `key`, compared
/// byte for byte (ISO 32000-1 §7.9.6) against the tree's key and not the
/// file specification's own name, so copy, cut and detach address the same
/// entry. §7.9.6 gives no rule for a key that occurs twice, so a second
/// match is refused: taking either would carry one file under a key that
/// also names another.
fn sole_entry<'a>(listed: &'a [Attachment], key: &[u8]) -> Result<&'a Attachment, AttachEditError> {
    let mut hits = listed.iter().filter(
        |a| matches!(&a.kind, AttachmentKind::DocumentLevel { tree_key } if tree_key == key),
    );
    let first = hits.next().ok_or(AttachEditError::AttachmentNotFound)?;
    if hits.next().is_some() {
        return Err(AttachEditError::AttachmentKey(
            AttachmentKeyRefusal::SharedTreeKey,
        ));
    }
    Ok(first)
}

/// Workspace-internal body of `AttachmentsMut::cut_attachment_reporting`: the
/// copy runs first, so an attachment whose bytes cannot be decoded is refused with
/// nothing detached (the embedded file is the only copy of that data).
///
/// # Errors
///
/// As that verb.
pub fn cut_attachment<H: SessionHost + ?Sized>(
    host: &mut H,
    key: &[u8],
) -> Result<CutAttachmentOutcome, AttachEditError> {
    check_encryption(host.core(), PermissionBit::ModifyContents)?;
    let clip = copy_attachment(host.core(), key)?;
    let detached = detach_file(host, key)?;
    let _ = fold::coalesce(host, 1, CommandKind::CutSelection);
    Ok(CutAttachmentOutcome {
        clip,
        still_in_document: detached.still_in_document,
    })
}

/// Workspace-internal body of `AttachmentsMut::paste_attachment_reporting`: a
/// plain attach of the clip, so it inherits that verb's guards.
///
/// # Errors
///
/// As that verb.
pub fn paste_attachment<H: SessionHost + ?Sized>(
    host: &mut H,
    clip: &AttachmentClip,
) -> Result<AttachOutcome, AttachEditError> {
    check_encryption(host.core(), PermissionBit::ModifyContents)?;
    attach_file_with(
        host,
        &clip.name,
        &clip.bytes,
        (clip.description.as_deref(), None),
    )
}
