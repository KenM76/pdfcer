//! The outline (bookmark) feature handles, over any [`OutlineHost`].
//!
//! `pdfcer_core::edit` re-exports them as `OutlineItems`/`OutlineItemsMut`
//! fixed to `EditSession`, reached as `session.outline()` (copying an item)
//! and `session.outline_mut()` (edits). They are `OutlineItems` rather than
//! `Outline` because `Outline` already names the read model in this crate.

mod clip;
mod items;
mod moving;

use pdfcer_model::object::Object;
use pdfcer_session::apply::SessionHost;

use super::OutlineEditError;

/// What the outline handles need of the session beyond [`SessionHost`].
pub trait OutlineHost: SessionHost {
    /// The host's refusal type; every outline refusal converts into it.
    type Error: From<OutlineEditError>;

    /// The object a referrer writes to name the destination `name`, or
    /// `None` when nothing defines it.
    fn named_destination_object(&self, name: &[u8]) -> Option<Object>;
}

/// Read-only verbs; a `Copy` borrow of the host.
#[derive(Debug)]
pub struct OutlineItems<'a, H> {
    session: &'a H,
}

impl<H> Clone for OutlineItems<'_, H> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<H> Copy for OutlineItems<'_, H> {}

impl<'a, H> OutlineItems<'a, H> {
    /// The read-only outline verbs of `session`.
    pub const fn new(session: &'a H) -> Self {
        Self { session }
    }
}

/// Edits, over a mutable borrow of the host.
#[derive(Debug)]
pub struct OutlineItemsMut<'a, H> {
    session: &'a mut H,
}

impl<'a, H> OutlineItemsMut<'a, H> {
    /// The outline edits of `session`.
    pub const fn new(session: &'a mut H) -> Self {
        Self { session }
    }
}
