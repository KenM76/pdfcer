//! Replace a text markup's `/QuadPoints` and re-bake its appearance: the
//! drag-an-end-grip gesture on a Highlight, Underline, StrikeOut or Squiggly.

use super::*;
use crate::verbs::markup_respan::{TextMarkupRespan, respan_text_markup};
use pdfcer_forms::annot_author::Quad;

impl<H: AnnotHost> AnnotationsMut<'_, H> {
    /// Replace a text markup's `/QuadPoints` with `quads` and re-bake its
    /// appearance, keeping colour, opacity, `/Contents`, replies and object
    /// identity (§12.5.6.10). One undo entry,
    /// [`crate::edit::CommandKind::RespanTextMarkup`].
    ///
    /// `quads` are in unrotated page space, y-up, one per line of covered
    /// text — the same quads a shell passes to `add_markup` when it creates
    /// a markup from a character selection, so a re-span from a new
    /// character span is "compute the span's quads, pass them here". They
    /// are written in the session's [`crate::edit::EditSession::quad_point_order`].
    ///
    /// `/M` is rewritten only when `modified` is `Some`; pdfcer reads no
    /// clock.
    ///
    /// # Errors
    ///
    /// - [`EditError::TextMarkupVerbOnOther`] — not a Highlight, Underline,
    ///   StrikeOut or Squiggly.
    /// - [`EditError::EmptyGeometry`] — `quads` is empty.
    /// - [`EditError::AnnotationVertexNotPlaceable`] — a non-finite corner.
    /// - [`EditError::AnnotationLocked`] — Table 165 bit 8 forbids changing
    ///   position and size. LockedContents (bit 10) does not refuse.
    /// - [`EditError::AnnotationNotFound`], [`EditError::DocumentEncrypted`],
    ///   [`EditError::CertificationForbidsChange`],
    ///   [`EditError::ObjectCreationWouldExposeHiddenObjects`],
    ///   [`EditError::ObjectNumbersExhausted`], [`EditError::NotADictionary`],
    ///   [`EditError::MarkupSpec`] — as for [`crate::edit::AnnotationShapesMut::reshape_annotation`].
    pub fn respan_text_markup(
        &mut self,
        annot_id: ObjId,
        quads: &[Quad],
        modified: Option<&str>,
    ) -> Result<TextMarkupRespan, H::Error> {
        let order = self.session.quad_point_order();
        respan_text_markup(self.session, order, annot_id, quads, modified).map_err(Into::into)
    }
}
