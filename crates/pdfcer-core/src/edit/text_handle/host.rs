//! The two session facts the text verbs in `pdfcer_text_edit::verbs` reach
//! through [`TextHost`]: the memoised page walk and the structure notes.

use crate::edit::EditSession;
use crate::page_tree::Page;
use pdfcer_text_edit::verbs::host::{TextHost, TextWalk};

impl TextHost for EditSession {
    fn page_text_walk(&self, page: &Page) -> Result<TextWalk, crate::text_edit::EditError> {
        EditSession::page_text_walk(self, page)
    }

    fn take_structure_notes(&mut self, into: &mut Vec<String>) {
        EditSession::take_structure_notes(self, into);
    }
}
