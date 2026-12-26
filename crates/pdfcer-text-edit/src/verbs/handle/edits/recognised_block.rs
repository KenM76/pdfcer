//! Edit a recognised (OCR-layer) paragraph word by word without moving its
//! words off the scan: [`EditSession::edit_recognised_block_text`], its
//! preview, and the point-to-block lookup.

use super::{TextEditsMut, TextMutHost};

use crate::{BlockEditError, EditOptions, RecognisedBlockEditReport};

impl<H: TextMutHost> TextEditsMut<'_, H> {
    /// **Edit recognised block `block_index`'s words in place** — one undo
    /// entry (`CommandKind::EditRecognisedText`).
    ///
    /// `text` is split on whitespace (line breaks carry no meaning) and
    /// diffed by word against the block's words
    /// ([`RecognisedBlockHit::words`](crate::RecognisedBlockHit::words)):
    ///
    /// - a **kept** word keeps its codes and position, byte for byte;
    /// - a **replaced** word's new text starts at the old word's first glyph
    ///   origin, in the old word's font and size, with horizontal scaling
    ///   (`Tz`, §9.3.4) fitted so it spans the old word's width (within 25%
    ///   to 400% of the original scaling; a clamp is disclosed);
    /// - a **removed** word's glyphs go;
    /// - a new word with no old word to take its place joins its neighbour's
    ///   replacement (counted in [`RecognisedBlockEditReport::words_merged`]).
    ///
    /// Nothing is re-wrapped. Only the show operators holding a changed word
    /// are rewritten (§9.4.3), each ending with the text matrix, font and
    /// scaling the original left, so no other glyph moves. Characters are
    /// encoded as [`Self::edit_text`] would (codes allocated, glyphs added as
    /// `opts` allows). The edit stays in the content stream it is in: an OCR
    /// layer stream stays its own stream.
    ///
    /// Unchanged text commits nothing and pushes no undo entry. All or
    /// nothing: on any error the session is unchanged.
    ///
    /// # Errors
    ///
    /// - [`BlockEditError::EmptyText`] for text with no word.
    /// - [`BlockEditError::Text`] naming every character the font refuses.
    /// - [`BlockEditError::Block`]: a bad index, an encrypted document, a
    ///   changed word in a form XObject, a `'`/`"` operator or vertical
    ///   text, or an edit spanning two `/Contents` streams
    ///   (`UnsupportedCause::EditSpansStreams`).
    pub fn edit_recognised_block_text(
        &mut self,
        page_index: usize,
        block_index: usize,
        text: &str,
        opts: &EditOptions,
    ) -> Result<RecognisedBlockEditReport, BlockEditError> {
        crate::verbs::block::edit_recognised_block_text(
            &mut *self.session,
            page_index,
            block_index,
            text,
            opts,
        )
    }
}
