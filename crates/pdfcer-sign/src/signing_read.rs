//! The read-only signature handle, generic over the session that hosts it
//! (`pdfcer_core::edit::Signing` is this over `EditSession`).

use crate::signature::{SaveMode, SignatureCensus, SignatureImpact, census, impact_of};
use pdfcer_session::apply::SessionHost;
use pdfcer_session::save::changes_structure;

/// Read-only signature queries; a `Copy` borrow of the host.
#[derive(Debug)]
pub struct Signing<'a, H> {
    session: &'a H,
}

impl<H> Clone for Signing<'_, H> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<H> Copy for Signing<'_, H> {}

impl<'a, H> Signing<'a, H> {
    /// The signature queries over `session`.
    pub const fn new(session: &'a H) -> Self {
        Self { session }
    }
}

impl<H: SessionHost> Signing<'_, H> {
    /// What saving right now would do to the document's signatures.
    ///
    /// The answer differs by `mode` ([`impact_of`]). Ask **immediately before
    /// Save**: the dirty set is a diff computed at save time (§11.1). Never
    /// render [`SignatureImpact::ByteRangePreserved`] alone as "still valid" —
    /// see [`crate::signature`].
    #[must_use]
    pub fn signature_impact_of_save(self, mode: SaveMode) -> SignatureImpact {
        let core = self.session.core();
        impact_of(&census(core), mode, changes_structure(core))
    }

    /// A census of the signatures the open document carries.
    #[must_use]
    pub fn signature_census(self) -> SignatureCensus {
        census(self.session.core())
    }
}
