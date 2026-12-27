//! The mutating text handle: page-content text edits (replace, add, place,
//! restyle, reflow, block text, run surgery, find), generic over the session
//! that hosts it. `pdfcer_core::edit::TextEditsMut` is this over `EditSession`.

mod add;
mod block;
mod find;
mod form_reshape;
mod format;
mod format_batch;
mod in_form;
mod ocr;
mod recognised_block;
mod replace;
mod runs;

use pdfcer_model::document::Document;
use pdfcer_vector::verbs::ObjectEditError;
use pdfcer_vector::verbs::host::ObjectHost;

use crate::PlaceTextError;
use crate::format::FormatError;
use crate::verbs::host::TextHost;

/// What the text handle needs from the session beyond [`TextHost`] and
/// [`ObjectHost`]: the session's own error type and page insertion.
pub trait TextMutHost: TextHost + ObjectHost {
    /// The error the run-surgery verbs report; the session's edit error.
    type Error: From<ObjectEditError>;

    /// Where `place_text` puts its pages (the session's insert position).
    type Position: Copy;

    /// The [`FormatError`] a session-level refusal of a form-text verb maps to.
    fn format_refusal(e: ObjectEditError) -> FormatError;

    /// The page count and the 0-based slot `position` resolves to, before any
    /// page is inserted.
    ///
    /// # Errors
    ///
    /// The page tree cannot be walked.
    fn page_slot(&self, position: Self::Position) -> Result<(usize, usize), PlaceTextError>;

    /// Splice `pages` of `scaffold` into the document at `position`.
    ///
    /// # Errors
    ///
    /// The insert refuses.
    fn insert_scaffold_pages(
        &mut self,
        scaffold: &Document,
        pages: &[usize],
        position: Self::Position,
    ) -> Result<(), PlaceTextError>;
}

/// Text edits on a session: each verb commits one undoable command.
#[derive(Debug)]
pub struct TextEditsMut<'a, H> {
    /// The borrowed host.
    session: &'a mut H,
}

impl<'a, H> TextEditsMut<'a, H> {
    /// The text edits over `session`.
    pub const fn new(session: &'a mut H) -> Self {
        Self { session }
    }
}
