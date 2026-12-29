//! The three encryption save transforms. Not undoable edits: each returns the
//! rewritten bytes and leaves the session's undo history alone.

use std::sync::Arc;

use pdfcer_model::crypto::{self, AuthKind, encrypt as cenc};
use pdfcer_model::object::ObjId;
use pdfcer_model::writer::{self, EncryptParams, SaveOptions, SaveReport};
use pdfcer_session::apply::SessionHost;
use pdfcer_session::save::save_dirty_set;

use crate::{EncryptError, EncryptionSettings};

/// What the encryption verbs need to know that is not in the session core.
pub trait EncryptHost: SessionHost {
    /// Whether a deferred redaction is staged (the un-redacted content is
    /// still live in the session).
    fn redaction_pending(&self) -> bool;
    /// Whether the document carries any digital signature.
    fn has_signatures(&self) -> bool;
}

type Saved = Result<(Vec<u8>, SaveReport), EncryptError>;

fn refuse_if_redaction_pending<H: EncryptHost + ?Sized>(host: &H) -> Result<(), EncryptError> {
    if host.redaction_pending() {
        return Err(EncryptError::RedactionPending);
    }
    Ok(())
}

fn require_owner<H: EncryptHost + ?Sized>(host: &H) -> Result<(), EncryptError> {
    match host.core().base.encryption() {
        None => Err(EncryptError::NotEncrypted),
        Some(enc) if enc.auth != AuthKind::Owner => Err(EncryptError::NotOwner {
            opened_as: enc.auth,
        }),
        Some(_) => Ok(()),
    }
}

/// The object number a fresh `/Encrypt` dictionary is allocated at: one past
/// the highest number the base file defines or the session created.
fn encrypt_dict_number<H: EncryptHost + ?Sized>(host: &H) -> u32 {
    let core = host.core();
    let base_max = core.base.xref().iter().map(|(n, _)| n).max().unwrap_or(0);
    let state_max = core.state.keys().map(|id| id.num).max().unwrap_or(0);
    let del_max = core.deleted.iter().map(|id| id.num).max().unwrap_or(0);
    base_max.max(state_max).max(del_max).saturating_add(1)
}

fn encrypt_params<H: EncryptHost + ?Sized>(
    host: &H,
    settings: &EncryptionSettings,
) -> Result<EncryptParams, EncryptError> {
    let permissions = cenc::assemble_permissions(&settings.permissions);
    let built = cenc::build_aes256_r6(
        &settings.user_password,
        &settings.owner_password,
        permissions,
        settings.encrypt_metadata,
        settings.a13,
    )
    .map_err(EncryptError::Rng)?;
    let encrypt_dict = ObjId::new(encrypt_dict_number(host), 0);
    let id0 = crypto::rng::array::<16>().map_err(EncryptError::Rng)?;
    let id1 = crypto::rng::array::<16>().map_err(EncryptError::Rng)?;
    Ok(EncryptParams {
        file_key: built.file_key,
        encrypt_dict,
        encrypt_dict_value: built.encrypt_dict(),
        file_id: [id0.to_vec(), id1.to_vec()],
        encrypt_metadata: settings.encrypt_metadata,
    })
}

fn save_encrypted<H: EncryptHost + ?Sized>(
    host: &H,
    options: &SaveOptions,
    params: &EncryptParams,
) -> Saved {
    let dirty = save_dirty_set(host.core(), options.edited_stream_compression);
    writer::save_full_encrypted(&host.core().base, &dirty, options, params)
        .map_err(EncryptError::Write)
}

/// Workspace-internal body of `Output::set_encryption`.
///
/// # Errors
///
/// As that verb.
pub fn set_encryption<H: EncryptHost + ?Sized>(
    host: &H,
    settings: &EncryptionSettings,
    options: &SaveOptions,
) -> Saved {
    refuse_if_redaction_pending(host)?;
    if host.core().base.encryption().is_some() {
        return Err(EncryptError::AlreadyEncrypted);
    }
    if host.has_signatures() {
        return Err(EncryptError::SignedDocument);
    }
    let params = encrypt_params(host, settings)?;
    save_encrypted(host, options, &params)
}

/// Workspace-internal body of `OutputMut::set_permissions`.
///
/// # Errors
///
/// As that verb.
pub fn set_permissions<H: EncryptHost + ?Sized>(
    host: &mut H,
    settings: &EncryptionSettings,
    options: &SaveOptions,
) -> Saved {
    refuse_if_redaction_pending(host)?;
    require_owner(host)?;
    if host.has_signatures() {
        return Err(EncryptError::SignedDocument);
    }
    let params = encrypt_params(host, settings)?;
    // The base's objects are already decrypted in memory; dropping its
    // `/Encrypt` makes it a plaintext document, so `save_full_encrypted`'s
    // "already encrypted" refusal correctly passes.
    Arc::make_mut(&mut host.core_mut().base)
        .clear_encryption()
        .map_err(EncryptError::StreamLocked)?;
    save_encrypted(host, options, &params)
}

/// Workspace-internal body of `OutputMut::remove_encryption`.
///
/// # Errors
///
/// As that verb.
pub fn remove_encryption<H: EncryptHost + ?Sized>(host: &mut H, options: &SaveOptions) -> Saved {
    refuse_if_redaction_pending(host)?;
    require_owner(host)?;
    // Clear `/Encrypt` from both the base and the working trailer: clearing
    // only the base would let the save-time trailer diff re-add it as an
    // operator change.
    let core = host.core_mut();
    Arc::make_mut(&mut core.base)
        .clear_encryption()
        .map_err(EncryptError::StreamLocked)?;
    core.trailer.remove(b"Encrypt");
    let dirty = save_dirty_set(host.core(), options.edited_stream_compression);
    writer::save_full_decrypted(&host.core().base, &dirty, options).map_err(EncryptError::Write)
}
