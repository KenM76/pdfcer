//! Attachment edits a document opened without its password refuses.

use pdfcer_session::session::SessionCore;

use super::AttachEditError;
use crate::Attachment;

/// Why an attachment verb is refused on a document that was opened without
/// the password protecting its embedded files (ISO 32000-1 §7.6.5: `/EFF`,
/// with strings and other streams left unencrypted).
///
/// Opening the document with its password lifts [`Self::Locked`]. It does
/// not make a new attachment saveable: pdfcer does not write an embedded
/// file under its own crypt filter, with or without the key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, thiserror::Error)]
#[non_exhaustive]
pub enum AttachmentKeyRefusal {
    /// A new attachment cannot be encrypted like the document's other
    /// attachments, and the session refuses to store it unencrypted
    /// (`Document::set_unencrypted_attachments` with
    /// `UnencryptedAttachments::Refuse`; the default stores it and the save
    /// reports it).
    #[error(
        "the document was opened without the password that encrypts its attachments, so a \
         new attachment cannot be encrypted, and storing it unencrypted was refused; lift \
         the refusal to store it unencrypted"
    )]
    NewAttachment,
    /// The attachment's bytes are still encrypted, so they cannot be copied
    /// or cut. Detaching it is not refused.
    #[error(
        "the attachment is encrypted and the document was opened without its password, so \
         its contents cannot be read; open the document with its password"
    )]
    Locked,
}

/// Refuse a new embedded file when the session's policy refuses one.
pub(super) fn check_new_attachment(core: &SessionCore) -> Result<(), AttachEditError> {
    refuse_new_attachment(core).map_err(AttachEditError::AttachmentKey)
}

/// The gate every verb that embeds a new file applies before it stages
/// anything, so a save cannot be the first to refuse it.
///
/// # Errors
///
/// [`AttachmentKeyRefusal::NewAttachment`] when the document was opened
/// without the password that encrypts its attachments and the session's
/// policy is `UnencryptedAttachments::Refuse`.
pub fn refuse_new_attachment(core: &SessionCore) -> Result<(), AttachmentKeyRefusal> {
    match core.base.encryption() {
        Some(enc) if enc.refuses_new_attachment() => Err(AttachmentKeyRefusal::NewAttachment),
        _ => Ok(()),
    }
}

/// Refuse to read the bytes of a locked attachment.
pub(super) fn check_readable(found: &Attachment) -> Result<(), AttachEditError> {
    if found.locked {
        return Err(AttachEditError::AttachmentKey(AttachmentKeyRefusal::Locked));
    }
    Ok(())
}
