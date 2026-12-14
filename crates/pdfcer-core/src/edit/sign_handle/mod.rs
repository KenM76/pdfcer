//! The digital-signature feature handle: the signature census and save
//! impact, signing, time-stamping and long-term validation material,
//! reached as `session.signing()` (queries) or `session.signing_mut()`
//! (signing saves and edits); `signing` collides with no other
//! [`EditSession`] method. Behaviour, including the byte-identical
//! incremental save signatures depend on (`ARCHITECTURE.md` §5), is that
//! of the session verbs replaced, whose `#[deprecated]` forwarders go when
//! `pdfcer-gui` reports the migration (decision 234 item 3a).

mod census;
#[cfg(feature = "signing")]
mod error;
#[cfg(feature = "signing")]
mod host;
#[cfg(feature = "signing")]
mod ltv;
#[cfg(feature = "signing")]
mod sign;

use crate::edit::*;

/// Read-only signature queries; a `Copy` borrow from [`EditSession::signing`].
#[derive(Debug, Clone, Copy)]
pub struct Signing<'a> {
    pub(in crate::edit) session: &'a EditSession,
}

/// Signing and validation-material edits, from [`EditSession::signing_mut`].
#[cfg(feature = "signing")]
#[derive(Debug)]
pub struct SigningMut<'a> {
    pub(in crate::edit) session: &'a mut EditSession,
}

impl EditSession {
    /// The signature queries of this session.
    pub const fn signing(&self) -> Signing<'_> {
        Signing { session: self }
    }

    /// The signing edits of this session.
    #[cfg(feature = "signing")]
    pub const fn signing_mut(&mut self) -> SigningMut<'_> {
        SigningMut { session: self }
    }
}

// Deprecated forwarders: counted by `tools/check-forwarders.py`, not by the
// type-size gate.
impl EditSession {
    /// Forwarder for [`Signing::signature_impact_of_save`].
    #[deprecated(
        since = "0.194.0",
        note = "use `signing().signature_impact_of_save`; forwarder: gui"
    )]
    pub fn signature_impact_of_save(&self, mode: SaveMode) -> SignatureImpact {
        self.signing().signature_impact_of_save(mode)
    }

    /// Forwarder for [`Signing::signature_census`].
    #[deprecated(
        since = "0.194.0",
        note = "use `signing().signature_census`; forwarder: gui"
    )]
    pub fn signature_census(&self) -> SignatureCensus {
        self.signing().signature_census()
    }

    #[cfg(feature = "signing")]
    /// Forwarder for [`SigningMut::add_validation_material`].
    #[deprecated(
        since = "0.194.0",
        note = "use `signing_mut().add_validation_material`; forwarder: gui"
    )]
    pub fn add_validation_material(
        &mut self,
        material: &ValidationMaterial,
    ) -> Result<DssReport, EditError> {
        self.signing_mut().add_validation_material(material)
    }

    #[cfg(feature = "signing")]
    /// Forwarder for [`SigningMut::sign`].
    #[deprecated(since = "0.194.0", note = "use `signing_mut().sign`; forwarder: gui")]
    pub fn sign(
        &mut self,
        signer: &dyn crate::sign::Signer,
        request: &crate::sign::apply::SignRequest,
        options: &SaveOptions,
    ) -> Result<(Vec<u8>, crate::sign::apply::SignReport), crate::sign::apply::SignApplyError> {
        self.signing_mut().sign(signer, request, options)
    }

    #[cfg(feature = "signing")]
    /// Forwarder for [`SigningMut::sign_with_timestamp`].
    #[deprecated(
        since = "0.194.0",
        note = "use `signing_mut().sign_with_timestamp`; forwarder: gui"
    )]
    pub fn sign_with_timestamp(
        &mut self,
        signer: &dyn crate::sign::Signer,
        authority: &dyn crate::sign::timestamp::TimestampAuthority,
        request: &crate::sign::apply::SignRequest,
        options: &SaveOptions,
    ) -> Result<(Vec<u8>, crate::sign::apply::SignReport), crate::sign::apply::SignApplyError> {
        self.signing_mut()
            .sign_with_timestamp(signer, authority, request, options)
    }

    #[cfg(feature = "signing")]
    /// Forwarder for [`SigningMut::add_document_timestamp`].
    #[deprecated(
        since = "0.194.0",
        note = "use `signing_mut().add_document_timestamp`; forwarder: gui"
    )]
    pub fn add_document_timestamp(
        &mut self,
        authority: &dyn crate::sign::timestamp::TimestampAuthority,
        request: &crate::sign::timestamp::DocTimestampRequest,
        options: &SaveOptions,
    ) -> Result<
        (Vec<u8>, crate::sign::timestamp::DocTimestampReport),
        crate::sign::apply::SignApplyError,
    > {
        self.signing_mut()
            .add_document_timestamp(authority, request, options)
    }
}

/// Lets `?` carry an edit-layer error out of a sign verb; the variant boxes
/// it because `SignApplyError` lives below the edit session (pdfcer-sign).
#[cfg(feature = "signing")]
impl From<super::EditError> for crate::sign::apply::SignApplyError {
    fn from(e: super::EditError) -> Self {
        Self::Edit(Box::new(e))
    }
}
