//! Saving a document that was opened without its password.
//!
//! ISO 32000-1 §7.6.5 lets a document leave its strings and streams
//! unencrypted (`/StmF` and `/StrF` `/Identity`) and encrypt only its
//! embedded files (`/EFF`, or a stream's own `/Crypt` filter). pdfcer opens
//! that without a password and holds no key, so a save can neither produce
//! ciphertext nor re-create any it loses. The contract here:
//!
//! - nothing a locked stream is made of is written again: the stream is not
//!   in the dirty set, so the append leaves its bytes, its object number and
//!   its generation as stored (§7.6.2 Algorithm 1 keys an RC4 or AESV2
//!   object on both; §7.5.6 keeps the earlier revision whole);
//! - `/Encrypt` and the first `/ID` element reach the new trailer unchanged
//!   (Table 15; §7.6.3.3 Algorithm 2 step (e) derives the key from `ID[0]`);
//! - every appended string and stream is one the document's crypt filters
//!   leave in the clear, so another reader does not decrypt what pdfcer
//!   wrote as plaintext. An embedded file stream is the one class `/EFF`
//!   claims; it is written only under its own `/Identity` crypt filter,
//!   which §7.6.5 provides "to allow specific streams ... to be unencrypted
//!   in an otherwise encrypted document" and Table 20 exempts from `/EFF`;
//! - a new embedded file is therefore stored unencrypted, and the save
//!   names each one in [`KeylessSave::unencrypted_attachments`] whenever it
//!   writes one. [`UnencryptedAttachments::Refuse`] refuses it instead.

use std::collections::{BTreeMap, HashSet};

use crate::crypto::Cipher;
use crate::crypto::crypt_filter::{
    embedded_file_refs, explicit_crypt_name, is_embedded_file, mark_locked,
};
use crate::document::{Document, DocumentEncryption};
use crate::object::{Dict, ObjId, Object};
use crate::reach::collect_references;

use super::{DirtySet, KeylessSave, UnencryptedAttachments, WriteError};

/// What a keyless append writes differently, and what it reports.
#[derive(Debug, Default)]
pub(super) struct Plan {
    /// The disclosure for [`super::SaveReport::keyless`].
    pub(super) report: KeylessSave,
    /// Embedded file streams to write with a leading `/Identity` crypt
    /// filter in place of the dirty set's value.
    pub(super) marked: BTreeMap<ObjId, Object>,
}

/// The encryption state of a document opened without its key.
fn keyless(doc: &Document) -> Option<&DocumentEncryption> {
    doc.encryption().filter(|enc| !enc.has_key())
}

/// The report of a save of `doc` that changes nothing: the keyless account
/// when it was opened without its key.
pub(super) fn untouched(doc: &Document) -> Option<KeylessSave> {
    keyless(doc).map(|enc| KeylessSave {
        locked_carried: enc.locked_streams().len(),
        ..KeylessSave::default()
    })
}

/// [`plan`] for a document opened without its key; `None` for any other.
///
/// # Errors
///
/// Everything [`plan`] raises.
pub(super) fn plan_for(doc: &Document, dirty: &DirtySet) -> Result<Option<Plan>, WriteError> {
    keyless(doc).map(|enc| plan(doc, enc, dirty)).transpose()
}

/// Check that `dirty` can be appended to `doc` without its key, and plan it.
///
/// # Errors
///
/// - [`WriteError::EncryptionKeyUnavailable`] when the document encrypts
///   strings or ordinary streams, when the `/Encrypt` dictionary is edited,
///   when an edited stream names a real crypt filter, or when an existing
///   plaintext stream would become an embedded file;
/// - [`WriteError::LockedStreamChanged`] when a locked stream is edited,
///   re-emitted, or stays referenced after losing the reference that makes
///   it an embedded file (one left unreferenced counts as removed);
/// - [`WriteError::AttachmentKeyUnavailable`] for a new embedded file under
///   [`UnencryptedAttachments::Refuse`].
fn plan(doc: &Document, enc: &DocumentEncryption, dirty: &DirtySet) -> Result<Plan, WriteError> {
    let config = &enc.config;
    if config.stream_cipher != Cipher::None || config.string_cipher != Cipher::None {
        return Err(WriteError::EncryptionKeyUnavailable);
    }
    if let Some(number) = enc.encrypt_dict_id()
        && dirty.iter().any(|id| id.num == number)
    {
        return Err(WriteError::EncryptionKeyUnavailable);
    }
    let routes = Routes::read(doc, dirty);
    let mut plan = Plan::default();
    for &id in enc.locked_streams() {
        if dirty.is_deleted(id) {
            plan.report.locked_removed += 1;
        } else if dirty.contains(id) {
            return Err(WriteError::LockedStreamChanged { id });
        } else if routes.dropped(id) {
            // Unreferenced, the stream is read by nobody; still referenced,
            // it would be read as something other than an embedded file.
            if Routes::still_referenced(doc, dirty, id) {
                return Err(WriteError::LockedStreamChanged { id });
            }
            plan.report.locked_removed += 1;
        } else {
            plan.report.locked_carried += 1;
        }
    }
    if routes.adopts_stored_stream(doc, dirty) {
        return Err(WriteError::EncryptionKeyUnavailable);
    }
    for id in dirty.iter() {
        if let Some(Object::Stream(stream)) = dirty.replacement(id) {
            let fresh = !routes.stored_clear_file(doc, enc, id);
            match explicit_crypt_name(&stream.dict) {
                Some(name) if name != b"Identity" => {
                    return Err(WriteError::EncryptionKeyUnavailable);
                }
                Some(_) if !routes.is_file(id, &stream.dict) => {}
                Some(_) => admit(enc, id, fresh, &mut plan)?,
                None if !routes.is_file(id, &stream.dict) => {}
                None => {
                    admit(enc, id, fresh, &mut plan)?;
                    if config.embedded_file_cipher != Cipher::None {
                        let mut marked = stream.clone();
                        mark_locked(&mut marked.dict, b"Identity");
                        plan.marked.insert(id, Object::Stream(marked));
                    }
                }
            }
        }
    }
    Ok(plan)
}

/// Record a new plaintext embedded file stream for the disclosure, or
/// refuse it under [`UnencryptedAttachments::Refuse`]. `fresh` is `false`
/// for a stream the file already stored unencrypted, which stays as it was
/// under any policy and is not reported.
fn admit(
    enc: &DocumentEncryption,
    id: ObjId,
    fresh: bool,
    plan: &mut Plan,
) -> Result<(), WriteError> {
    if !fresh {
        return Ok(());
    }
    if enc.unencrypted_attachments() == UnencryptedAttachments::Refuse {
        return Err(WriteError::AttachmentKeyUnavailable { id });
    }
    plan.report.unencrypted_attachments.push(id);
    Ok(())
}

/// Refuse a full rewrite of a document that is still encrypted: its stored
/// objects are ciphertext, and a keyless open cannot even re-encrypt them.
///
/// # Errors
///
/// [`WriteError::KeylessFullRewriteRefused`] when `doc` was opened without
/// its key, [`WriteError::EncryptedSaveUnsupported`] for any other
/// encrypted document.
pub(super) fn refuse_full_rewrite(doc: &Document) -> Result<(), WriteError> {
    match doc.encryption() {
        Some(enc) if !enc.has_key() => Err(WriteError::KeylessFullRewriteRefused),
        Some(_) => Err(WriteError::EncryptedSaveUnsupported),
        None => Ok(()),
    }
}

/// Check, for a keyless save (`plan` is `Some`), that the appended section's
/// trailer still carries the base's `/Encrypt`
/// and first `/ID` element (Table 15; §7.6.3.3 Algorithm 2 step (e)).
///
/// # Errors
///
/// [`WriteError::EncryptionKeyUnavailable`] when either differs.
pub(super) fn check_trailer(
    plan: Option<&Plan>,
    doc: &Document,
    trailer: &Dict,
) -> Result<(), WriteError> {
    if plan.is_none() {
        return Ok(());
    }
    let first_id = |t: &Dict| match t.get(b"ID") {
        Some(Object::Array(items)) => items.first().cloned(),
        _ => None,
    };
    let base = doc.trailer();
    if base.get(b"Encrypt") == trailer.get(b"Encrypt") && first_id(base) == first_id(trailer) {
        Ok(())
    } else {
        Err(WriteError::EncryptionKeyUnavailable)
    }
}

/// Which objects `/EF` and `/RF` entries route to the embedded-file crypt
/// filter (§7.6.5), in the stored file and after the edit.
struct Routes {
    stored: HashSet<ObjId>,
    edited: HashSet<ObjId>,
}

impl Routes {
    fn read(doc: &Document, dirty: &DirtySet) -> Self {
        let mut stored = HashSet::new();
        let mut edited = HashSet::new();
        for io in doc.objects() {
            embedded_file_refs(&io.value, &mut stored);
            if !dirty.is_deleted(io.id) && dirty.replacement(io.id).is_none() {
                embedded_file_refs(&io.value, &mut edited);
            }
        }
        for id in dirty.iter() {
            if let Some(value) = dirty.replacement(id) {
                embedded_file_refs(value, &mut edited);
            }
        }
        Self { stored, edited }
    }

    /// Whether the edit removed the reference that made `id` an embedded file.
    fn dropped(&self, id: ObjId) -> bool {
        self.stored.contains(&id) && !self.edited.contains(&id)
    }

    /// Whether any object of the edited document still refers to `id`.
    fn still_referenced(doc: &Document, dirty: &DirtySet, id: ObjId) -> bool {
        let mut refs = Vec::new();
        for io in doc.objects() {
            if !dirty.is_deleted(io.id) && dirty.replacement(io.id).is_none() {
                collect_references(&io.value, false, 0, &mut refs);
            }
        }
        for edited in dirty.iter() {
            if let Some(value) = dirty.replacement(edited) {
                collect_references(value, false, 0, &mut refs);
            }
        }
        refs.contains(&id)
    }

    /// Whether `dict`, written as object `id`, is an embedded file stream.
    fn is_file(&self, id: ObjId, dict: &Dict) -> bool {
        is_embedded_file(id, dict, &self.edited)
    }

    /// Whether the stored file holds `id` as an embedded file stream that is
    /// not locked: one its own `/Identity` crypt filter left in the clear.
    fn stored_clear_file(&self, doc: &Document, enc: &DocumentEncryption, id: ObjId) -> bool {
        let stored = matches!(doc.get(id).map(|io| &io.value), Some(Object::Stream(s))
            if is_embedded_file(id, &s.dict, &self.stored));
        stored && !enc.locked_streams().contains(&id)
    }

    /// Whether the edit makes an embedded file of a stream it does not
    /// rewrite: the stored plaintext would then fall under `/EFF`.
    fn adopts_stored_stream(&self, doc: &Document, dirty: &DirtySet) -> bool {
        self.edited.difference(&self.stored).any(|&id| {
            let rewritten = matches!(dirty.replacement(id), Some(Object::Stream(_)));
            let stored = matches!(doc.get(id).map(|io| &io.value), Some(Object::Stream(s))
                if !is_embedded_file(id, &s.dict, &self.stored));
            stored && !rewritten
        })
    }
}
