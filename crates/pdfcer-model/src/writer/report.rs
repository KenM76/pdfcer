//! What a save reports about itself.

use crate::object::ObjId;

/// What an incremental save of a document opened without its password did
/// about the embedded files that password protects (ISO 32000-1 §7.6.5).
///
/// Such a save writes no ciphertext and rewrites no locked stream, so every
/// count here describes objects the save left exactly as stored.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct KeylessSave {
    /// Locked streams still in the document, each carried untouched: same
    /// bytes, same object number and generation.
    pub locked_carried: usize,
    /// Locked streams the save freed (a detached attachment). Their bytes
    /// stay in the earlier revision, still encrypted (§7.5.6).
    pub locked_removed: usize,
    /// New embedded file streams written unencrypted, under an `/Identity`
    /// crypt filter ([`UnencryptedAttachments::Allow`](super::UnencryptedAttachments::Allow),
    /// the default). Anyone can read these without the password; a shell
    /// tells the operator about every one, on every save.
    pub unencrypted_attachments: Vec<ObjId>,
}

/// What a save actually did — the honest report the CLI, the GUI and
/// the corpus harness all print.
///
/// Counters exist for the things that would otherwise be invisible: a
/// save that quietly promoted objects out of an object stream, or that
/// spent a document's Fast Web View property, has changed something the
/// operator cares about and must say so ("fuzzy, never sneaky").
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SaveReport {
    /// Total bytes in the produced file.
    pub bytes_written: usize,
    /// Bytes appended past the base file's original length. Exactly
    /// `0` for an empty-dirty-set incremental save, and equal to
    /// [`SaveReport::bytes_written`] for a full rewrite.
    pub bytes_appended: usize,
    /// Number of object definitions emitted in this save.
    pub objects_written: usize,
    /// Objects re-emitted **verbatim** from their retained source
    /// bytes — the §5 invariant's numerator.
    pub objects_verbatim: usize,
    /// Objects that had to be re-serialized from values because they
    /// had no file-level bytes (compressed in an object stream) or
    /// because a policy deliberately rewrote them (`/Producer`).
    ///
    /// Every one of these is a byte-level divergence from the input,
    /// and each is counted rather than rounded away (R20-style).
    pub objects_reserialized: usize,
    /// Whether the output is byte-identical to the input. Only ever
    /// true for an empty-dirty-set [`save_incremental`](super::save_incremental).
    pub byte_identical: bool,
    /// Whether this save spent the input's live Fast Web View property
    /// (Annex F.1; R36). Reported, never repaired.
    pub delinearized: bool,
    /// Objects that were **promoted out of an object stream** (R38) —
    /// counted *and named*, per decision 007 W3's mitigation.
    ///
    /// A compressed object cannot be written in place, so touching one
    /// moves it to file level. That is a representation change to an
    /// object whose *value* the operator may not have edited at all
    /// (an identity re-emission promotes too), and it leaves the old
    /// value behind inside the untouched container — see this module's
    /// "Promotion, and the stale copy it leaves". Both facts are things
    /// an operator can act on, so neither is rounded away.
    ///
    /// `promoted.len()` is the count; there is deliberately no separate
    /// counter field to fall out of step with the list.
    pub promoted: Vec<ObjId>,
    /// Objects given a type-0 (free) cross-reference entry by this save
    /// — the Pass 3.2 deletion path (§7.5.4, decision 007 W9).
    ///
    /// Counted rather than named, unlike [`SaveReport::promoted`],
    /// because a deletion is something the **operator asked for** and
    /// already knows about, whereas a promotion is a representation
    /// change pdfcer made on its own initiative. The honesty obligation
    /// differs accordingly.
    pub objects_deleted: usize,
    /// `Some(n)` when this save appended under an RC4 handler
    /// ([`Rc4Append::Preserve`](super::Rc4Append::Preserve)): `n` edited
    /// objects were re-encrypted under the number and generation, and so the
    /// RC4 keystream, of their previous revision. XOR-ing the two
    /// ciphertexts cancels the keystream. `None` for every other save.
    pub rc4_keystream_reused: Option<usize>,
    /// `Some` when the document was opened without its password
    /// ([`DocumentEncryption::has_key`](crate::document::DocumentEncryption::has_key)
    /// is `false`): what the save did about its encrypted embedded files.
    /// `None` for every other save.
    pub keyless: Option<KeylessSave>,
}

impl SaveReport {
    /// The report of a save that wrote nothing: `len` bytes, byte-identical.
    pub(super) fn unchanged(len: usize) -> Self {
        Self {
            bytes_written: len,
            bytes_appended: 0,
            objects_written: 0,
            objects_verbatim: 0,
            objects_reserialized: 0,
            byte_identical: true,
            delinearized: false,
            promoted: Vec::new(),
            objects_deleted: 0,
            rc4_keystream_reused: None,
            keyless: None,
        }
    }
}
