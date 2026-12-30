//! Copying, cutting and pasting a document-level attachment.

use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::object::ObjId;
use pdfcer_session::apply::SessionHost;
use pdfcer_session::fold;
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

use super::{AttachEditError, attach_file_with, check_encryption, detach_file};
use crate::{AttachmentClip, attachment_bytes, list_attachments};

/// Workspace-internal body of `Attachments::copy_attachment`: the DECODED
/// bytes, what `extract-attachment` gives and what an attach expects back,
/// so the clip carries no `/Filter` chain.
///
/// # Errors
///
/// As that verb.
pub fn copy_attachment(core: &SessionCore, key: &[u8]) -> Result<AttachmentClip, AttachEditError> {
    let listed = list_attachments(core);
    let found = listed
        .iter()
        .find(|a| a.name_bytes == key)
        .ok_or(AttachEditError::AttachmentNotFound)?;
    super::key_refusal::check_readable(found)?;
    let bytes = attachment_bytes(&core.view(), found).ok_or(AttachEditError::AttachmentNotFound)?;
    Ok(AttachmentClip::new(
        found.name.clone(),
        bytes,
        found.description.clone(),
    ))
}

/// Workspace-internal body of `AttachmentsMut::cut_attachment`: the copy runs
/// first, so an attachment whose bytes cannot be decoded is refused with
/// nothing detached (the embedded file is the only copy of that data).
///
/// # Errors
///
/// As that verb.
pub fn cut_attachment<H: SessionHost + ?Sized>(
    host: &mut H,
    key: &[u8],
) -> Result<AttachmentClip, AttachEditError> {
    check_encryption(host.core(), PermissionBit::ModifyContents)?;
    let clip = copy_attachment(host.core(), key)?;
    detach_file(host, key)?;
    let _ = fold::coalesce(host, 1, CommandKind::CutSelection);
    Ok(clip)
}

/// Workspace-internal body of `AttachmentsMut::paste_attachment`: a plain
/// attach of the clip, so it inherits that verb's guards.
///
/// # Errors
///
/// As that verb.
pub fn paste_attachment<H: SessionHost + ?Sized>(
    host: &mut H,
    clip: &AttachmentClip,
) -> Result<ObjId, AttachEditError> {
    check_encryption(host.core(), PermissionBit::ModifyContents)?;
    attach_file_with(
        host,
        &clip.name,
        &clip.bytes,
        (clip.description.as_deref(), None),
    )
}
