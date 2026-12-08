//! Signing the document, with or without a signature time-stamp, and adding a document time-stamp.

use super::SigningMut;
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
        self.session.sign_impl(signer, None, request, options)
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
        self.session
            .sign_impl(signer, Some(authority), request, options)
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
        let this = &mut *self.session;
        use crate::sign::apply::{self as apply, SignApplyError};
        use crate::sign::timestamp::{self as ts, TimestampError};

        if this.redaction_pending {
            return Err(SignApplyError::RedactionPending);
        }
        if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::ModifyContents]) {
            return Err(SignApplyError::Encrypted);
        }
        if this.core.base.loaded_via_recovery() {
            return Err(SignApplyError::RecoveredBase);
        }
        let prior_signatures = census(&this.graph()).signatures;
        let dss_present = this
            .graph()
            .catalog_dict()
            .is_some_and(|c| c.contains_key(b"DSS"));

        let existing: Vec<String> = forms::parse_acroform(&this.graph())
            .map(|f| {
                f.fields
                    .into_iter()
                    .map(|x| x.fully_qualified_name)
                    .collect()
            })
            .unwrap_or_default();
        let field_name = match &request.field_name {
            Some(n) if existing.contains(n) => {
                return Err(SignApplyError::FieldNameTaken { name: n.clone() });
            }
            Some(n) => {
                reject_dotted_partial(n).map_err(SignApplyError::from)?;
                n.clone()
            }
            None => (1usize..)
                .map(|i| format!("Signature{i}"))
                .find(|c| !existing.contains(c))
                .unwrap_or_default(),
        };
        let slots = this.page_slots().map_err(EditError::from)?;
        let page_id = slots
            .first()
            .map(|s| s.id)
            .ok_or(SignApplyError::PageOutOfRange { page: 0, count: 0 })?;

        let reserve = request.reserve.max(1);
        let sig_id = ObjId::new(this.alloc_number()?, 0);
        let field_id = ObjId::new(this.alloc_number()?, 0);
        let mut sig = Dict::new();
        sig.insert(
            Name::from(b"Type"),
            Object::Name(Name::from(b"DocTimeStamp")),
        );
        sig.insert(
            Name::from(b"Filter"),
            Object::Name(Name::from(b"Adobe.PPKLite")),
        );
        sig.insert(
            Name::from(b"SubFilter"),
            Object::Name(Name::from(b"ETSI.RFC3161")),
        );
        sig.insert(
            Name::from(b"ByteRange"),
            Object::Array(vec![
                Object::Integer(0),
                Object::Integer(apply::BYTE_RANGE_SENTINEL),
                Object::Integer(apply::BYTE_RANGE_SENTINEL),
                Object::Integer(apply::BYTE_RANGE_SENTINEL),
            ]),
        );
        sig.insert(Name::from(b"Contents"), Object::String(vec![0u8; reserve]));
        let mut field = Dict::new();
        field.insert(Name::from(b"Type"), Object::Name(Name::from(b"Annot")));
        field.insert(Name::from(b"Subtype"), Object::Name(Name::from(b"Widget")));
        field.insert(Name::from(b"FT"), Object::Name(Name::from(b"Sig")));
        field.insert(
            Name::from(b"T"),
            Object::String(encode_text_string(&field_name)),
        );
        field.insert(
            Name::from(b"Rect"),
            Object::Array(vec![Object::Real(0.0); 4]),
        );
        field.insert(Name::from(b"P"), Object::Reference(page_id));
        field.insert(Name::from(b"F"), Object::Integer(132)); // Hidden + Print (`SC-4`)
        field.insert(Name::from(b"V"), Object::Reference(sig_id));

        let mut objects = vec![
            ObjectWrite {
                id: sig_id,
                before: None,
                after: Some(Object::Dict(sig)),
            },
            ObjectWrite {
                id: field_id,
                before: None,
                after: Some(Object::Dict(field)),
            },
        ];
        objects.extend(this.annots_writes(page_id, field_id, &slots)?);
        let dr_fonts = this.dr_font_objects(&[])?;
        let (mut af_write, held) = this.acroform_register_write(field_id, &dr_fonts)?;
        if let Some(Object::Dict(d)) = &mut af_write.after {
            if let Some(Object::Dict(inline)) = d.get(b"AcroForm").cloned() {
                let mut inline = inline;
                inline.insert(Name::from(b"SigFlags"), Object::Integer(3));
                d.insert(Name::from(b"AcroForm"), Object::Dict(inline));
            } else {
                d.insert(Name::from(b"SigFlags"), Object::Integer(3));
            }
        }
        objects.push(af_write);
        objects.extend(held);
        this.commit(Command {
            kind: CommandKind::AddSignatureField,
            objects,
            removals: Vec::new(),
            trailer: None,
        });

        let (mut bytes, save) = this.to_incremental_bytes(options)?;
        let revision_start = this.core.base.bytes().len();
        let hole = apply::locate_hole(&bytes, revision_start, sig_id, reserve)?;
        let byte_range = apply::patch_byte_range(&mut bytes, hole);
        let covered = [
            bytes.get(..hole.start).unwrap_or(&[]),
            bytes.get(hole.end..).unwrap_or(&[]),
        ]
        .concat();
        let query = ts::build_request(request.digest.hash(), &covered)?;
        let response = authority
            .time_stamp(&query.der)
            .map_err(TimestampError::Transport)?;
        let (token, info) = ts::accept_response(&response, &query)?;
        apply::back_patch(&mut bytes, hole, &token)?;

        let reparsed = this.core.base.reopen_appended(bytes.clone()).map_err(|e| {
            SignApplyError::SelfVerificationFailed {
                reason: format!("the time-stamped bytes did not re-parse: {e}"),
            }
        })?;
        let verdicts = crate::signature_verify::verify_all(&reparsed.view(), &bytes);
        let ours = verdicts
            .iter()
            .find(|v| v.field_name.as_deref() == Some(field_name.as_str()))
            .ok_or_else(|| SignApplyError::SelfVerificationFailed {
                reason: format!("the verifier found no signature named {field_name:?}"),
            })?;
        if !matches!(
            ours.integrity,
            crate::signature_verify::Integrity::Verified { .. }
        ) {
            return Err(SignApplyError::SelfVerificationFailed {
                reason: format!("{:?}", ours.integrity),
            });
        }
        if !ours.coverage.covers_to_eof() {
            return Err(SignApplyError::SelfVerificationFailed {
                reason: format!(
                    "/ByteRange leaves {} uncovered byte(s) at the end of the file",
                    ours.coverage.uncovered_tail
                ),
            });
        }

        let pades_level = (prior_signatures > 0 && dss_present).then_some("B-LTA");
        let mut notes = Vec::new();
        notes.push(match (prior_signatures, dss_present) {
            (0, _) => "the document had no signature, so this stamp archives none; it is a valid document time-stamp, not a PAdES level".to_owned(),
            (_, false) => "no /DSS was present, so the earlier signatures carry no validation material under this stamp; add validation material (PAdES B-LT) before stamping for B-LTA".to_owned(),
            (n, true) => format!("B-LTA: {n} earlier signature(s) and a /DSS are covered; pdfcer did not check the DSS holds every certificate and revocation value they need (EN 319 142-1 requirement x)"),
        });
        Ok((
            bytes,
            ts::DocTimestampReport::from(ts::DocTimestampReportParts {
                field_name,
                signature_id: sig_id,
                byte_range,
                reserved_bytes: reserve,
                timestamp: info,
                prior_signatures,
                dss_present,
                pades_level,
                self_verified: true,
                notes,
                rc4_keystream_reused: save.rc4_keystream_reused,
            }),
        ))
    }
}
