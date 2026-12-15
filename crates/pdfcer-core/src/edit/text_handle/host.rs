//! The session facts the text verbs in `pdfcer_text_edit::verbs` reach
//! through [`TextHost`]: the memoised page walk, the structure notes and the
//! content marks an add carries.

use crate::edit::content_mark::{AddedContentSnapshot, ContentMarks};
use crate::edit::{EditError, EditSession};
use crate::page_tree::Page;
use crate::text_edit::{AddTextError, AddTextRequest};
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
        self.added_content_snapshot(req.page_index, marks)
            .map(Some)
            .map_err(marking_error)
    }

    fn apply_marks(
        &mut self,
        req: &AddTextRequest,
        snapshot: &AddedContentSnapshot,
    ) -> Result<(), AddTextError> {
        self.mark_added_content(req.page_index, snapshot, marks_of(req))
            .map_err(marking_error)
    }

    fn page_text_walk(&self, page: &Page) -> Result<TextWalk, crate::text_edit::EditError> {
        EditSession::page_text_walk(self, page)
    }

    fn take_structure_notes(&mut self, into: &mut Vec<String>) {
        EditSession::take_structure_notes(self, into);
    }
}

/// The add-text error for a failure to mark the new text: a hand-signature
/// refusal as `HandSignature`, anything else as `Layer`.
fn marking_error(e: EditError) -> crate::text_edit::AddTextError {
    use crate::text_edit::AddTextError;
    if matches!(e, EditError::HandSignature(_)) {
        AddTextError::HandSignature(session_error(e))
    } else {
        AddTextError::Layer(session_error(e))
    }
}

/// `e` carried into a text-editing error, classified `NotFound` when it names
/// an unregistered layer and `Other` otherwise.
fn session_error(e: EditError) -> crate::text_edit::SessionError {
    use crate::text_edit::RefusalKind;
    let kind = if matches!(e, EditError::LayerNotFound { .. }) {
        RefusalKind::NotFound
    } else {
        RefusalKind::Other
    };
    crate::text_edit::SessionError::new(e, kind)
}

impl From<EditError> for crate::text_edit::PlaceTextError {
    fn from(e: EditError) -> Self {
        Self::Insert(session_error(e))
    }
}
