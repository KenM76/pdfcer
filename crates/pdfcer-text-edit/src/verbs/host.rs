//! What a text verb needs from the session beyond [`SessionHost`].

use std::sync::Arc;

use pdfcer_model::content::ContentStream;
use pdfcer_model::page_tree::Page;
use pdfcer_session::apply::SessionHost;

use crate::edit::{EditError, OpRec};

/// A page's current content and its operator records.
pub type TextWalk = (Arc<ContentStream>, Arc<Vec<OpRec>>);

/// A session a text edit runs on: the commit hooks of [`SessionHost`] plus two
/// facts only the wrapping session holds.
pub trait TextHost: SessionHost {
    /// The page's current content with its operator records. The wrapper
    /// memoises it across edits, so the host owns the cache.
    fn page_text_walk(&self, page: &Page) -> Result<TextWalk, EditError>;

    /// Move the notes the last commit's structure refresh left into `into`.
    fn take_structure_notes(&mut self, into: &mut Vec<String>);
}
