//! Marking what an add verb just wrote: an optional-content layer
//! (§8.11.3.2) and a hand-signature tag (§14.6, [`pdfcer_vector::hand_sig`]), one
//! mechanism for both.
//!
//! The add verbs append their content as new, unfiltered, self-contained
//! streams, so marking wraps each new stream whole and no pre-existing byte
//! is touched. The overlay save/restore pair a verb may add around the
//! page's original content is not the verb's output and is never wrapped.

use super::{EditError, EditSession};
use pdfcer_model::object::ObjId;
use pdfcer_text_edit::verbs::content_mark as cm;

pub use cm::{AddedContentSnapshot, ContentMarks};

impl EditSession {
    /// Moved: [`ObjectsMut::hand_signatures`](crate::edit::ObjectsMut).
    #[deprecated(
        since = "0.202.0",
        note = "use session.objects_mut().hand_signatures(..); forwarder: gui"
    )]
    pub fn hand_signatures(
        &mut self,
        page_index: usize,
    ) -> Result<Vec<pdfcer_vector::hand_sig::HandSignatureMark>, EditError> {
        self.objects_mut().hand_signatures(page_index)
    }

    /// Run the add verb `add`, then put what it added to page `page_index`
    /// on `layer` when there is one.
    pub(super) fn on_layer_if<T>(
        &mut self,
        page_index: usize,
        layer: Option<ObjId>,
        add: impl FnOnce(&mut Self) -> Result<T, EditError>,
    ) -> Result<T, EditError> {
        let marks = ContentMarks {
            layer,
            hand_signature: None,
            ocr_layer: None,
        };
        self.marked_if(page_index, marks, add)
    }

    /// Run the add verb `add`, then wrap what it added to page `page_index`
    /// in `marks`, as one undo entry labelled as the add.
    pub(super) fn marked_if<T>(
        &mut self,
        page_index: usize,
        marks: ContentMarks<'_>,
        add: impl FnOnce(&mut Self) -> Result<T, EditError>,
    ) -> Result<T, EditError> {
        if marks.is_empty() {
            return add(self);
        }
        let snapshot = self.added_content_snapshot(page_index, marks)?;
        let out = add(self)?;
        self.mark_added_content(page_index, &snapshot, marks)?;
        Ok(out)
    }

    /// Refuse marks that cannot be honoured, then record what page
    /// `page_index` holds before an add verb runs; see
    /// [`cm::added_content_snapshot`].
    pub(super) fn added_content_snapshot(
        &mut self,
        page_index: usize,
        marks: ContentMarks<'_>,
    ) -> Result<AddedContentSnapshot, EditError> {
        cm::added_content_snapshot(self, page_index, marks).map_err(EditError::from)
    }

    /// Wrap what an add verb just added to page `page_index` in `marks`; see
    /// [`cm::mark_added_content`].
    pub(super) fn mark_added_content(
        &mut self,
        page_index: usize,
        before: &AddedContentSnapshot,
        marks: ContentMarks<'_>,
    ) -> Result<(), EditError> {
        cm::mark_added_content(self, page_index, before, marks).map_err(EditError::from)
    }
}
