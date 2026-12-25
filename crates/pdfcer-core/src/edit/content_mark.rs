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
    /// The hand signatures still painting on page `page_index` in the edited
    /// state, in content order ([`pdfcer_vector::hand_sig`]).
    ///
    /// A page with no content has none. A field signed by more than one
    /// verb call, or by one call that wrote several streams, appears once
    /// per sequence.
    ///
    /// ```
    /// use pdfcer_forms::annot_author::{Color, MarkupSpec};
    /// use pdfcer_model::document::Document;
    /// use pdfcer_core::edit::{EditSession, MarkupOptions};
    /// use pdfcer_model::page_tree::Rect;
    ///
    /// let bytes = std::fs::read(concat!(
    ///     env!("CARGO_MANIFEST_DIR"),
    ///     "/../../fixtures/synthetic/hello.pdf"
    /// ))?;
    /// let mut s = EditSession::new(Document::from_bytes(bytes)?);
    /// let spec = MarkupSpec::Ink {
    ///     strokes: vec![vec![(100.0, 100.0), (150.0, 120.0), (200.0, 100.0)]],
    ///     color: Color::Rgb(0.0, 0.0, 0.5),
    ///     width: 1.5,
    /// };
    /// let options = MarkupOptions {
    ///     hand_signature: Some("Approver.Signature".to_owned()),
    ///     ..MarkupOptions::default()
    /// };
    /// s.annotations_mut().add_markup_as_content(0, &spec, &options)?;
    /// let found = s.hand_signatures(0)?;
    /// assert_eq!(found[0].field, "Approver.Signature");
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`EditError::PageOutOfRange`] for an unknown page;
    /// [`EditError::VectorEditContent`] if the content cannot be decoded.
    pub fn hand_signatures(
        &mut self,
        page_index: usize,
    ) -> Result<Vec<pdfcer_vector::hand_sig::HandSignatureMark>, EditError> {
        let pages = self.pages()?;
        let count = pages.len();
        let page = pages
            .get(page_index)
            .ok_or(EditError::PageOutOfRange {
                index: page_index,
                count,
            })?
            .clone();
        if page.contents.is_empty() {
            return Ok(Vec::new());
        }
        let (stream, objects) = self.page_content_and_objects(&page)?;
        Ok(pdfcer_vector::hand_sig::marks_in(&stream, &objects))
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
