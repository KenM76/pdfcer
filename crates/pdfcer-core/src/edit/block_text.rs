//! Replace a recognised block's whole text: [`EditSession::edit_block_text`],
//! its preview, and the point-to-block lookup a shell starts from.

use super::TextEditsMut;
use crate::text_edit::{BlockEditError, BlockEditOptions, BlockEditReport};

impl TextEditsMut<'_> {
    /// **Replace block `block_index`'s whole text with `text` and re-wrap
    /// it** — one undo entry (`CommandKind::EditBlockText`).
    ///
    /// Blocks are numbered as [`Self::reflow_block`] numbers them; use
    /// [`TextEdits::block_at_point`](crate::edit::TextEdits) to find one under a click. `\n` in `text` is
    /// a paragraph break; other whitespace runs become single word gaps.
    ///
    /// The text is set in the block's **first** run's font, size, text state
    /// and colours, encoded as an [`Self::edit_text`] of that run would be
    /// (codes allocated and glyphs added as needed, a same-face sibling under
    /// [`EditOptions::with_sibling_fonts`](crate::text_edit::EditOptions::with_sibling_fonts)),
    /// and packed greedily at the block's width (or
    /// [`BlockEditOptions::wrap_width`]) under its detected alignment and
    /// leading. The first line keeps its origin; later lines step down by the
    /// leading. The block's text objects are replaced by one `BT … ET` with a
    /// `Tm` per line (ISO 32000-2 §9.4.2) and a `TJ` per line (§9.4.3); the
    /// §9.3 text state is restored before `ET` so nothing after the block
    /// sees a change. `q`/`Q` and marked-content sequences (§14.6) inside the
    /// region must balance, and those inside it go with the old text
    /// (counted in [`BlockEditReport::marked_content_removed`]).
    ///
    /// All-or-nothing: on any error the session is unchanged.
    ///
    /// # Errors
    ///
    /// - [`BlockEditError::Text`] with [`EditError::Unencodable`](crate::text_edit::EditError)
    ///   naming **every** character the first run's font cannot take.
    /// - [`BlockEditError::Block`] when the block cannot be rewritten (bad
    ///   index, rotated or shared text, a form XObject, an unbalanced
    ///   region, an encrypted document).
    /// - [`BlockEditError::EmptyText`] for text with no visible character.
    pub fn edit_block_text(
        &mut self,
        page_index: usize,
        block_index: usize,
        text: &str,
        opts: &BlockEditOptions,
    ) -> Result<BlockEditReport, BlockEditError> {
        pdfcer_text_edit::verbs::block::edit_block_text(
            &mut *self.session,
            page_index,
            block_index,
            text,
            opts,
        )
    }
}
