//! The outline (bookmark) feature handles, defined in `pdfcer-annot` over
//! `OutlineHost` and fixed to `EditSession` here: `session.outline()`
//! (copying an item) and `session.outline_mut()` (edits).

use crate::edit::*;
use pdfcer_annot::verbs::outline as verbs;

/// Read-only verbs; a `Copy` borrow from [`EditSession::outline`].
pub type OutlineItems<'a> = verbs::OutlineItems<'a, EditSession>;

/// Edits, from [`EditSession::outline_mut`].
pub type OutlineItemsMut<'a> = verbs::OutlineItemsMut<'a, EditSession>;

impl verbs::OutlineHost for EditSession {
    type Error = EditError;

    fn named_destination_object(&self, name: &[u8]) -> Option<Object> {
        crate::edit::authoring::named_destination_reference(self, name).ok()
    }
}

impl EditSession {
    /// The read-only outline verbs of this session.
    pub const fn outline(&self) -> OutlineItems<'_> {
        OutlineItems::new(self)
    }

    /// The outline edits of this session.
    pub const fn outline_mut(&mut self) -> OutlineItemsMut<'_> {
        OutlineItemsMut::new(self)
    }
}
