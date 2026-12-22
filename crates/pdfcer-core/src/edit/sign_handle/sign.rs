//! Signing the document, with or without a signature time-stamp, and adding a document time-stamp.

use super::SigningMut;
use pdfcer_edit_error::apply_error;
use crate::edit::*;

impl SigningMut<'_> {
    /// **Sign the document** — PAdES B-B (or `adbe.pkcs7.detached`) with any
    /// [`crate::sign::Signer`], as an incremental update, and return the signed
    /// bytes (ISO 32000-1 §12.8, ETSI EN 319 142-1).
    ///
    /// In order (`iso32000__ref__signature_creation.md` `SC-2`):
    ///
    /// 1. **Guards**, each a named refusal: a signing time that is not a PDF
    ///    date; a pending deferred redaction; an encrypted document; a base
    ///    loaded via cross-reference recovery (decision 013); a certification
    ///    whose `/DocMDP` `/P` is 1; a colliding field name; a page out of range.
    /// 2. **Stages** the `/FT /Sig` field (a merged widget, `/Rect [0 0 0 0]`
    ///    when invisible — `SC-4`) in `/AcroForm /Fields` with **`/SigFlags 3`**
    ///    (`SC-5`), and the signature dictionary (Table 252) with **no `/Cert`**
    ///    (PAdES `PB-N1`), a `/ByteRange` of fixed-width sentinels and a
    ///    `/Contents` of `reserve` zero bytes — one undoable
    ///    [`CommandKind::AddSignatureField`].
    /// 3. **Serialises** an incremental update (`SC-7`) with `options`.
    /// 4. **Patches `/ByteRange`** to `[0 a b len−b]` (`SC-3`), digests the two
    ///    spans, builds the CMS and back-patches it into the hole — same-length
    ///    overwrites only.
    /// 5. **Self-verifies** with [`crate::signature_verify`]: anything but
    ///    `Integrity::Verified` with full coverage is a refusal, and no bytes are
    ///    returned.
    ///
    /// **The returned bytes are the document; the session is not.** The session
    /// holds the placeholder, not the signature: to keep editing, re-open the
    /// returned bytes (`Document::from_bytes`) so later edits append after it.
    ///
    /// **Disclosure (rule 4).** The signing time, name, reason, location and
    /// contact are written verbatim. The report states what was written: `/M`,
    /// the signer's subject and serial, SubFilter, algorithm, byte range, CMS
    /// size against the reservation, and the PAdES level produced (`PC-12`). A
    /// visible signature's appearance is a thin frame plus the signer CN, date
    /// and reason/location in Helvetica, shrunk to fit
    /// (`SignReport::appearance_lines`); a rectangle too small for them is
    /// refused (`SignApplyError::AppearanceOverflow`) before anything is staged.
    ///
    /// # Errors
    ///
    /// Every [`crate::sign::apply::SignApplyError`] variant; see each.
    pub fn sign(
        &mut self,
        signer: &dyn crate::sign::Signer,
        request: &crate::sign::apply::SignRequest,
        options: &SaveOptions,
    ) -> Result<(Vec<u8>, crate::sign::apply::SignReport), crate::sign::apply::SignApplyError> {
        pdfcer_sign::verbs::sign(self.session, signer, None, request, options).map_err(apply_error)
    }

    /// [`sign`](Self::sign), plus an RFC 3161 **signature time-stamp** from
    /// `authority` — PAdES **B-T** (`security__rfc3161_timestamp.md`
    /// `TS-5`/`TS-6`).
    ///
    /// The `SignerInfo.signature` value is hashed and sent in a `TimeStampReq`
    /// with a random nonce and `certReq` TRUE. The answer is checked before
    /// embedding (`TS-10`): status granted, imprint and nonce echoed, a TSA
    /// certificate with a critical `id-kp-timeStamping` EKU, and a valid TSA
    /// signature. The token becomes the unsigned attribute `id-aa-timeStampToken`
    /// and shares the `/Contents` reservation (`TS-9`); raise `request.reserve`
    /// for a long TSA chain.
    ///
    /// # Errors
    ///
    /// Everything [`sign`](Self::sign) refuses, plus
    /// [`SignApplyError::Timestamp`](crate::sign::apply::SignApplyError::Timestamp)
    /// naming what failed — never a B-B result in place of the B-T asked for.
    pub fn sign_with_timestamp(
        &mut self,
        signer: &dyn crate::sign::Signer,
        authority: &dyn crate::sign::timestamp::TimestampAuthority,
        request: &crate::sign::apply::SignRequest,
        options: &SaveOptions,
    ) -> Result<(Vec<u8>, crate::sign::apply::SignReport), crate::sign::apply::SignApplyError> {
        pdfcer_sign::verbs::sign(self.session, signer, Some(authority), request, options)
            .map_err(apply_error)
    }

    /// Add a **document time-stamp** — PAdES **B-LTA**'s archive stamp (ETSI EN
    /// 319 142-1 §5.4.3 requirements w–y; ISO 32000-2 §12.8.5).
    ///
    /// One incremental update appends an invisible field whose `/V` is
    /// `/Type /DocTimeStamp /SubFilter /ETSI.RFC3161`, with a `/ByteRange` over
    /// the whole file and a `/Contents` holding the TSA's `TimeStampToken` over
    /// those ranges, and none of `/M` `/Name` `/Reason` `/Location` `/Reference`
    /// `/Changes` (Table 255). The token is checked as for
    /// [`sign_with_timestamp`](Self::sign_with_timestamp), and the result must
    /// self-verify with coverage to end of file.
    ///
    /// Allowed on a certified document at any `P` (§12.8.5). Run
    /// [`add_validation_material`](Self::add_validation_material) first
    /// (requirement x); the report says `B-LTA` only when a signature and a
    /// `/DSS` were already present, and never checks the DSS is complete. As
    /// with [`sign`](Self::sign), re-open the returned bytes to keep editing.
    ///
    /// # Errors
    ///
    /// [`SignApplyError::RedactionPending`](crate::sign::apply::SignApplyError::RedactionPending),
    /// `Encrypted`, `RecoveredBase`, `FieldNameTaken`, `PageOutOfRange` (a
    /// document with no page), `ReservationTooSmall`, `Timestamp(…)` and
    /// `SelfVerificationFailed`.
    pub fn add_document_timestamp(
        &mut self,
        authority: &dyn crate::sign::timestamp::TimestampAuthority,
        request: &crate::sign::timestamp::DocTimestampRequest,
        options: &SaveOptions,
    ) -> Result<
        (Vec<u8>, crate::sign::timestamp::DocTimestampReport),
        crate::sign::apply::SignApplyError,
    > {
        pdfcer_sign::verbs::add_document_timestamp(self.session, authority, request, options)
            .map_err(apply_error)
    }
}
