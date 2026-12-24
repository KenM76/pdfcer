//! The link feature handle: link annotations, their targets and borders, and
//! named destinations, reached as `session.links()` (queries) or
//! `session.links_mut()` (edits). Defined in `pdfcer-forms` over `LinkHost`
//! and fixed to `EditSession` here.

use crate::edit::*;
use pdfcer_forms::verbs::link_handle as verbs;

/// Read-only verbs; a `Copy` borrow from [`EditSession::links`].
pub type Links<'a> = verbs::Links<'a, EditSession>;

/// Edits, from [`EditSession::links_mut`].
pub type LinksMut<'a> = verbs::LinksMut<'a, EditSession>;

impl EditSession {
    /// The read-only links verbs of this session.
    pub const fn links(&self) -> Links<'_> {
        Links::new(self)
    }

    /// The links edits of this session.
    pub const fn links_mut(&mut self) -> LinksMut<'_> {
        LinksMut::new(self)
    }
}
