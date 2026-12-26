//! Writing a derived look as a real `/AP` for markups that have none.

use super::*;
use crate::verbs::bake_appearances::{BakeAppearancesOutcome, bake_missing_appearances};
use pdfcer_forms::annot_author::FreeTextC;

impl<H: AnnotHost> AnnotationsMut<'_, H> {
    /// Write the look pdfcer draws for an `/AP`-less markup annotation (Ink,
    /// Highlight, Underline, StrikeOut, Squiggly, Square, Circle, Polygon,
    /// PolyLine, Line, FreeText) into the file as its `/AP /N`, for a
    /// consumer that does not draw such annotations itself. One undo entry.
    ///
    /// The look is `pdfcer_forms::annot_author::derive_appearance`'s, the one
    /// `pdfcer-render` paints without this verb, so a page renders the same
    /// before and after. Every key the file had is kept; `/AP` is added, and
    /// `/Rect` changes only when the look extends past it
    /// (`BakedAppearance::rect_changed`), because ISO 32000-1 §12.5.5 maps
    /// the appearance's `/BBox` onto `/Rect`. Only annotations with no `/AP
    /// /N` at all are touched; a pdf dimension, a callout and anything else
    /// the derivation declines, and a locked annotation (Table 165 bit 8),
    /// are reported in [`BakeAppearancesOutcome::skipped`]. Nothing to bake
    /// commits nothing.
    ///
    /// # Errors
    ///
    /// `DocumentEncrypted` (no annotate permission), the certification gate,
    /// `ObjectCreationWouldExposeHiddenObjects` when there is something to
    /// bake, `ObjectNumbersExhausted`, and page-tree errors.
    pub fn bake_missing_appearances(
        &mut self,
        free_text_c: FreeTextC,
    ) -> Result<BakeAppearancesOutcome, H::Error> {
        Ok(bake_missing_appearances(&mut *self.session, free_text_c)?)
    }
}
