//! The read-only text handle, generic over the session that hosts it:
//! `pdfcer_core::edit::TextEdits` is this over `EditSession`.

mod block;
mod capability;
mod preview;

/// Read-only text queries and previews; a `Copy` borrow of the host.
#[derive(Debug)]
pub struct TextEdits<'a, H> {
    /// The borrowed host.
    session: &'a H,
}

impl<H> Clone for TextEdits<'_, H> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<H> Copy for TextEdits<'_, H> {}

impl<'a, H> TextEdits<'a, H> {
    /// The text queries over `session`.
    pub const fn new(session: &'a H) -> Self {
        Self { session }
    }
}

mod edits;

pub use edits::{TextEditsMut, TextMutHost};
