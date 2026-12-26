//! Writing a derived look as a real `/AP` for markup annotations that have
//! none (decision 203, the opt-in half; pdfcer-gui request G236).

use super::{EditError, EditSession};
use pdfcer_forms::annot_author::FreeTextC;
pub use pdfcer_vector::verbs::bake_appearances::{
    BakeAppearancesOutcome, BakedAppearance, SkippedAppearance,
};

impl EditSession {
    /// Moved: `AnnotationsMut::bake_missing_appearances`.
    #[deprecated(
        since = "0.202.0",
        note = "use session.annotations_mut().bake_missing_appearances(..); forwarder: gui"
    )]
    pub fn bake_missing_appearances(
        &mut self,
        free_text_c: FreeTextC,
    ) -> Result<BakeAppearancesOutcome, EditError> {
        self.annotations_mut().bake_missing_appearances(free_text_c)
    }
}
