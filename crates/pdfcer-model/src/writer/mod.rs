//! # The writer — save paths for `ARCHITECTURE.md` §5
//!
//! Two save modes, two **different** correctness contracts, and a
//! deliberate absence of any third thing.
//!
//! | Mode | Contract | Assertion shape |
//! |---|---|---|
//! | [`save_incremental`] with an empty dirty set | output is **byte-identical to the input**, whole file | `output == input` |
//! | [`save_incremental`] with a dirty set | prior bytes untouched; only an update revision appended (§7.5.6) | `output.starts_with(input)` |
//! | [`save_full`] | every `Provenance::File` object's **definition bytes** re-emitted verbatim; offsets, xref and trailer regenerated | **per object**, never per file |
//!
//! Decision 007 W1 names conflating the last two rows *"the single
//! likeliest source of a false green or a false red in this Pass"*. A
//! full rewrite **cannot** be byte-identical file-wide — object offsets
//! move, so the cross-reference section must differ. A test that asserts
//! file-level identity for [`save_full`] fails universally; a test that
//! asserts only reloadability passes vacuously. Hence R32: two
//! assertions, never one.
//!
//! ## Pass 3.0 scope: an *identity* writer, on purpose
//!
//! Pass 3.0 shipped **no editing capability of any kind** (decision 007
//! `explicit_non_goals`). What it built is:
//!
//! - the serializer ([`serialize`]), complete for every `Object`
//!   variant;
//! - both cross-reference forms ([`xref_out`]), selected by the input,
//!   never normalized (R33);
//! - the encryption seam ([`encoder`]), identity implementation (R37);
//! - the §7.5.6 append machinery, exercised through
//!   [`DirtySet::identity_reemission`] — a **verification** entry point
//!   that re-emits chosen objects *unchanged*, so the append path was
//!   corpus-proven before Pass 3.1 put real edits through it.
//!
//! ## Pass 3.1 scope: the mutation writer
//!
//! Pass 3.1 adds exactly one thing to the writer: a [`DirtySet`] may now
//! carry **replacement values** and **trailer-entry patches** as well as
//! bare re-emission requests. Three consequences, each of which was
//! unreachable before and is now a live code path:
//!
//! 1. **`/ID[1]` regeneration becomes reachable** (§14.4, R39). It fires
//!    exactly when a save writes at least one *changed* object — see
//!    [`DirtySet::changes_content`] and [`fileid`]. An identity
//!    re-emission is not a change, so the Pass 3.0 corpus gate is
//!    unperturbed by construction.
//! 2. **R38 promotion becomes reachable** (decision 007 W3). An edited
//!    object whose provenance is `ObjectStream` has no verbatim bytes to
//!    re-emit and cannot be patched in place, so it is *promoted* to an
//!    uncompressed file-level object; the old container is left
//!    untouched and the new type-1 cross-reference entry supersedes the
//!    type-2 one (§7.5.6 requirement: most recent copy wins; and for a
//!    hybrid file §7.5.8.4's search order puts the newest classic
//!    section ahead of `/XRefStm`). Every promotion is counted **and
//!    named** in [`SaveReport::promoted`] — it is a byte-level
//!    divergence the operator did not ask for, so it is disclosed.
//! 3. **New objects can be appended.** A `DirtySet` replacement whose id
//!    is absent from the base document is a *created* object (Pass 3.1's
//!    only user is "the operator set metadata on a file that had no
//!    `/Info` dictionary"). Creating one is not a fingerprint — see
//!    [`ProducerPolicy`]'s contrast note.
//!
//! Still deliberately absent, each for a stated reason: object deletion
//! and free-list writing (they need a real mutation to be tested
//! against — decision 007 W9; Pass 3.2), generation increments,
//! structural page operations, content-stream re-emission, cross-document
//! object renumbering, linearization writing, optimization, object-stream
//! authoring, and encryption.
//!
//! ## The three things a save must never do
//!
//! 1. **Never normalize** (R33, W4). Not the cross-reference form, not
//!    the header version, not number formatting, not object-stream
//!    membership. §7.5.6 does not *require* an appended section to
//!    match the base file's form — that is a recorded spec silence —
//!    which is precisely why pdfcer has to impose the rule itself.
//! 2. **Never leave a fingerprint** (R41, decision 001 §6.1
//!    obligation 6). [`save_incremental`] does not rewrite `/Info`, and
//!    does not regenerate `/ID`, on a save that changed nothing. See
//!    [`ProducerPolicy`] for the full-rewrite rule and the reasoning.
//! 3. **Never re-serialize a signature dictionary** (§12.8). A
//!    signature's `Contents` is a fixed-width placeholder covered by a
//!    `/ByteRange`; re-emitting it *even identically* is a byte-offset
//!    hazard. pdfcer's structural answer is that signed objects are, by
//!    construction, `Provenance::File` objects on the verbatim path —
//!    they are copied, never decomposed.
//!
//! ## `/ID` on save (§14.4, R39, W6)
//!
//! §14.4 says `ID[0]` *"shall not change when the file is incrementally
//! updated"* and `ID[1]` is *"a changing identifier based on the file's
//! contents at the time it was last updated."* Taken naively that
//! conflicts head-on with byte-identical round-tripping.
//!
//! It does not actually conflict, and the reasoning is worth stating
//! because it will be re-litigated: **if nothing changed, nothing was
//! "updated"**, so §14.4's trigger never fired. `/ID` is
//! `should`-strength for unencrypted files and **no `shall` anywhere
//! requires regeneration** — §14.4 states what `ID[1]` *is*, not when a
//! writer must recompute it. So pdfcer regenerates `ID[1]` exactly when
//! a save writes at least one changed object, and never otherwise; and
//! `ID[0]` changes only when pdfcer creates a document it regards as
//! new, which no save mode in this Pass does. A gratuitously
//! regenerated `/ID` is an observable "pdfcer touched this file" signal
//! on a file pdfcer did not change — R41 territory.
//!
//! Pass 3.1 makes that rule executable. [`DirtySet::changes_content`] is
//! the trigger; [`fileid::changing_identifier`] is the value; and three
//! sub-rules are enforced, each recorded because each is a judgement
//! call the spec does not make for us:
//!
//! - **A base file with no `/ID` gets none.** §14.4 is `should`-strength
//!   and the spec RAG's own analysis calls synthesizing one on an append
//!   *"a judgement call … recommend matching the base file (add
//!   nothing)"*. Adding `/ID` to a file that never had one changes the
//!   document's identity semantics on behalf of an operator who asked
//!   for a metadata edit. pdfcer adds nothing, in **both** save modes.
//!   (The RAG does recommend synthesizing on a full rewrite; pdfcer
//!   declines even there for now, because a full rewrite of an unchanged
//!   document must stay fingerprint-free under R41 and the two rules
//!   would then have to disagree by save mode. Revisit when a genuine
//!   from-scratch / "Save As new document" path exists — that is the
//!   context in which `ID[0]` legitimately changes too.)
//! - **A malformed `/ID` is left exactly as found.** §14.4 states no
//!   recovery rule for a 1- or 3-element array or a non-string element.
//!   Rewriting one would be pdfcer inventing document identity; passing
//!   it through preserves the operator's file.
//! - **`ID[0]` is never touched by either mode.** It is an input to
//!   §7.6.3.3 Algorithm 2 step (e), so an error here surfaces in Pass 5
//!   as a decryption failure that presents as a crypto bug.
//!
//! ## Redaction forbids incremental save (R35, W2)
//!
//! Recorded here because this module is where it will be enforced, and
//! because it is trust-critical and was undocumented before Pass 3.0.
//! Incremental save **structurally preserves superseded content**: the
//! old bytes of every edited object remain in the file by construction
//! (§7.5.6: *"changes shall be appended … leaving its original contents
//! intact"*). A redaction saved incrementally therefore leaves the
//! redacted content trivially recoverable — and incremental is the
//! **default** save mode. Any operation whose contract is *removal*
//! must force [`save_full`] and refuse [`save_incremental`]. See
//! `ARCHITECTURE.md` §5.
//!
//! ## Signatures interact with both modes, in opposite directions (R36, W7)
//!
//! §12.8.1 NOTE 1: *"If a signed document is modified and saved by
//! incremental update, the data corresponding to the byte range of the
//! original signature is preserved."* A full rewrite destroys every
//! signature. So signature presence forces incremental — which collides
//! head-on with R35's redaction rule. "Redact a signed document" is a
//! genuine either/or that must be surfaced to the operator, never
//! resolved silently. It belongs to the Redaction and Signatures
//! Passes; it is named here so neither Pass can claim surprise.

pub mod content;
pub mod encoder;
pub mod fileid;
mod incremental;
mod keyless;
#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod keyless_tests;
mod rebuild;
mod report;
mod save;
pub mod serialize;
pub mod xref_out;

use std::collections::BTreeMap;

pub use encoder::{EncryptingEncoder, IdentityEncoder, ObjectEncoder};
pub use incremental::save_incremental;
pub use rebuild::{RebuildOptions, RebuildReport, rebuild, rebuild_declaring};
pub use report::{KeylessSave, SaveReport};
pub use save::{EncryptParams, save_full, save_full_decrypted, save_full_encrypted};
pub use xref_out::XrefOutError;

use crate::object::{Dict, Name, ObjId, Object};

mod dirty;
mod options;
pub use dirty::DirtySet;
pub use options::{
    EditedStreamCompression, ProducerPolicy, Rc4Append, SaveOptions, TrailingEol,
    UnencryptedAttachments, XrefEntryEol, producer_string,
};

/// Why a save could not be completed.
///
/// Every variant is a **named, counted refusal** rather than a
/// best-effort degradation — the R27 fail-clean posture applied to the
/// write side. A writer that guesses produces a plausible, working,
/// wrong file, which is the worst possible failure shape for this
/// subsystem (decision 007 W4).
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum WriteError {
    /// File I/O failed.
    #[error("I/O error writing PDF: {0}")]
    Io(#[from] std::io::Error),
    /// A cross-reference section could not be emitted.
    #[error(transparent)]
    Xref(#[from] XrefOutError),
    /// An object's retained `ByteSpan` does not lie inside the
    /// document's buffer — a provenance bug, and one that must never be
    /// papered over by emitting a truncated object.
    #[error("object {id}: retained byte span {span} lies outside the source buffer")]
    SpanOutOfRange {
        /// The object whose provenance is broken.
        id: ObjId,
        /// The span that could not be sliced.
        span: crate::span::ByteSpan,
    },
    /// A save was requested on a session that has a **deferred redaction
    /// pending** (`pdfcer_core::edit::EditSession::apply_redactions_deferred`,
    /// `Pass 250.2`).
    ///
    /// A deferred redaction leaves the un-redacted content in the live
    /// session so the operator's undo history is preserved; the removal is
    /// carried out only by
    /// `pdfcer_core::edit::EditSession::save_applying_redaction`, which runs the
    /// surgery over the current state and emits clean bytes. Both ordinary
    /// save modes are refused meanwhile: an **incremental** save would append
    /// a delta over the un-redacted base and leak the content via `/Prev`
    /// (`ARCHITECTURE.md` §5.2), and a **full** rewrite would emit the marks
    /// with the content still present (an unapplied redaction — a footgun, not
    /// a leak). Refusing by name, and pointing at the verb that is safe, is the
    /// honest outcome.
    #[error(
        "a deferred redaction is pending; ordinary saves are refused to avoid \
         leaking (incremental) or silently not applying it (full rewrite) — \
         use EditSession::save_applying_redaction, or cancel_pending_redaction first"
    )]
    RedactionPending,
    /// A full rewrite was requested for a **hybrid-reference** file
    /// (§7.5.8.4) whose `/XRefStm` pdfcer could not parse (`Pass 281.0`).
    ///
    /// # NARROWED. This used to fire for EVERY hybrid file.
    ///
    /// The original reasoning is kept verbatim, because it is instructive about
    /// how a refusal outlives its cause:
    ///
    /// > ~~"Rebuilding that unit from a merged view requires re-deriving which
    /// > objects were hidden and re-checking §7.5.8.4's recursive visibility
    /// > rule, which is Pass 3.2 work at the earliest. Normalizing the file to
    /// > a single non-hybrid section instead would destroy its pre-1.5
    /// > readability, which R33 forbids outright."~~
    ///
    /// Both halves were true and the conclusion did not follow. **The merged
    /// view was the obstacle, and the merge is pdfcer's own**: the loader now
    /// retains which objects the `/XRefStm` established
    /// ([`crate::document::Document::hybrid_partition`]), which is the single
    /// fact `merge_first_wins` destroyed. Nothing has to be re-derived — and
    /// re-deriving would have been *wrong*, because §7.5.8.4's visibility rule
    /// says what a producer **may** hide while a rewrite must reproduce what
    /// this file **did** hide.
    ///
    /// Nor is the file normalized: `save_full` emits the same three-part unit —
    /// main table with the hidden objects free at generation 65535, the stream,
    /// and an update section naming it — so the pre-1.5 view survives and `R33`
    /// is honoured rather than waived.
    ///
    /// # What it cost while it stood
    ///
    /// `R35` forces a redaction to a full rewrite — an incremental save leaves
    /// the un-redacted bytes in a prior revision — so this refusal made
    /// **redaction unreachable on every hybrid file**, and the remedy it named
    /// ("use incremental save") was the one thing a redaction may not take.
    /// Reported by `pdfcer-gui` on the operator's own SolidWorks drawing, which
    /// he had asked about three times.
    ///
    /// # What still refuses
    ///
    /// A file whose trailer names an `/XRefStm` that does not parse. The file
    /// says it hides objects; pdfcer cannot say which; either partition would
    /// be a guess, and a wrong guess yields a file that opens with an outline
    /// or a structure tree silently missing. A broken `/XRefStm` is
    /// deliberately non-fatal to *loading* (§7.5.8.4 guarantees the visible
    /// graph resolves without it) and is fatal to a *rewrite*.
    #[error(
        "full rewrite of a hybrid-reference file (§7.5.8.4) whose /XRefStm could not be parsed is not supported: the file hides objects and pdfcer cannot tell which, so either partition would be a guess -- use incremental save, which appends a conforming classic update section and carries the stream forward untouched"
    )]
    HybridFullRewrite,
    /// A full rewrite was asked to build a cross-reference table up to an
    /// object number beyond [`save::MAX_REWRITE_OBJECT_NUMBER`].
    ///
    /// §7.5.4 requires a single-section full rewrite to carry one entry
    /// per object number from 0 to the highest defined in the file, so
    /// the writer's cost is set by the largest object NUMBER rather than
    /// by how many objects the file contains. A small file naming one
    /// enormous number therefore asks for an enormous table: pdfium's
    /// `bug_455199.pdf` is 1.2 KB, names `2147483648 0 obj`, and would
    /// require 2,147,483,649 entries — measured at ~27 MB/s of steady
    /// allocation with the CPU pinned, i.e. about an hour of apparent
    /// progress before the allocator gives up.
    ///
    /// Refusing by name is the honest outcome, and the alternatives are
    /// both worse: grinding is an unrecoverable freeze in the GUI, and
    /// emitting a sparse table instead would break §7.5.4's completeness
    /// requirement — trading a hang for a malformed file.
    ///
    /// **Reading such a file is unaffected**; this bounds the writer
    /// only. `inspect` and `extract-text` both succeed on the file above.
    #[error(
        "object number {num} exceeds the largest a full rewrite will build a \
         cross-reference table up to ({max}, ISO 32000-1 Annex C Table C.1 \
         maximum indirect objects); §7.5.4 requires one entry per number from \
         0, so this file would need a table of {} entries",
        u64::from(*num) + 1
    )]
    ObjectNumberTooLarge {
        /// The highest object number the document defines.
        num: u32,
        /// The bound that was exceeded.
        max: u32,
    },
    /// The document's cross-reference table names an object the loader
    /// did not parse — the table and the object map disagree.
    #[error("cross-reference entry for object {num} has no corresponding parsed object")]
    MissingObject {
        /// The object number with no parsed definition.
        num: u32,
    },
    /// An object named in the dirty set is not present in the document.
    #[error("object {id} is named in the dirty set but is not present in the document")]
    UnknownDirtyObject {
        /// The object that could not be re-emitted.
        id: ObjId,
    },
    /// [`save_incremental`] was requested for a document loaded via
    /// **cross-reference recovery** (decision 013).
    ///
    /// A recovered document had a **broken** base cross-reference table, so
    /// an incremental append is not merely undesirable but structurally
    /// impossible: the appended section's `/Prev` would have to point at a
    /// cross-reference section that does not correctly exist, and the
    /// preserved base bytes are not a valid revision to build on. Its save
    /// is therefore a mandatory **full rewrite** ([`save_full`], which
    /// emits a fresh valid classic cross-reference); incremental is refused
    /// by name here.
    ///
    /// This is the recovered-base-forces-full-rewrite standing rule
    /// **R67** (decision 013 §9; librarian-assigned — "R59" was proposed
    /// but R59/R60/R61 were already taken, so R67 is the assigned number).
    /// It is a sibling of R35 (redaction forces full rewrite) and R58
    /// (removal/scrub forces full rewrite): §5.6's "never normalize" does
    /// not bind a recovered file, because its base was already invalid.
    #[error(
        "incremental save of a recovered document is refused; its base cross-reference \
         was invalid, so its save must be a full rewrite (save_full)"
    )]
    RecoveredBaseForbidsIncremental,

    /// A **full rewrite** was asked of a document loaded from an encrypted
    /// file (§7.6).
    ///
    /// Load decrypts stream data in the retained buffer and strings in the
    /// parsed objects, so a full rewrite's verbatim copies would emit a file
    /// whose `/Encrypt` claims encryption its content no longer has — one no
    /// reader can open. Save incrementally (which appends under the existing
    /// handler), or re-encrypt / remove encryption, which re-serialise every
    /// object.
    #[error(
        "this document was loaded from an encrypted file, and a full rewrite would copy \
         decrypted bytes under its encryption dictionary; save incrementally instead, or \
         change or remove the encryption"
    )]
    EncryptedSaveUnsupported,

    /// An incremental save of an **RC4**-encrypted document under the
    /// default [`Rc4Append::Refuse`]. The routes: opt in with
    /// [`Document::set_rc4_append`](crate::document::Document::set_rc4_append)
    /// (the CLI's `--allow-rc4-append`), re-encrypt with AES-256, or remove
    /// the encryption. Decision 190.
    #[error(
        "this document is encrypted with RC4, which pdfcer does not write by default; \
         pass --allow-rc4-append to keep its RC4 encryption (weak; existing signatures stay \
         valid), or re-encrypt it with AES-256 or remove its encryption before saving an edit"
    )]
    Rc4AppendRefused,

    /// The document was opened without its password
    /// ([`DocumentEncryption::has_key`](crate::document::DocumentEncryption::has_key)
    /// is `false`), and this save would need the key: it changes the
    /// encryption dictionary or the first `/ID` element, writes a stream
    /// under a real crypt filter, or turns a stored plaintext stream into an
    /// embedded file (ISO 32000-1 §7.6.5). Nothing was written.
    #[error(
        "this document was opened without its password, and this save needs its encryption \
         key; re-open it with its password to save this edit"
    )]
    EncryptionKeyUnavailable,

    /// A save of a document opened without its password would rewrite a
    /// stream that is still encrypted
    /// ([`DocumentEncryption::locked_streams`](crate::document::DocumentEncryption::locked_streams)),
    /// or drop the `/EF` reference that marks it an embedded file. pdfcer
    /// holds no key to write it again. Deleting the stream is not refused.
    /// Nothing was written.
    #[error(
        "object {id} is an encrypted attachment and the document was opened without its \
         password, so it cannot be changed; re-open the document with its password"
    )]
    LockedStreamChanged {
        /// The locked stream.
        id: ObjId,
    },

    /// A save of a document opened without its password would add an
    /// embedded file stream, which cannot be encrypted like the document's
    /// other attachments. Raised only under
    /// [`UnencryptedAttachments::Refuse`]; the default,
    /// [`UnencryptedAttachments::Allow`], stores it unencrypted and reports
    /// it. Nothing was written.
    #[error(
        "object {id} is a new attachment, the document was opened without the password that \
         encrypts its attachments, and storing a new one unencrypted was refused; lift the \
         refusal to store it unencrypted"
    )]
    AttachmentKeyUnavailable {
        /// The new embedded file stream.
        id: ObjId,
    },

    /// A full rewrite of a document opened without its password. pdfcer
    /// does not rewrite an encrypted file in full without re-encrypting it,
    /// and that needs the key. Save incrementally instead; redaction, which
    /// must rewrite in full, needs the password.
    #[error(
        "this document was opened without its password and holds encrypted attachments, so \
         it cannot be rewritten in full; save incrementally, or re-open it with its password"
    )]
    KeylessFullRewriteRefused,

    /// An edited embedded file stream would have to be written under the
    /// document's `/EFF` crypt filter, which differs from `/StmF` (ISO
    /// 32000-1 §7.6.5); pdfcer writes appended streams only under `/StmF`.
    /// Nothing was written.
    #[error(
        "this document encrypts its embedded files with their own crypt filter (/EFF), \
         which pdfcer does not write; an edit that changes an embedded file cannot be saved"
    )]
    EmbeddedFileFilterUnsupported,

    /// The operating system's random-number source was unreachable, so no
    /// fresh AES initialisation vector (§7.6.2) could be made. Nothing was
    /// written.
    #[error("no secure random source is available to encrypt the saved objects")]
    EntropyUnavailable,

    /// pdfcer could not reload a full rewrite it had just produced, so a
    /// step that needs the rewrite as a document (an optimize rebuild)
    /// stopped. A writer bug; nothing was written.
    #[error("pdfcer could not reload its own full rewrite: {0}")]
    RewriteReload(#[source] Box<crate::document::DocError>),
    /// Linearizing (Annex F) needs a catalog with at least one page, and
    /// the document has neither. Nothing was written.
    #[error("cannot linearize: the document has no catalog or no page")]
    NothingToLinearize,
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn empty_dirty_set_is_the_default() {
        assert!(DirtySet::default().is_empty());
        assert!(DirtySet::empty().is_empty());
        assert_eq!(DirtySet::empty().len(), 0);
    }

    #[test]
    fn dirty_set_iterates_in_ascending_order() {
        // §7.5.8.2 makes ascending order a `shall` for xref-stream
        // /Index; sourcing it from a BTreeSet makes it structural.
        let d =
            DirtySet::identity_reemission([ObjId::new(9, 0), ObjId::new(2, 1), ObjId::new(2, 0)]);
        let got: Vec<ObjId> = d.iter().collect();
        assert_eq!(
            got,
            vec![ObjId::new(2, 0), ObjId::new(2, 1), ObjId::new(9, 0)]
        );
        assert_eq!(d.len(), 3);
    }

    #[test]
    fn producer_string_carries_no_build_fingerprint() {
        // R41: no hash, no timestamp, no host. Two builds of the same
        // version must produce identical bytes.
        let p = producer_string();
        assert!(p.starts_with("pdfcer "));
        assert!(!p.contains('+'), "build metadata leaked: {p}");
        assert!(
            p.chars().all(|c| c.is_ascii_graphic() || c == ' '),
            "non-ASCII in producer string: {p}"
        );
    }

    #[test]
    fn identity_options_preserve_the_information_dictionary() {
        assert_eq!(SaveOptions::identity().producer, ProducerPolicy::Preserve);
        assert_eq!(SaveOptions::default().producer, ProducerPolicy::Set);
    }
}
