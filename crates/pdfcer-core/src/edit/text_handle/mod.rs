//! The text-editing feature handle: page-content text edits (replace, add,
//! place, restyle, reflow, block text, run surgery, find), reached as
//! `session.text()` (queries and previews) or `session.text_mut()` (edits).
//! FreeText annotations stay on [`Annotations`].
//! The accessors are `text`/`text_mut` because no existing `EditSession`
//! method uses either name.

mod format;
mod host;
#[cfg(test)]
mod span_tests;

pub use format::set_format;

use crate::edit::*;

/// Read-only text queries and previews on an [`EditSession`]; the generic
/// handle in `pdfcer-text-edit` over the session.
pub type TextEdits<'a> = pdfcer_text_edit::verbs::handle::TextEdits<'a, EditSession>;

/// Text edits on an [`EditSession`]: each verb commits one undoable
/// command, exactly as the session verb it replaced.
///
/// Obtain it with [`EditSession::text_mut`].
pub type TextEditsMut<'a> = pdfcer_text_edit::verbs::handle::TextEditsMut<'a, EditSession>;

impl EditSession {
    /// The text queries and previews of this session.
    pub fn text(&self) -> TextEdits<'_> {
        TextEdits::new(self)
    }

    /// The text edits of this session.
    pub fn text_mut(&mut self) -> TextEditsMut<'_> {
        TextEditsMut::new(self)
    }
}
