//! A loaded document's encryption state and the verbs that change it.

use super::*;

/// What a successfully-decrypted document was protected with.
///
/// Reported so the shells can tell the operator the document is encrypted,
/// which cipher, and what the author's permissions ask for. It is a
/// **disclosure**, not a gate: §7.6.3.1 states plainly that "there is nothing
/// inherent in PDF encryption that enforces the document permissions", so
/// anywhere pdfcer chooses to act on a permission bit it must say so (rule 4).
/// What decrypts a document on load: a password to authenticate, or an
/// already-recovered key carried from the document a save descends from.
#[derive(Clone, Copy)]
pub(super) enum Credential<'a> {
    Password(Option<&'a [u8]>),
    Reuse(&'a DocumentEncryption),
}

#[derive(Debug, Clone)]
pub struct DocumentEncryption {
    /// The parsed `/Encrypt` dictionary.
    pub config: crate::crypto::EncryptionConfig,
    /// Which password opened it. [`AuthKind::EmptyUser`] is the no-prompt
    /// case — the document had an empty user password, which every
    /// conforming reader tries silently before prompting — and also the
    /// keyless open ([`Self::has_key`] false), where no password was given.
    ///
    /// [`AuthKind::EmptyUser`]: crate::crypto::AuthKind::EmptyUser
    pub auth: crate::crypto::AuthKind,
    /// The Algorithm 3.13 `/Perms` verdict — **the only integrity check in
    /// PDF encryption**, and a `should`, not a `shall`.
    ///
    /// [`PermsCheck::NotApplicable`] for every `/R` ≤ 4 document, where the
    /// entry does not exist. That is the *ordinary* answer, not a failed
    /// check, and a front end must not render it as one.
    ///
    /// # Why it is here rather than acted on
    ///
    /// `/Perms` holds an encrypted copy of `/P` and `/EncryptMetadata`. The
    /// plaintext copies sit in the `/Encrypt` dictionary where anyone can edit
    /// them, with no integrity protection anywhere else in clause 7.6
    /// (**N7**). So a disagreement is the one signal PDF gives that a
    /// document's stated permissions are not the ones its encryptor recorded —
    /// and no clause says what to do about it.
    ///
    /// pdfcer reports it and **prefers neither value**:
    /// [`EncryptionConfig::permissions`] keeps returning the dictionary's
    /// `/P`, because that is what the file declares and what every other
    /// viewer shows, and this field carries the disagreement beside it.
    /// Silently substituting the decrypted copy would be pdfcer deciding, on an
    /// inference, what the operator is told — the exact shape project rule 4
    /// forbids. Refusing the document would reject files nothing else objects
    /// to, on the strength of a check the standard declines to require. See
    /// [`PermsCheck`]'s own docs (**T27**).
    ///
    /// [`PermsCheck`]: crate::crypto::PermsCheck
    /// [`PermsCheck::NotApplicable`]: crate::crypto::PermsCheck::NotApplicable
    /// [`EncryptionConfig::permissions`]: crate::crypto::EncryptionConfig::permissions
    pub perms: crate::crypto::PermsCheck,
    /// The recovered file key. Private: [`crate::writer::save_incremental`]
    /// encrypts appended objects with it (§7.6.2), so a save needs no second
    /// password prompt. Its `Debug` never prints the key. `None` for a
    /// keyless open ([`Self::has_key`]).
    pub(super) key: Option<crate::crypto::FileKey>,
    /// Streams still encrypted after load, sorted ([`Self::locked_streams`]).
    pub(super) locked: Vec<ObjId>,
    /// The object number of an indirect `/Encrypt` dictionary (`None` when it
    /// is direct in the trailer).
    pub(super) encrypt_dict_id: Option<u32>,
    /// The file's bytes before decryption. Decryption rewrites stream data in
    /// the document's buffer, so an append must start from these instead.
    pub(super) ciphertext: std::sync::Arc<[u8]>,
    /// Whether an append may keep an RC4 handler; see [`Document::set_rc4_append`].
    pub(super) rc4_append: crate::writer::Rc4Append,
    /// Whether a keyless save adds a new attachment unencrypted or refuses it; see
    /// [`Document::set_unencrypted_attachments`].
    pub(super) unencrypted_attachments: crate::writer::UnencryptedAttachments,
}

impl DocumentEncryption {
    /// The recovered file key an append encrypts under.
    pub(crate) fn file_key(&self) -> Option<&crate::crypto::FileKey> {
        self.key.as_ref()
    }

    /// Whether this open recovered the file key.
    ///
    /// `false` only for a document whose `/StmF` and `/StrF` are both
    /// `/Identity` — its pages and strings are not encrypted — opened without
    /// a password that authenticates: ISO 32000-1 §7.6.5 lets a document
    /// encrypt only its embedded files (`/EFF`), and those then stay locked
    /// ([`Self::locked_streams`]) while everything else reads normally. Such
    /// a document takes an edit and an incremental save that leave every
    /// locked stream alone ([`crate::writer::save_incremental`]); a full
    /// rewrite, a redaction and any change to its security need the password.
    #[must_use]
    pub fn has_key(&self) -> bool {
        self.key.is_some()
    }

    /// The streams whose bytes are still encrypted, sorted by id: embedded
    /// files under `/EFF` or their own `/Crypt` filter when [`Self::has_key`]
    /// is `false`, and any stream naming a crypt filter `/CF` does not define.
    /// Reading one fails with [`crate::crypto::StreamLocked`] (its `/Filter`
    /// begins with a `/Crypt` filter no decoder accepts; see
    /// [`crate::crypto::check_unlocked`]). Empty for an ordinary open.
    #[must_use]
    pub fn locked_streams(&self) -> &[ObjId] {
        &self.locked
    }

    /// Whether `dirty` writes an embedded file stream this handler would
    /// have to encrypt under `/EFF` rather than `/StmF`.
    pub(crate) fn writes_embedded_file(
        &self,
        doc: &Document,
        dirty: &crate::writer::DirtySet,
    ) -> bool {
        if self.config.embedded_file_cipher == self.config.stream_cipher {
            return false;
        }
        let mut refs = HashSet::new();
        for io in doc.objects() {
            crate::crypto::crypt_filter::embedded_file_refs(&io.value, &mut refs);
        }
        dirty.iter().any(|id| {
            let value = dirty
                .replacement(id)
                .or_else(|| doc.get(id).map(|io| &io.value));
            matches!(value, Some(Object::Stream(s))
                if crate::crypto::crypt_filter::is_embedded_file(id, &s.dict, &refs))
        })
    }

    /// An indirect `/Encrypt` dictionary's object number; an append leaves it in clear.
    pub(crate) fn encrypt_dict_id(&self) -> Option<u32> {
        self.encrypt_dict_id
    }

    /// The source bytes as stored on disk — ciphertext wherever the file
    /// encrypted something.
    pub(crate) fn ciphertext(&self) -> &[u8] {
        &self.ciphertext
    }

    /// Whether an incremental save can append under this document's key.
    /// `false` for an RC4 document unless [`Document::set_rc4_append`] opted
    /// in: pdfcer never chooses RC4 (decision 190), so
    /// [`crate::writer::save_incremental`] refuses it with
    /// [`crate::writer::WriteError::Rc4AppendRefused`].
    #[must_use]
    pub fn appendable(&self) -> bool {
        !self.uses_rc4() || self.rc4_append == crate::writer::Rc4Append::Preserve
    }

    /// Whether strings or streams are encrypted with RC4 (`/V` 1–2, or a
    /// `/V` 4 crypt filter with `/CFM /V2`; ISO 32000-2 §7.6.2).
    #[must_use]
    pub fn uses_rc4(&self) -> bool {
        use crate::crypto::Cipher;
        let c = &self.config;
        [c.string_cipher, c.stream_cipher, c.embedded_file_cipher].contains(&Cipher::Rc4)
    }

    /// The RC4 append policy in force; [`Rc4Append::Refuse`] unless
    /// [`Document::set_rc4_append`] changed it.
    ///
    /// [`Rc4Append::Refuse`]: crate::writer::Rc4Append::Refuse
    #[must_use]
    pub fn rc4_append(&self) -> crate::writer::Rc4Append {
        self.rc4_append
    }

    /// The policy for a new attachment on a keyless open;
    /// [`UnencryptedAttachments::Allow`] unless
    /// [`Document::set_unencrypted_attachments`] changed it.
    ///
    /// [`UnencryptedAttachments::Allow`]: crate::writer::UnencryptedAttachments::Allow
    #[must_use]
    pub fn unencrypted_attachments(&self) -> crate::writer::UnencryptedAttachments {
        self.unencrypted_attachments
    }

    /// Whether a new attachment is refused: this open has no key
    /// ([`Self::has_key`]) to encrypt it like the document's other embedded
    /// files, and the policy was set to [`UnencryptedAttachments::Refuse`].
    /// `false` by default: the attachment is then stored unencrypted and the
    /// save reports it.
    ///
    /// [`UnencryptedAttachments::Refuse`]: crate::writer::UnencryptedAttachments::Refuse
    #[must_use]
    pub fn refuses_new_attachment(&self) -> bool {
        !self.has_key()
            && self.unencrypted_attachments == crate::writer::UnencryptedAttachments::Refuse
    }

    /// Whether `bit` lets the operator who opened the document do what it
    /// governs (ISO 32000-2 Table 22). The owner password grants everything;
    /// a user (or empty-user) open is held to the declared `/P`. A bit the
    /// document's revision does not define is not granted.
    #[must_use]
    pub fn grants(&self, bit: crate::crypto::PermissionBit) -> bool {
        self.auth == crate::crypto::AuthKind::Owner
            || self.config.permissions().granted(bit) == Some(true)
    }
}

impl Document {
    /// How this document was encrypted, if it was -- `None` for a plain file.
    ///
    /// A **disclosure**, not a gate. See [`DocumentEncryption`].
    #[must_use]
    pub fn encryption(&self) -> Option<&DocumentEncryption> {
        self.encryption.as_ref()
    }

    /// Choose whether an incremental save of an RC4-encrypted document keeps
    /// its RC4 handler ([`Rc4Append::Preserve`]) or is refused
    /// ([`Rc4Append::Refuse`], the default). No effect on a plain or AES
    /// document.
    ///
    /// Preserve keeps existing signatures valid, at a cost the save reports
    /// in [`SaveReport::rc4_keystream_reused`]: an edited object rewritten
    /// under its old number and generation is encrypted with the same RC4
    /// keystream as its previous revision. Decision 190.
    ///
    /// [`Rc4Append::Preserve`]: crate::writer::Rc4Append::Preserve
    /// [`Rc4Append::Refuse`]: crate::writer::Rc4Append::Refuse
    /// [`SaveReport::rc4_keystream_reused`]: crate::writer::SaveReport::rc4_keystream_reused
    pub fn set_rc4_append(&mut self, policy: crate::writer::Rc4Append) {
        if let Some(enc) = self.encryption.as_mut() {
            enc.rc4_append = policy;
        }
    }

    /// Choose whether a document opened without its password may gain a new
    /// attachment, stored unencrypted ([`UnencryptedAttachments::Allow`], the
    /// default), or refuses one ([`UnencryptedAttachments::Refuse`]). No
    /// effect on a plain document or one opened with its password.
    ///
    /// Under `Allow` every save that writes such an attachment names it in
    /// [`KeylessSave::unencrypted_attachments`](crate::writer::KeylessSave::unencrypted_attachments).
    ///
    /// [`UnencryptedAttachments::Allow`]: crate::writer::UnencryptedAttachments::Allow
    /// [`UnencryptedAttachments::Refuse`]: crate::writer::UnencryptedAttachments::Refuse
    pub fn set_unencrypted_attachments(&mut self, policy: crate::writer::UnencryptedAttachments) {
        if let Some(enc) = self.encryption.as_mut() {
            enc.unencrypted_attachments = policy;
        }
    }

    /// Drop this document's encryption, in memory, without re-parsing.
    ///
    /// Load already decrypted every object's strings (in the parsed values) and
    /// every stream's data (in the retained buffer) — see
    /// [`Document::decrypt_in_place`]. So a document that WAS encrypted is,
    /// object-for-object, already a plaintext document; the only things still
    /// asserting encryption are the [`encryption`](Self::encryption) field and
    /// the trailer's `/Encrypt` reference. Clearing both is all that
    /// "remove encryption" needs at the model level — the writer then emits
    /// plaintext because the bytes it re-serialises already are.
    ///
    /// `Pass 5.4`: used by `pdfcer_core::edit::OutputMut::remove_encryption` and
    /// `pdfcer_core::edit::OutputMut::set_permissions` (which re-keys, so it first
    /// clears the old state, then the writer freshly encrypts).
    ///
    /// # Errors
    ///
    /// [`crate::crypto::StreamLocked`] when a stream is still encrypted
    /// ([`DocumentEncryption::locked_streams`]): clearing would present its
    /// ciphertext as plaintext. Nothing is changed.
    #[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
    pub fn clear_encryption(&mut self) -> Result<(), crate::crypto::StreamLocked> {
        if let Some(&id) = self.encryption.as_ref().and_then(|e| e.locked.first()) {
            return Err(crate::crypto::StreamLocked::new(id));
        }
        self.encryption = None;
        self.trailer.remove(b"Encrypt");
        Ok(())
    }
}
