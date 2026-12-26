//! Font embedding and unembedding: the handle accessors and the deprecated
//! session-level forwarders. The verbs live in `pdfcer_fontsub::verbs::handle`.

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

    /// Deprecated: use `session.forms_mut().promote_inline_dr_fonts()`.
    #[deprecated(
        since = "0.202.0",
        note = "use session.forms_mut().promote_inline_dr_fonts(); forwarder: gui"
    )]
    pub fn promote_inline_dr_fonts(&mut self) -> Result<usize, EditError> {
        self.forms_mut().promote_inline_dr_fonts()
    }

    /// Deprecated: use `session.fonts().unembed_preview(..)`.
    #[must_use]
    #[deprecated(
        since = "0.202.0",
        note = "use session.fonts().unembed_preview(..); forwarder: gui"
    )]
    pub fn unembed_preview(&self, request: &UnembedRequest) -> UnembedPlan {
        self.fonts().unembed_preview(request)
    }

    /// Deprecated: use `session.fonts().unembed_refusal()`.
    #[must_use]
    #[deprecated(
        since = "0.202.0",
        note = "use session.fonts().unembed_refusal(); forwarder: gui"
    )]
    pub fn unembed_refusal(&self) -> Option<EditError> {
        self.fonts().unembed_refusal()
    }

    /// Deprecated: use `session.fonts_mut().unembed_fonts(..)`.
    #[deprecated(
        since = "0.202.0",
        note = "use session.fonts_mut().unembed_fonts(..); forwarder: gui"
    )]
    pub fn unembed_fonts(&mut self, request: &UnembedRequest) -> Result<UnembedPlan, EditError> {
        self.fonts_mut().unembed_fonts(request)
    }

    /// Deprecated: use `session.fonts().embed_preview(..)`.
    #[must_use]
    #[deprecated(
        since = "0.202.0",
        note = "use session.fonts().embed_preview(..); forwarder: gui"
    )]
    pub fn embed_preview(&self, request: &EmbedRequest) -> EmbedPlan {
        self.fonts().embed_preview(request)
    }

    /// Deprecated: use `session.fonts().embed_refusal()`.
    #[must_use]
    #[deprecated(
        since = "0.202.0",
        note = "use session.fonts().embed_refusal(); forwarder: gui"
    )]
    pub fn embed_refusal(&self) -> Option<EditError> {
        self.fonts().embed_refusal()
    }

    /// Deprecated: use `session.fonts_mut().embed_fonts(..)`.
    #[deprecated(
        since = "0.202.0",
        note = "use session.fonts_mut().embed_fonts(..); forwarder: gui"
    )]
    pub fn embed_fonts(&mut self, request: &EmbedRequest) -> Result<EmbedPlan, EditError> {
        self.fonts_mut().embed_fonts(request)
    }
}
