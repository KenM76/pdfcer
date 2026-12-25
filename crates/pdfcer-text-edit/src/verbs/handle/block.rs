//! Block queries and previews, for block text and recognised blocks.

use super::TextEdits;
use crate::verbs::host::TextHost;
use crate::{
    BlockEditError, BlockEditOptions, BlockEditPreview, BlockHit, EditOptions,
    RecognisedBlockEditPreview, RecognisedBlockHit,
};

impl<H: TextHost> TextEdits<'_, H> {
    /// The layout [`TextEditsMut::edit_block_text`] with the same arguments would
    /// commit: lines, origins, boxes, positioned glyphs and the report. Runs
    /// the same plan, so breaks and origins are identical; the session is
    /// not touched.
    ///
    /// # Errors
    ///
    /// Exactly the refusals [`TextEditsMut::edit_block_text`] would raise.
    pub fn edit_block_text_preview(
        self,
        page_index: usize,
        block_index: usize,
        text: &str,
        opts: &BlockEditOptions,
    ) -> Result<BlockEditPreview, BlockEditError> {
        crate::verbs::block::edit_block_text_preview(
            self.session.core(),
            page_index,
            block_index,
            text,
            opts,
        )
    }

    /// The block under page point `(x, y)` (user space, points) and its text,
    /// numbered as [`TextEditsMut::edit_block_text`] takes it; `None` when no text
    /// line is near the point.
    ///
    /// This is `EditableTextModel::hit_test` then
    /// `EditableTextModel::block_at` on the cell-aware model
    /// `reflow_recognition_options` builds, packaged for one call.
    ///
    /// # Errors
    ///
    /// [`BlockEditError::Block`] for a bad page index or an unreadable page.
    pub fn block_at_point(
        self,
        page_index: usize,
        x: f64,
        y: f64,
    ) -> Result<Option<BlockHit>, BlockEditError> {
        crate::verbs::block::block_at_point(self.session.core(), page_index, x, y)
    }
}

impl<H: TextHost> TextEdits<'_, H> {
    /// The recognised block under page point `(x, y)` (user space, points):
    /// a paragraph of the page's **invisible** text (render mode 3 or 7, an
    /// OCR layer, ISO 32000-2 §9.3.6), its words and their boxes; `None`
    /// when no invisible text is near the point.
    ///
    /// Only invisible text is read, so visible text never joins a recognised
    /// block. Blocks are numbered among that text, as
    /// [`TextEditsMut::edit_recognised_block_text`] takes them, not as
    /// [`Self::block_at_point`] numbers them.
    ///
    /// # Errors
    ///
    /// [`BlockEditError::Block`] for a bad page index or an unreadable page.
    pub fn recognised_block_at_point(
        self,
        page_index: usize,
        x: f64,
        y: f64,
    ) -> Result<Option<RecognisedBlockHit>, BlockEditError> {
        crate::verbs::block::recognised_block_at_point(self.session.core(), page_index, x, y)
    }

    /// The layout [`TextEditsMut::edit_recognised_block_text`] with the same
    /// arguments would leave, and the report it would return, from the same
    /// plan; the session is not touched. Unchanged `text` lays out the block
    /// as it is, so a shell can draw the paragraph the moment it opens.
    ///
    /// # Errors
    ///
    /// Exactly the refusals [`TextEditsMut::edit_recognised_block_text`] would raise.
    pub fn edit_recognised_block_text_preview(
        self,
        page_index: usize,
        block_index: usize,
        text: &str,
        opts: &EditOptions,
    ) -> Result<RecognisedBlockEditPreview, BlockEditError> {
        crate::verbs::block::edit_recognised_block_text_preview(
            self.session.core(),
            page_index,
            block_index,
            text,
            opts,
        )
    }
}
