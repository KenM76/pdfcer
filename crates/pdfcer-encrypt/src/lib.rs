//! # `pdfcer-encrypt` -- authoring and removing encryption.
//!
//! [`EncryptionSettings`] and [`EncryptError`], and the three save transforms
//! behind `Output::set_encryption`, `set_permissions` and
//! `remove_encryption` ([`verbs`]). `pdfcer-core` re-exports the types as
//! `edit::EncryptionSettings` / `edit::EncryptError`.
#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented
)]

pub mod verbs;

use pdfcer_model::writer::WriteError;

/// What to encrypt with, for `Output::set_encryption` /
/// `OutputMut::set_permissions` (`Pass 5.4`).
///
/// AES-256 `/R` 6 is the only scheme pdfcer authors (the requester's explicit
/// ask, W17's `shall not`), so this struct carries no cipher/revision choice —
/// only the passwords, the granted permission bits, and the two settings the
/// standard leaves open (`/EncryptMetadata`, and the A13 loop-exit reading).
///
/// # Passwords
///
/// Raw bytes. An empty `user_password` makes a **permissions-only** document
/// (it opens with no prompt but the `/P` bits still ride along). The
/// `owner_password` should differ from the user password; nothing here
/// enforces that, because the standard does not.
///
/// SASLprep (W20) is **not** applied — passwords go through UTF-8 + 127-byte
/// truncation only. For ASCII passwords this is exact; for non-ASCII it can
/// disagree with a SASLprep-correct reader. [`EncryptionSettings::SASLPREP_GAP`]
/// is the disclosure the shells surface (rule 4).
#[derive(Debug, Clone)]
pub struct EncryptionSettings {
    /// The user password (opens the document; `/P`-limited access). Empty for a
    /// permissions-only document.
    pub user_password: Vec<u8>,
    /// The owner password (full access regardless of `/P`).
    pub owner_password: Vec<u8>,
    /// The permission bits to GRANT. Bits not listed are denied; the mandatory
    /// reserved bits (W19) are set by the builder regardless.
    pub permissions: Vec<pdfcer_model::crypto::PermissionBit>,
    /// `/EncryptMetadata` (§7.6.2 Table 21). `true` encrypts the `/Metadata`
    /// stream along with everything else; `false` leaves it in clear so a
    /// search indexer can read it.
    pub encrypt_metadata: bool,
    /// The A13 loop-exit reading for Algorithm 2.B. The default
    /// ([`A13Reading::PerformThenTest`](pdfcer_model::crypto::r6::A13Reading::PerformThenTest))
    /// is the only interoperable choice — it is what pdfcer's own reader
    /// authenticates with and what pypdf/Acrobat write — so production callers
    /// leave it at the default; it is a field only because A13 is a genuine
    /// spec ambiguity (`R169`).
    pub a13: pdfcer_model::crypto::r6::A13Reading,
}

impl EncryptionSettings {
    /// The permissions disclosure the shells surface, verbatim (rule 4,
    /// criterion 9). Two surfaces (this struct and the CLI) carry one wording.
    pub const PERMISSIONS_DISCLOSURE: &'static str = "PDF permissions are a request, not a lock. A conforming reader honours them; any program that ignores the flag can print, copy or change this document freely. Only the password protects the content -- and only the user password, which controls opening it.";

    /// The SASLprep-gap disclosure (W20). Surfaced when a password contains
    /// non-ASCII bytes, so an operator knows why a SASLprep-correct reader
    /// might disagree.
    pub const SASLPREP_GAP: &'static str = "Passwords are applied as UTF-8 truncated to 127 bytes, not full RFC 4013 SASLprep. ASCII passwords are handled exactly; a password with non-ASCII characters may not match a reader that applies SASLprep.";

    /// A convenience constructor granting **every** permission (the most
    /// permissive `/P`), leaving metadata encrypted and A13 at its default.
    #[must_use]
    pub fn new(user_password: Vec<u8>, owner_password: Vec<u8>) -> Self {
        Self {
            user_password,
            owner_password,
            permissions: pdfcer_model::crypto::PermissionBit::all().to_vec(),
            encrypt_metadata: true,
            a13: pdfcer_model::crypto::r6::A13Reading::default(),
        }
    }

    /// Whether either password carries a non-ASCII byte, i.e. whether
    /// [`SASLPREP_GAP`](Self::SASLPREP_GAP) is worth disclosing.
    #[must_use]
    pub fn has_non_ascii_password(&self) -> bool {
        !self.user_password.is_ascii() || !self.owner_password.is_ascii()
    }
}

/// Why an encryption-authoring operation could not be performed (`Pass 5.4`).
///
/// Each variant names a condition the operator or calling front end can act
/// on — never a silent failure and never a catch-all.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum EncryptError {
    /// `Output::set_encryption` on a document that already carries an
    /// `/Encrypt` dictionary. Re-encryption is
    /// `OutputMut::remove_encryption` then
    /// `Output::set_encryption`, or
    /// `OutputMut::set_permissions` to re-key in one step.
    #[error(
        "the document is already encrypted; remove encryption first, or use set_permissions to re-key"
    )]
    AlreadyEncrypted,
    /// A permissions/removal verb on a document that is not encrypted.
    #[error("the document is not encrypted")]
    NotEncrypted,
    /// A permissions/removal verb on a session that was not opened with the
    /// OWNER password. Carries the [`AuthKind`](pdfcer_model::crypto::AuthKind) that
    /// DID open it, so the caller can tell the operator which password is
    /// needed before the control is pressed.
    #[error("this operation requires the owner password; the document was opened as {opened_as:?}")]
    NotOwner {
        /// Which password opened the document.
        opened_as: pdfcer_model::crypto::AuthKind,
    },
    /// Encrypting a signed document would re-encrypt every byte its
    /// signature(s) covered and so break them by construction (ETSI EN 319
    /// 142-1 §5.5). Refused by name rather than silently invalidating.
    #[error(
        "the document carries a digital signature; encrypting it would re-encrypt the signed bytes and break the signature (ETSI EN 319 142-1 5.5)"
    )]
    SignedDocument,
    /// The OS cryptographically-strong RNG was unreachable, so a strong file
    /// key / salts / IVs could not be generated. Never on a desktop target; a
    /// weak key is never substituted.
    #[error(transparent)]
    Rng(pdfcer_model::crypto::rng::RngError),
    /// An underlying writer error (e.g. a hybrid-reference input, R33).
    #[error(transparent)]
    Write(WriteError),
    /// A stream is still encrypted under a crypt filter this open could not
    /// apply; clearing the encryption would present its ciphertext as
    /// plaintext.
    #[error(transparent)]
    StreamLocked(pdfcer_model::crypto::StreamLocked),
    /// A deferred redaction is staged
    /// (`EditSession::apply_redactions_deferred`,
    /// `Pass 250.2`), so the un-redacted content is still live in the session.
    /// Encrypting, re-keying or removing encryption now would produce a file
    /// holding the content the operator asked to remove — the exact failure the
    /// redaction feature exists to prevent — so it is refused by name, exactly
    /// as `EditSession::to_incremental_bytes` and
    /// `EditSession::to_full_bytes` refuse
    /// (`WriteError::RedactionPending`). Apply the redaction with
    /// `EditSession::save_applying_redaction` (then
    /// encrypt the result), or clear it with
    /// `EditSession::cancel_pending_redaction`
    /// (`Pass 250.3`).
    #[error(
        "a deferred redaction is pending; encrypting/re-keying/removing encryption now would write the un-redacted content -- apply it via save_applying_redaction first, or cancel_pending_redaction"
    )]
    RedactionPending,
}
