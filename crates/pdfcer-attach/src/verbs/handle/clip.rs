//! Copying, cutting and pasting a document-level attachment.

use super::{AttachHost, Attachments, AttachmentsMut};
use crate::verbs::{self, AttachOutcome, CutAttachmentOutcome};
use crate::{Attachment, AttachmentClip, list_attachments};
use pdfcer_model::object::ObjId;

impl<H: AttachHost> Attachments<'_, H> {
    /// **Copy an embedded file onto the clipboard** (`Pass 173.0`).
    ///
    /// `key` is the attachment's name-tree key, as
    /// [`AttachmentKind::DocumentLevel`](crate::AttachmentKind::DocumentLevel)
    /// gives it in `tree_key`: the raw bytes, compared byte for byte
    /// (§7.9.6), and the same key `detach_file` takes. It is not
    /// [`Attachment::name_bytes`](crate::Attachment::name_bytes), which is
    /// the file specification's own name and may differ from the key.
    ///
    /// # Errors
    ///
    /// `EditError::AttachmentNotFound` when no document-level attachment is
    /// filed under that key, and as `EditError::AttachmentKey`:
    /// `AttachmentKeyRefusal::SharedTreeKey` when more than one is, and
    /// `AttachmentKeyRefusal::Locked` when the attachment is still encrypted
    /// because the document was opened without its password.
    pub fn copy_attachment(self, key: &[u8]) -> Result<AttachmentClip, H::Error> {
        Ok(verbs::copy_attachment(self.session.core(), key)?)
    }

    /// The attachment that attaching or pasting a file named `name` would
    /// replace now, `None` when it would only be added: what a shell shows
    /// before the operator confirms. A shell that already holds the listing
    /// calls [`entry_replaced_by`](crate::verbs::entry_replaced_by) on it
    /// instead; both are the rule the edit itself applies.
    #[must_use]
    pub fn would_replace(self, name: &str) -> Option<Attachment> {
        verbs::entry_replaced_by(&list_attachments(self.session.core()), name).cloned()
    }
}

impl<H: AttachHost> AttachmentsMut<'_, H> {
    /// **Cut an embedded file** — copy it and detach it, as ONE undo entry
    /// (`Pass 173.0`).
    ///
    /// The copy runs first, so an attachment whose bytes cannot be decoded is
    /// refused with nothing detached: the embedded file is usually the only
    /// copy of that data in the document, and a cut that carried nothing
    /// would destroy it. What leaves the document is what
    /// [`Self::detach_file`] removes.
    ///
    /// # Errors
    ///
    /// Everything [`Attachments::copy_attachment`] and [`Self::detach_file`] raise.
    pub fn cut_attachment(&mut self, key: &[u8]) -> Result<AttachmentClip, H::Error> {
        Ok(self.cut_attachment_reporting(key)?.clip)
    }

    /// [`Self::cut_attachment`], reporting whether the file is still in the
    /// document, and where.
    ///
    /// # Errors
    ///
    /// Those of [`Self::cut_attachment`].
    pub fn cut_attachment_reporting(
        &mut self,
        key: &[u8],
    ) -> Result<CutAttachmentOutcome, H::Error> {
        Ok(verbs::cut_attachment(self.session, key)?)
    }

    /// **Paste an embedded file into this document** (`Pass 173.0`).
    ///
    /// A straight [`Self::attach_file`], so it inherits that verb's guards and
    /// its name-collision behaviour.
    ///
    /// # Errors
    ///
    /// Everything [`Self::attach_file`] raises.
    pub fn paste_attachment(&mut self, clip: &AttachmentClip) -> Result<ObjId, H::Error> {
        Ok(self.paste_attachment_reporting(clip)?.spec_id)
    }

    /// [`Self::paste_attachment`], reporting the key the file was filed
    /// under and the attachment it replaced, if any.
    ///
    /// # Errors
    ///
    /// Those of [`Self::paste_attachment`].
    pub fn paste_attachment_reporting(
        &mut self,
        clip: &AttachmentClip,
    ) -> Result<AttachOutcome, H::Error> {
        Ok(verbs::paste_attachment(self.session, clip)?)
    }
}
