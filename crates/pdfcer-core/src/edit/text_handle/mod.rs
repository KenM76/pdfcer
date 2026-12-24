//! The text-editing feature handle: page-content text edits (replace, add,
//! place, restyle, reflow, block text, run surgery, find), reached as
//! `session.text()` (queries and previews) or `session.text_mut()` (edits).
//! FreeText annotations stay on [`Annotations`].
//! The accessors are `text`/`text_mut` because no existing `EditSession`
//! method uses either name.

mod add;
mod find;
mod format;
mod host;
mod in_form;
mod preview;
mod replace;
mod runs;
#[cfg(test)]
mod span_tests;

pub use format::set_format;

use crate::edit::*;

/// Read-only text queries and previews on an [`EditSession`].
///
/// A `Copy` borrow; obtain it with [`EditSession::text`].
#[derive(Debug, Clone, Copy)]
pub struct TextEdits<'a> {
    pub(in crate::edit) session: &'a EditSession,
}

/// Text edits on an [`EditSession`]: each verb commits one undoable
/// command, exactly as the session verb it replaced.
///
/// Obtain it with [`EditSession::text_mut`].
#[derive(Debug)]
pub struct TextEditsMut<'a> {
    pub(in crate::edit) session: &'a mut EditSession,
}

impl EditSession {
    /// The text queries and previews of this session.
    pub fn text(&self) -> TextEdits<'_> {
        TextEdits { session: self }
    }

    /// The text edits of this session.
    pub fn text_mut(&mut self) -> TextEditsMut<'_> {
        TextEditsMut { session: self }
    }
}
