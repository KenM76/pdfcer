//! The document-level attachment (embedded file) feature handles, over any
//! [`AttachHost`].
//!
//! `pdfcer_core::edit` re-exports them as `Attachments`/`AttachmentsMut`
//! fixed to `EditSession`, reached as `session.attachments()` (copying one)
//! and `session.attachments_mut()` (edits). File-attachment annotations stay
//! on the annotation handle.

mod attach;
mod clip;
mod options;

pub use options::AttachFileOptions;
use pdfcer_annot::markup_note::MarkupDateError;
use pdfcer_session::apply::SessionHost;

use super::AttachEditError;

/// What the attachment handles need of the session beyond [`SessionHost`].
pub trait AttachHost: SessionHost {
    /// The host's refusal type; every attachment refusal converts into it.
    type Error: From<AttachEditError> + From<MarkupDateError>;
}

/// Read-only verbs; a `Copy` borrow of the host.
#[derive(Debug)]
pub struct Attachments<'a, H> {
    session: &'a H,
}

impl<H> Clone for Attachments<'_, H> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<H> Copy for Attachments<'_, H> {}

impl<'a, H> Attachments<'a, H> {
    /// The read-only attachment verbs of `session`.
    pub const fn new(session: &'a H) -> Self {
        Self { session }
    }
}

/// Edits, over a mutable borrow of the host.
#[derive(Debug)]
pub struct AttachmentsMut<'a, H> {
    session: &'a mut H,
}

impl<'a, H> AttachmentsMut<'a, H> {
    /// The attachment edits of `session`.
    pub const fn new(session: &'a mut H) -> Self {
        Self { session }
    }
}
