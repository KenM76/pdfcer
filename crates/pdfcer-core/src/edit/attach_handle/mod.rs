//! The document-level attachment (embedded file) feature handle, reached as
//! `session.attachments()` (copying one) or `session.attachments_mut()`
//! (edits). File-attachment annotations stay on `annotations_mut()`.
//! Behaviour is that of the session verbs replaced, whose `#[deprecated]`
//! forwarders go when `pdfcer-gui` reports the migration (decision 234 item 3a).

mod attach;
mod clip;
mod error;

use crate::edit::*;

/// Read-only verbs; a `Copy` borrow from [`EditSession::attachments`].
#[derive(Debug, Clone, Copy)]
pub struct Attachments<'a> {
    pub(in crate::edit) session: &'a EditSession,
}

/// Edits, from [`EditSession::attachments_mut`].
#[derive(Debug)]
pub struct AttachmentsMut<'a> {
    pub(in crate::edit) session: &'a mut EditSession,
}

impl EditSession {
    /// The read-only attachments verbs of this session.
    pub const fn attachments(&self) -> Attachments<'_> {
        Attachments { session: self }
    }

    /// The attachments edits of this session.
    pub const fn attachments_mut(&mut self) -> AttachmentsMut<'_> {
        AttachmentsMut { session: self }
    }
}

// Deprecated forwarders: counted by `tools/check-forwarders.py`, not by the
// type-size gate.
impl EditSession {
    /// Forwarder for [`AttachmentsMut::attach_file`].
    #[deprecated(
        since = "0.194.0",
        note = "use `attachments_mut().attach_file`; forwarder: gui"
    )]
    pub fn attach_file(
        &mut self,
        name: &str,
        bytes: &[u8],
        description: Option<&str>,
    ) -> Result<ObjId, EditError> {
        self.attachments_mut().attach_file(name, bytes, description)
    }

    /// Forwarder for [`AttachmentsMut::attach_file_with`].
    #[deprecated(
        since = "0.194.0",
        note = "use `attachments_mut().attach_file_with`; forwarder: gui"
    )]
    pub fn attach_file_with(
        &mut self,
        name: &str,
        bytes: &[u8],
        options: &AttachFileOptions,
    ) -> Result<ObjId, EditError> {
        self.attachments_mut()
            .attach_file_with(name, bytes, options)
    }

    /// Forwarder for [`AttachmentsMut::detach_file`].
    #[deprecated(
        since = "0.194.0",
        note = "use `attachments_mut().detach_file`; forwarder: gui"
    )]
    pub fn detach_file(&mut self, key: &[u8]) -> Result<(), EditError> {
        self.attachments_mut().detach_file(key)
    }

    /// Forwarder for [`Attachments::copy_attachment`].
    #[deprecated(
        since = "0.194.0",
        note = "use `attachments().copy_attachment`; forwarder: gui"
    )]
    pub fn copy_attachment(
        &self,
        key: &[u8],
    ) -> Result<crate::attachments::AttachmentClip, EditError> {
        self.attachments().copy_attachment(key)
    }

    /// Forwarder for [`AttachmentsMut::cut_attachment`].
    #[deprecated(
        since = "0.194.0",
        note = "use `attachments_mut().cut_attachment`; forwarder: gui"
    )]
    pub fn cut_attachment(
        &mut self,
        key: &[u8],
    ) -> Result<crate::attachments::AttachmentClip, EditError> {
        self.attachments_mut().cut_attachment(key)
    }

    /// Forwarder for [`AttachmentsMut::paste_attachment`].
    #[deprecated(
        since = "0.194.0",
        note = "use `attachments_mut().paste_attachment`; forwarder: gui"
    )]
    pub fn paste_attachment(
        &mut self,
        clip: &crate::attachments::AttachmentClip,
    ) -> Result<ObjId, EditError> {
        self.attachments_mut().paste_attachment(clip)
    }
}
