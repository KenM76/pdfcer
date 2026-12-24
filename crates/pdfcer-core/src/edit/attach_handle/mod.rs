//! The document-level attachment (embedded file) feature handles, defined
//! in `pdfcer-attach` over `AttachHost` and fixed to `EditSession` here:
//! `session.attachments()` (copying one) and `session.attachments_mut()`
//! (edits). File-attachment annotations stay on `annotations_mut()`.

use crate::edit::*;
use pdfcer_attach::verbs as attach_verbs;

/// Read-only verbs; a `Copy` borrow from [`EditSession::attachments`].
pub type Attachments<'a> = attach_verbs::Attachments<'a, EditSession>;

/// Edits, from [`EditSession::attachments_mut`].
pub type AttachmentsMut<'a> = attach_verbs::AttachmentsMut<'a, EditSession>;

impl attach_verbs::AttachHost for EditSession {
    type Error = EditError;
}

impl EditSession {
    /// The read-only attachments verbs of this session.
    pub const fn attachments(&self) -> Attachments<'_> {
        Attachments::new(self)
    }

    /// The attachments edits of this session.
    pub const fn attachments_mut(&mut self) -> AttachmentsMut<'_> {
        AttachmentsMut::new(self)
    }
}
