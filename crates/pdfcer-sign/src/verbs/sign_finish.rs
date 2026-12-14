//! After the update is committed: serialise it, patch `/ByteRange`, digest,
//! build the CMS, back-patch it into the hole and self-verify.

use pdfcer_model::object::ObjId;
use pdfcer_model::writer::SaveOptions;
use pdfcer_session::session::SessionCore;

use super::reuse::ReusedSigField;
use super::{SignHost, SignVerbError};
use crate::sign::apply::{self, SignApplyError, SignReport, SignReportParts, SignRequest};
use crate::sign::timestamp::{self as ts, TimestampAuthority, TimestampError};
use crate::sign::{SignatureAlgorithm, Signer};
use crate::signature_verify::{self, Integrity};

/// What staging the signature left for the finishing steps.
pub(super) struct Staged {
    pub(super) sig_id: ObjId,
    pub(super) field_name: String,
    pub(super) algorithm: SignatureAlgorithm,
    pub(super) prior_signatures: usize,
    pub(super) appearance_lines: Vec<String>,
    pub(super) appearance_image_drawn: bool,
    pub(super) reuse: Option<ReusedSigField>,
}

/// Steps 3–5 of signing: serialise, sign the byte ranges, self-verify.
pub(super) fn finish<H: SignHost + ?Sized>(
    host: &H,
    signer: &dyn Signer,
    authority: Option<&dyn TimestampAuthority>,
    request: &SignRequest,
    options: &SaveOptions,
    staged: Staged,
) -> Result<(Vec<u8>, SignReport), SignVerbError> {
    let (mut bytes, save) = host.to_incremental_bytes(options)?;
    let revision_start = host.core().base.bytes().len();
    let reserve = request.reserve.max(1);

    let hole = apply::locate_hole(&bytes, revision_start, staged.sig_id, reserve)?;
    let byte_range = apply::patch_byte_range(&mut bytes, hole);
    let digest = apply::digest_spans(&bytes, hole, staged.algorithm);
    let mut cms = crate::sign::cms_build::build(signer, staged.algorithm, &digest)?;
    let timestamp = match authority {
        None => None,
        Some(tsa) => {
            let value = ts::signature_value(&cms.der).ok_or(TimestampError::EmbedFailed)?;
            let hash = crate::cms::hash_for(staged.algorithm.digest_oid())
                .ok_or(TimestampError::Malformed("internal: unknown digest"))?;
            let query = ts::build_request(hash, &value)?;
            let response = tsa
                .time_stamp(&query.der)
                .map_err(TimestampError::Transport)?;
            let (token, info) = ts::accept_response(&response, &query)?;
            cms.der = ts::embed_token(&cms.der, &token).ok_or(TimestampError::EmbedFailed)?;
            Some(info)
        }
    };
    apply::back_patch(&mut bytes, hole, &cms.der)?;

    self_verify(
        host.core(),
        &bytes,
        &staged.field_name,
        "the signed bytes did not re-parse",
        &|found| format!("the verifier found {found} signature(s) but none named"),
    )?;

    let reuse = staged.reuse;
    Ok((
        bytes,
        SignReport::from(SignReportParts {
            field_name: staged.field_name,
            signature_id: staged.sig_id,
            sub_filter: request.sub_filter,
            algorithm: staged.algorithm,
            signer_subject: cms.signer_subject,
            signer_serial_hex: cms.signer_serial_hex,
            certificates: cms.certificates,
            byte_range,
            cms_bytes: cms.der.len(),
            reserved_bytes: reserve,
            signing_time: request.signing_time.clone(),
            pades_level: if timestamp.is_some() { "B-T" } else { "B-B" },
            timestamp,
            self_verified: true,
            prior_signatures: staged.prior_signatures,
            appearance_lines: staged.appearance_lines,
            appearance_image_drawn: staged.appearance_image_drawn,
            certification: request.certify,
            field_reused: reuse.is_some(),
            field_lock: reuse
                .as_ref()
                .and_then(|r| r.lock.as_ref())
                .map(apply::FieldLock::describe),
            notes: reuse.map(|r| r.notes).unwrap_or_default(),
            rc4_keystream_reused: save.rc4_keystream_reused,
        }),
    ))
}

/// Re-open `bytes` and require the signature in `field_name` to verify with
/// coverage to end of file; anything else is a refusal and no bytes leave.
///
/// `reparse_failed` is the lead of the refusal when the bytes do not
/// re-parse; `not_found` builds the lead of the refusal when no verdict names
/// the field, given how many signatures the verifier did find.
pub(super) fn self_verify(
    core: &SessionCore,
    bytes: &[u8],
    field_name: &str,
    reparse_failed: &str,
    not_found: &dyn Fn(usize) -> String,
) -> Result<(), SignApplyError> {
    let reparsed = core.base.reopen_appended(bytes.to_vec()).map_err(|e| {
        SignApplyError::SelfVerificationFailed {
            reason: format!("{reparse_failed}: {e}"),
        }
    })?;
    let verdicts = signature_verify::verify_all(&reparsed.view(), bytes);
    let ours = verdicts
        .iter()
        .find(|v| v.field_name.as_deref() == Some(field_name))
        .ok_or_else(|| SignApplyError::SelfVerificationFailed {
            reason: format!("{} {field_name:?}", not_found(verdicts.len())),
        })?;
    if !matches!(ours.integrity, Integrity::Verified { .. }) {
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
    Ok(())
}
