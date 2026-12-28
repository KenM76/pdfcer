//! Setting, changing and removing encryption and permissions.

use super::*;

impl pdfcer_encrypt::verbs::EncryptHost for EditSession {
    fn redaction_pending(&self) -> bool {
        self.redaction_pending
    }
    fn has_signatures(&self) -> bool {
        self.signing().signature_census().any()
    }
}

impl Output<'_> {
    /// Encrypt the document on save with AES-256 `/R` 6 (`Pass 5.4`).
    ///
    /// This is a **save transform**, not an undoable edit: it does not mutate
    /// the session (encryption is a whole-document property applied at write
    /// time, exactly like [`to_full_bytes`](EditSession::to_full_bytes) is a whole-
    /// document rewrite). It returns the encrypted bytes; the session's own
    /// edits are applied first, then every string and stream — theirs and the
    /// base document's — is re-serialised through the encrypting encoder
    /// (`ARCHITECTURE.md` §5, decision 007 W8: encryption is the sanctioned
    /// exception to minimal-diff, because it touches every object).
    ///
    /// Only `/V 5 /R 6 /CFM AESV3` is written — no RC4, no `/R` 2–4, no `/R` 5
    /// authoring, by the requester's explicit ask and W17's `shall not`.
    ///
    /// # Fuzzy-never-sneaky (rule 4)
    ///
    /// `/P` permission bits are a REQUEST, not a lock. The caller is expected
    /// to surface [`EncryptionSettings::PERMISSIONS_DISCLOSURE`] — the CLI
    /// prints it. Non-ASCII passwords go through UTF-8 + 127-byte truncation
    /// only, NOT full RFC 4013 SASLprep (W20); the gap is disclosed by
    /// [`EncryptionSettings::SASLPREP_GAP`].
    ///
    /// # Errors
    ///
    /// - [`EncryptError::AlreadyEncrypted`] — the document already carries an
    ///   `/Encrypt` dictionary; re-encryption is decrypt-then-encrypt, which
    ///   is [`remove_encryption`](crate::edit::OutputMut::remove_encryption) followed by this.
    /// - [`EncryptError::SignedDocument`] — a full-rewrite encrypt re-encrypts
    ///   every byte a signature covered and so **breaks every prior signature
    ///   by construction** (ETSI EN 319 142-1 §5.5). Refused by name rather
    ///   than silently invalidating, the same posture redaction takes
    ///   (`ARCHITECTURE.md` §5.5).
    /// - [`EncryptError::Rng`] — the OS CSPRNG was unreachable (never on a
    ///   desktop target; a weak key is never substituted).
    /// - [`EncryptError::Write`] — an underlying [`WriteError`] (e.g. a hybrid
    ///   input, R33).
    pub fn set_encryption(
        &self,
        settings: &EncryptionSettings,
        options: &SaveOptions,
    ) -> Result<(Vec<u8>, SaveReport), EncryptError> {
        pdfcer_encrypt::verbs::set_encryption(self.session, settings, options)
    }
}

impl OutputMut<'_> {
    /// Rewrite the currently-encrypted document with a NEW `/P` permission set
    /// and (optionally) new passwords, keeping it AES-256 `/R` 6 (`Pass 5.4`,
    /// criterion 4).
    ///
    /// Setting permission bits on a `/V 5` document means re-deriving `/O`,
    /// `/U`, `/OE`, `/UE` and `/Perms` — `/P` is bound into `/Perms` (Algorithm
    /// 10) and cannot be edited in place — so this is a fresh full encrypt
    /// under a fresh file key. It is therefore **owner-only**: only an owner-
    /// authenticated session may re-key the document.
    ///
    /// The in-memory objects are already plaintext (the read side decrypted
    /// them on load), so the base is treated as plaintext and re-encrypted.
    ///
    /// # Errors
    ///
    /// - [`EncryptError::NotEncrypted`] — the document is not encrypted; use
    ///   [`set_encryption`](crate::edit::Output::set_encryption).
    /// - [`EncryptError::NotOwner`] — the session was not opened with the owner
    ///   password. Carries the `AuthKind` that DID open it, so the caller can
    ///   tell the operator which password is needed BEFORE the control is
    ///   pressed (the reply's ask to `pdfceGUI`).
    /// - [`EncryptError::SignedDocument`], [`EncryptError::Rng`],
    ///   [`EncryptError::Write`] — as [`set_encryption`](crate::edit::Output::set_encryption).
    pub fn set_permissions(
        &mut self,
        settings: &EncryptionSettings,
        options: &SaveOptions,
    ) -> Result<(Vec<u8>, SaveReport), EncryptError> {
        pdfcer_encrypt::verbs::set_permissions(self.session, settings, options)
    }
    /// Remove encryption, writing a plaintext full rewrite (`Pass 5.4`,
    /// criterion 5).
    ///
    /// **Owner-only.** A user-authenticated session is refused by name with the
    /// `AuthKind` that opened it, so the caller can say which password would
    /// have sufficed. The document's objects are already plaintext in memory
    /// (decrypted on load); this simply rewrites them with no `/Encrypt` and no
    /// `/ID`-mandate, i.e. an ordinary [`to_full_bytes`](EditSession::to_full_bytes)
    /// over a decrypted view.
    ///
    /// # Errors
    ///
    /// - [`EncryptError::NotEncrypted`] — nothing to remove.
    /// - [`EncryptError::NotOwner`] — see above.
    /// - [`EncryptError::Write`] — an underlying [`WriteError`].
    pub fn remove_encryption(
        &mut self,
        options: &SaveOptions,
    ) -> Result<(Vec<u8>, SaveReport), EncryptError> {
        pdfcer_encrypt::verbs::remove_encryption(self.session, options)
    }
}
