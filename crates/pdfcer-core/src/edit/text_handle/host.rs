//! The session facts the text verbs in `pdfcer_text_edit::verbs` reach
//! through [`TextHost`]: the memoised page walk, the structure notes and the
//! content marks an add carries.

use crate::edit::content_mark::{AddedContentSnapshot, ContentMarks};
use crate::edit::{DocumentView, EditError, EditSession};
use crate::text_edit::{AddTextError, AddTextRequest};
use pdfcer_model::page_tree::Page;
use pdfcer_text_edit::verbs::handle::TextMutHost;
use pdfcer_text_edit::verbs::host::{TextHost, TextWalk};

fn marks_of(req: &AddTextRequest) -> ContentMarks<'_> {
    ContentMarks {
        layer: req.layer,
        hand_signature: req.hand_signature.as_deref(),
        ocr_layer: req.ocr_layer.as_deref(),
    }
}

impl TextHost for EditSession {
    type Marks = AddedContentSnapshot;

    fn snapshot_marks(
        &mut self,
        req: &AddTextRequest,
    ) -> Result<Option<AddedContentSnapshot>, AddTextError> {
        let marks = marks_of(req);
        if marks.is_empty() {
            return Ok(None);
        }
        crate::edit::content_mark::added_content_snapshot(self, req.page_index, marks)
            .map(Some)
            .map_err(marking_error)
    }

    fn apply_marks(
        &mut self,
        req: &AddTextRequest,
        snapshot: &AddedContentSnapshot,
    ) -> Result<(), AddTextError> {
        crate::edit::content_mark::mark_added_content(self, req.page_index, snapshot, marks_of(req))
            .map_err(marking_error)
    }

    fn page_text_walk(&self, page: &Page) -> Result<TextWalk, crate::text_edit::EditError> {
        crate::edit::page_content::page_text_walk(self, page)
    }

    fn form_edit_check(
        &self,
        req: &crate::text_edit::EditRequest,
        object: u32,
    ) -> Result<(), crate::text_edit::EditError> {
        self.form_preview_plan(req, object).map(|_| ())
    }

    fn take_structure_notes(&mut self, into: &mut Vec<String>) {
        crate::edit::history::take_structure_notes(self, into);
    }
}

/// The add-text error for a failure to mark the new text: a hand-signature
/// refusal as `HandSignature`, anything else as `Layer`.
fn marking_error(e: EditError) -> crate::text_edit::AddTextError {
    use crate::text_edit::AddTextError;
    if matches!(e, EditError::HandSignature(_)) {
        AddTextError::HandSignature(pdfcer_edit_error::session_error(e))
    } else {
        AddTextError::Layer(pdfcer_edit_error::session_error(e))
    }
}

impl TextMutHost for EditSession {
    type Error = EditError;
    type Position = crate::pageops::InsertPosition;

    fn format_refusal(e: pdfcer_vector::verbs::ObjectEditError) -> crate::text_edit::FormatError {
        super::super::text_form_reshape::map_refusal(e)
    }

    fn page_slot(
        &self,
        position: Self::Position,
    ) -> Result<(usize, usize), crate::text_edit::PlaceTextError> {
        let existing = self.pages().map_err(EditError::PageTree)?.len();
        Ok((existing, position.slot(existing)))
    }

    fn insert_scaffold_pages(
        &mut self,
        scaffold: &pdfcer_model::document::Document,
        pages: &[usize],
        position: Self::Position,
    ) -> Result<(), crate::text_edit::PlaceTextError> {
        let view = DocumentView::new(scaffold, scaffold.bytes(), scaffold.version());
        self.page_ops_mut().insert_pages(&view, pages, position)?;
        Ok(())
    }
}
