//! Font embedding and unembedding: the handle accessors. The verbs live in
//! `pdfcer_fontsub::verbs::handle`.

use super::*;

/// Read-only font plan queries; a `Copy` borrow from [`EditSession::fonts`].
pub type Fonts<'a> = pdfcer_fontsub::verbs::handle::Fonts<'a, EditSession>;

/// Font embed/unembed edits; one undo entry per verb. From
/// [`EditSession::fonts_mut`].
pub type FontsMut<'a> = pdfcer_fontsub::verbs::handle::FontsMut<'a, EditSession>;

impl EditSession {
    /// The font plan queries of this session.
    pub const fn fonts(&self) -> Fonts<'_> {
        Fonts::new(self)
    }

    /// The font embed/unembed edits of this session.
    pub fn fonts_mut(&mut self) -> FontsMut<'_> {
        FontsMut::new(self)
    }
}
