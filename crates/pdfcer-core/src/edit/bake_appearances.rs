//! Writing a derived look as a real `/AP` for markup annotations that have
//! none (decision 203, the opt-in half; pdfcer-gui request G236).

use super::{EditError, EditSession};
#[cfg(doc)]
use pdfcer_forms::annot_author;
use pdfcer_forms::annot_author::FreeTextC;
pub use pdfcer_vector::verbs::bake_appearances::{
    BakeAppearancesOutcome, BakedAppearance, SkippedAppearance,
};

impl EditSession {
    /// Write the look pdfcer draws for an `/AP`-less markup annotation
    /// (Ink, Highlight, Underline, StrikeOut, Squiggly, Square, Circle,
    /// Polygon, PolyLine, Line, FreeText) into the file as its `/AP /N`, for
    /// a consumer that does not draw such annotations itself. One undo entry.
    ///
    /// The look is [`annot_author::derive_appearance`]'s — the one
    /// `pdfcer-render` paints without this verb — so a page renders the same
    /// before and after. Every key the file had is kept; `/AP` is added, and
    /// `/Rect` changes only when the look extends past it
    /// ([`BakedAppearance::rect_changed`]), because ISO 32000-1 §12.5.5 maps
    /// the appearance's `/BBox` onto `/Rect`. Only annotations with no `/AP
    /// /N` at all are touched; a pdf dimension, a callout and anything else
    /// [`annot_author::derive_appearance`] declines, and a locked annotation
    /// (Table 165 bit 8), are reported in
    /// [`BakeAppearancesOutcome::skipped`]. Nothing to bake commits nothing.
    ///
    /// # Errors
    ///
    /// [`EditError::DocumentEncrypted`] (no annotate permission), the
    /// certification gate, [`EditError::ObjectCreationWouldExposeHiddenObjects`]
    /// when there is something to bake, [`EditError::ObjectNumbersExhausted`],
    /// and page-tree errors.
    pub fn bake_missing_appearances(
        &mut self,
        free_text_c: FreeTextC,
    ) -> Result<BakeAppearancesOutcome, EditError> {
        Ok(pdfcer_vector::verbs::bake_appearances::bake_missing_appearances(self, free_text_c)?)
    }
}
