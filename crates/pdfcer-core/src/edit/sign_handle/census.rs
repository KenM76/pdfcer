//! What the open document's signatures are, and what a save would do to them.

use super::Signing;
use crate::edit::*;

impl<'a> Signing<'a> {
    /// What saving right now would do to the document's signatures.
    ///
    /// The answer differs by `mode` ([`pdfcer_sign::signature::impact_of`]). Ask
    /// **immediately before Save**: the dirty set is a diff computed at save time
    /// (§11.1). Never render [`SignatureImpact::ByteRangePreserved`] alone as
    /// "still valid" — see [`pdfcer_sign::signature`].
    #[must_use]
    pub fn signature_impact_of_save(self, mode: SaveMode) -> SignatureImpact {
        impact_of(
            &census(&self.session.graph()),
            mode,
            self.session.changes_structure(),
        )
    }

    /// A census of the signatures the open document carries.
    #[must_use]
    pub fn signature_census(self) -> SignatureCensus {
        census(&self.session.graph())
    }
}
