//! Adding long-term validation material (PAdES B-LT) to the document security store.

use super::SigningMut;
use crate::edit::*;

impl SigningMut<'_> {
    /// **PAdES B-LT**: write supplied certificates, CRLs and OCSP responses into
    /// the catalog's `/DSS` (ETSI EN 319 142-1 §5.4.2.2; ISO 32000-2 §12.8.4.3).
    /// ONE undoable command; pdfcer-core fetches nothing.
    ///
    /// - Each blob becomes one stream in `/Certs`, `/CRLs` or `/OCSPs`; a bare
    ///   `BasicOCSPResponse` is wrapped ([`DssReport::ocsps_wrapped`]).
    /// - [`ValidationMaterial::include_signature_certificates`] (default) adds
    ///   every certificate in every signature's CMS.
    /// - Existing entries are kept (§5.4.1); duplicates are skipped and counted.
    ///   No `/VRI` is written (§6.3 v).
    ///
    /// Save **incrementally** so existing signatures keep verifying (DocMDP
    /// carve-out §5.4.2.3). Nothing new to write commits nothing.
    ///
    /// # Errors
    ///
    /// [`EditError::ValidationMaterialUnreadable`] (checked before anything is
    /// written), [`EditError::NoSignatureToValidate`],
    /// [`EditError::DssUnderNoChangesCertification`],
    /// [`EditError::DocumentEncrypted`],
    /// [`EditError::ObjectCreationWouldExposeHiddenObjects`],
    /// [`EditError::ObjectNumbersExhausted`], [`EditError::NotADictionary`].
    pub fn add_validation_material(
        &mut self,
        material: &ValidationMaterial,
    ) -> Result<DssReport, EditError> {
        Ok(pdfcer_sign::verbs::add_validation_material(
            self.session,
            material,
        )?)
    }
}
