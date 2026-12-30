//! # The Document — pdfcer's single object model (load side)
//!
//! Ties the layers together: retained source buffer → header probe →
//! xref chain → eagerly parsed indirect objects → reference resolution.
//! Spec sources: `iso32000__s__7.5.5.md` (load algorithm),
//! `iso32000__s__7.3.10.md` (resolution semantics, dangling-ref rule),
//! `iso32000__s__7.7.2.md` (catalog) in the PDF-spec RAG. Clause
//! numbers are ISO 32000-1:2008.
//!
//! ## THE named invariant: one `Document`, both directions
//!
//! [`Document`] is simultaneously the parse result AND (from the first
//! editing Pass on) the write source
//! (docs/decisions/001-oxidize-pdf-adopt-vs-build.md §6.1 item 3). No
//! separate builder/generation model may ever be introduced — the
//! audited prior art shows exactly how that bifurcation forecloses
//! round-trip editing. Write-side machinery (dirty tracking, the
//! §7.5.6 incremental writer) lands in the first editing Pass and
//! operates on *this* type.
//!
//! ## The retained buffer
//!
//! The document owns the complete source bytes for its lifetime. Every
//! file-level [`IndirectObject`] records a
//! [`ByteSpan`](crate::span::ByteSpan) into this buffer (its full
//! `N G obj … endobj` definition), which is what makes
//! minimal-diff/incremental re-emission mechanical (ARCHITECTURE.md §5;
//! `crate::span`). Memory cost is the file size — the deliberate price
//! of the round-trip invariant, and small next to any renderer's
//! working set.
//!
//! Objects that lived **inside an object stream** (§7.5.7) have no span
//! of their own; they carry [`Provenance::ObjectStream`] instead,
//! naming the container and index. See [`Provenance`] for why that
//! distinction is a type and not a sentinel.
//!
//! ## Eager parse, strict failure (Pass 1 posture)
//!
//! `load`/`from_bytes` parse **every in-use object up front**; any
//! malformed object fails the whole load with a precise error. Rationale:
//! fail-clean over partial success (ARCHITECTURE.md §10) — a viewer
//! that opens a file "successfully" and then errors object-by-object
//! gives worse diagnostics than one clean refusal naming the offset.
//! Lazy/tolerant loading (open-what-you-can) is a deliberate later
//! feature for damaged-file recovery, driven by corpus evidence, not a
//! default.
//!
//! ### Two phases, in this order (§7.5.7 + §7.5.8.3)
//!
//! 1. **File-level objects** — every type-1 (`InUse`) xref entry is
//!    parsed at its offset.
//! 2. **Compressed objects** — every type-2 (`InStream`) entry is
//!    resolved through its container.
//!
//! The order is forced, not stylistic: a container object stream is
//! itself an ordinary file-level stream object reached through a
//! type-1 entry, so phase 2 needs phase 1 to have finished. §7.5.7
//! guarantees this terminates at two levels — an object stream may not
//! contain a stream, so a container can never live inside another
//! container, and the object supplying a container's `/Length` may not
//! be compressed either. There is no recursion to guard, only an
//! ordering to respect.
//!
//! Each container is decoded **once** and cached for the duration of
//! the load ([`ObjectStream`]); a container holding 200 objects would
//! otherwise be inflated 200 times.
//!
//! ## Resolution semantics (§7.3.10, §7.5.4)
//!
//! [`Document::get`] / [`Document::resolve`] implement, exactly:
//! - **dangling reference → null** ("shall not be considered an
//!   error") — including object numbers with no xref entry at all;
//! - **generation mismatch → null** (a stale reference; the xref
//!   entry's generation is part of the identity);
//! - **free entry → null** (§7.5.4 free-list mechanics — how deleted
//!   and hybrid-hidden objects read as absent);
//! - **reference chains are depth-guarded** ([`MAX_RESOLVE_DEPTH`],
//!   pdfcer policy — `5 0 obj 5 0 R endobj` is legal syntax and must
//!   not loop).

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::linearization::{self, Linearization};
use crate::object::{Dict, IndirectObject, ObjId, Object, Provenance};
use crate::objstm::{ObjStmError, ObjectStream};
use crate::parser::{ParseError, Parser, StreamLengthPolicy, TerminatorPolicy};
use crate::recover::{self, RecoveryReport};
use crate::view::DocumentView;
use crate::xref::{self, SectionShape, XrefEntry, XrefError, XrefTable};

mod encryption_refusal;
use crate::{PdfError, PdfVersion};
pub use encryption_refusal::EncryptedRefusal;

mod access;
mod assemble;
mod decrypt;
#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod decrypt_tests;
mod encryption;
mod load_options;
mod open;
mod phase_one;
pub(crate) use assemble::parse_object_at;
pub use encryption::DocumentEncryption;
use encryption::*;
use load_options::*;
pub use load_options::{LoadAnomaly, LoadOptions, UnreadableObjectPolicy};

/// Maximum reference-chain hops [`Document::resolve`] follows before
/// declaring a cycle and yielding null.
///
/// pdfcer policy (ARCHITECTURE.md §10): the spec permits
/// reference-to-reference chains and does not bound them; legitimate
/// files use at most a handful of hops. Null (not an error) on
/// exhaustion keeps the §7.3.10 "references never hard-fail" posture
/// consistent even for hostile cycles.
pub const MAX_RESOLVE_DEPTH: usize = 32;

/// Errors from loading a document.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum DocError {
    /// File I/O failed.
    #[error("I/O error reading PDF: {0}")]
    Io(#[from] std::io::Error),
    /// The document is encrypted with a configuration pdfcer will not decrypt
    /// (§7.6). The inner error names *which* configuration and why — an
    /// unimplemented cipher, an unsourced algorithm, a different security
    /// handler, or a document no conforming reader may open at all.
    ///
    /// Those are four different facts with four different next actions, which
    /// is why this is not one flat "encrypted files are unsupported".
    #[error("{0}")]
    Encryption(#[from] crate::crypto::EncryptionUnsupported),
    /// The document is encrypted with a configuration pdfcer **can** decrypt,
    /// but no password opened it.
    ///
    /// §7.6.3.1 requires trying the empty user password first and silently, so
    /// reaching this error means the empty password was already tried and
    /// failed: the document genuinely has a non-empty user password. The
    /// caller should prompt and retry with
    /// [`Document::from_bytes_with_password`].
    ///
    /// **N6**: ISO 32000-1 states no error model here at all — no retry limit,
    /// no reporting requirement, nothing about distinguishing a wrong password
    /// from a malformed one. All of that is pdfcer policy.
    #[error("this document is password-protected; supply the user or owner password")]
    PasswordRequired,
    /// Nothing authenticated, **and** the supplied password contains
    /// characters `/R` 5's password preprocessing may have changed before
    /// hashing — so "wrong password" is not the only explanation.
    ///
    /// The Adobe supplement's step 1 applies **SASLprep** (RFC 4013) with the
    /// Normalize and BIDI options before the UTF-8 conversion. pdfcer
    /// implements the UTF-8 conversion and the 127-byte truncation exactly and
    /// does **not** implement SASLprep; neither RFC is staged in the project's
    /// spec corpus, and a stringprep dependency was not taken for a read-only
    /// increment.
    ///
    /// For an all-ASCII password SASLprep is the identity, so this error can
    /// never arise from one. pdfcer still *attempts* a non-ASCII password —
    /// SASLprep is the identity for much more than ASCII, and getting it wrong
    /// cannot open a document with a wrong key, only fail to open one with the
    /// right password. This variant exists so that failure does not
    /// masquerade as [`Self::PasswordRequired`]'s "you typed it wrong", which
    /// would send the operator to re-check a password that was correct.
    ///
    /// Reported only at `/R` 5. Password encoding below that is PDFDocEncoding
    /// (**T8**), a different unimplemented question.
    #[error(
        "this document is password-protected; the password supplied contains non-ASCII characters, \
         and pdfcer does not apply the RFC 4013 (SASLprep) normalisation that /R 5 specifies before \
         hashing — so a correct password can be rejected here"
    )]
    PasswordRequiresNormalisation,
    /// Authentication failed at handler revision **6** (AES-256 hardened),
    /// where the failure is **not** unambiguously "wrong password" (`Pass
    /// 5.4`).
    ///
    /// `/R` 6's key derivation (Algorithm 2.B) contains a genuine spec
    /// ambiguity — **A13**, the loop-exit test, which is internally
    /// inconsistent between steps (e) and (f) and produces a different digest
    /// (hence a different key, hence a failed authentication) depending on the
    /// reading. pdfcer defaults to the reading pypdf and Acrobat write
    /// ([`crate::crypto::r6::A13Reading::PerformThenTest`]); a document written
    /// by an implementation that took the other reading would fail here with a
    /// correct password. This variant names A13 so that failure is not
    /// reported as "you typed it wrong" (`R169`: a spec ambiguity is disclosed,
    /// never silently resolved). Raised only at `/R` 6.
    #[error(
        "this document is password-protected (AES-256 /R 6); authentication failed. If the password is correct, the cause may be ambiguity A13 in ISO 32000-2 Algorithm 2.B's loop-exit test -- pdfcer uses the reading pypdf and Acrobat write, and a file written under the other reading would not open"
    )]
    PasswordRequiredR6,
    /// The `%PDF-` header probe failed — not a PDF.
    #[error(transparent)]
    Header(PdfError),
    /// The cross-reference machinery failed — a damaged/unreadable xref
    /// chain that recovery does not handle.
    #[error(transparent)]
    Xref(#[from] XrefError),
    /// An indirect object at an xref-declared offset failed to parse.
    #[error("object {id} (xref offset {offset}): {source}")]
    BadObject {
        /// The object the xref table pointed at.
        id: ObjId,
        /// The offset the xref entry gave.
        offset: u64,
        /// The underlying structural error.
        source: ParseError,
    },
    /// The object parsed at an offset doesn't match the xref entry
    /// that pointed there (wrong number or generation) — the table and
    /// body disagree; strict Pass 1 refuses rather than guessing which
    /// is right.
    #[error("object at xref offset {offset} declares {found}, xref expected {expected}")]
    ObjectIdMismatch {
        /// What the xref entry promised.
        expected: ObjId,
        /// What the bytes at the offset declared.
        found: ObjId,
        /// The offset in question.
        offset: u64,
    },
    /// A type-2 cross-reference entry (§7.5.8.3) named an object stream
    /// that is not present as a loadable file-level object.
    ///
    /// §7.5.7: "there shall be an entry for it in a cross-reference
    /// table or cross-reference stream" — so a missing container means
    /// the file's own xref contradicts itself.
    #[error("object {num} is compressed in object stream {container}, which is not present")]
    ObjectStreamMissing {
        /// The container the type-2 entry named (generation always 0).
        container: ObjId,
        /// The object that was to be read from it.
        num: u32,
    },
    /// An object stream (§7.5.7) could not be decoded or read.
    #[error("object stream {container}: {source}")]
    ObjectStream {
        /// The container object stream.
        container: ObjId,
        /// What went wrong inside it.
        source: ObjStmError,
    },
    /// The object number stored in an object stream's pair table
    /// disagrees with the object number its type-2 cross-reference
    /// entry promised — the xref and the container contradict each
    /// other, and the strict loader refuses rather than picking one
    /// (the same posture as [`DocError::ObjectIdMismatch`] for
    /// file-level objects).
    #[error(
        "object stream {container} index {index} holds object {found}, xref expected object {expected}"
    )]
    ObjectStreamIdMismatch {
        /// The container object stream.
        container: ObjId,
        /// The index within it that was read.
        index: u32,
        /// The object number the type-2 entry promised.
        expected: u32,
        /// The object number the pair table actually stored.
        found: u32,
    },
    /// The trailer has no usable `/Root` (Table 15 requires it; a
    /// conformant update trailer always repeats it — see the RAG's
    /// gotcha on why fallback-to-older-trailers is a repair heuristic,
    /// not Pass 1 behavior).
    #[error("trailer /Root missing or not a reference to a dictionary")]
    NoCatalog,
    /// Cross-reference **recovery** (decision 013) was attempted after the
    /// strict load failed, but could not produce a document — no
    /// confirmable objects, no `/Catalog`, or the entry cap. A named
    /// fail-clean refusal, never a partial/garbage document. An encrypted
    /// recovered file is authenticated and decrypted as on the strict path,
    /// so it fails with the same password and encryption variants.
    #[error("cross-reference recovery failed: {0}")]
    Recovery(#[from] crate::recover::RecoverError),
}

/// A loaded PDF document: retained bytes + parsed structure.
///
/// See the module docs for the three design commitments this type
/// embodies (one model, retained buffer, strict eager load).
#[derive(Debug, Clone)]
pub struct Document {
    /// The complete, untouched source bytes (the provenance substrate —
    /// every span in `objects` indexes into this).
    buf: Vec<u8>,
    /// Header-declared version (`%PDF-M.N`). Catalog `/Version`
    /// override (§7.5.5) is reconciled by [`Document::version`].
    header_version: PdfVersion,
    /// Merged, `/Size`-filtered cross-reference table.
    xref: XrefTable,
    /// The newest trailer dictionary.
    trailer: Dict,
    /// Every in-use object, parsed. Keyed by full `(num, generation)`
    /// identity.
    objects: HashMap<ObjId, IndirectObject>,
    /// The byte offset this file's own `startxref` names — the value an
    /// appended update's `/Prev` must carry (§7.5.6). Retained at load
    /// because it is not recoverable from the merged view.
    base_startxref: u64,
    /// The physical form of the newest cross-reference section, so a
    /// save can match it instead of normalizing (R33).
    section_shape: SectionShape,
    /// Annex F linearization state, detected at load (R36).
    linearization: Linearization,
    /// Highest object number the cross-reference chain mentions, before
    /// the `/Size` filter — the number a writer must allocate above.
    highest_object_number: u32,
    /// How many cross-reference entries `/Size` suppressed.
    suppressed_by_size: usize,
    /// Which objects a hybrid-reference file hides, and whether pdfcer could
    /// tell (`Pass 281.0`). Default (empty, readable) for every non-hybrid
    /// file and for a recovered base, where the concept does not apply.
    hybrid: crate::xref::HybridPartition,
    /// Every contradiction pdfcer met while loading and decided rather than
    /// refused. Empty for a file that says nothing twice.
    anomalies: Vec<LoadAnomaly>,
    /// The objects of every [`LoadAnomaly::ObjectUnreadable`], for
    /// [`ObjectGraph::unreadable_object`](crate::graph::ObjectGraph::unreadable_object).
    pub(crate) unreadable: HashSet<ObjId>,
    /// `Some` when this document was loaded via **cross-reference
    /// recovery** (decision 013): the stored xref could not be parsed and
    /// the table was rebuilt by scanning. The writer reads this to force a
    /// full rewrite and refuse incremental save (the recovered-base rule);
    /// the CLI/GUI read it to disclose. `None` for every cleanly-loaded
    /// file — recovery lives entirely on the strict-load error path, so a
    /// clean file's flow never sets it.
    recovery: Option<RecoveryReport>,
    /// `Some` when this document was loaded from an **encrypted** file and
    /// successfully decrypted (§7.6, [`crate::crypto`]).
    ///
    /// Holds the configuration, which password opened it, and — privately —
    /// what an incremental save needs to append under the same handler: the
    /// file key and the source bytes as they were before decryption.
    encryption: Option<DocumentEncryption>,
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod tests {
    use super::*;

    thread_local! {
        /// Object-stream decodes attempted on this thread (X039 counter).
        pub(super) static OBJSTM_DECODES: std::cell::Cell<usize> =
            const { std::cell::Cell::new(0) };
    }

    /// Build a small, offset-consistent classic PDF from parts: each
    /// entry in `objects` is (object number, body text); generation 0.
    /// Returns the complete file bytes.
    fn build_pdf(objects: &[(u32, &str)], trailer_extra: &str) -> Vec<u8> {
        let mut buf = b"%PDF-1.4\n".to_vec();
        let mut offsets: Vec<(u32, usize)> = Vec::new();
        for (num, body) in objects {
            offsets.push((*num, buf.len()));
            buf.extend_from_slice(format!("{num} 0 obj\n{body}\nendobj\n").as_bytes());
        }
        let xref_at = buf.len();
        let max_num = objects.iter().map(|(n, _)| *n).max().unwrap_or(0);
        buf.extend_from_slice(format!("xref\n0 {}\n", max_num + 1).as_bytes());
        buf.extend_from_slice(b"0000000000 65535 f\r\n");
        for num in 1..=max_num {
            match offsets.iter().find(|(n, _)| *n == num) {
                Some((_, off)) => {
                    buf.extend_from_slice(format!("{off:010} 00000 n\r\n").as_bytes());
                }
                None => buf.extend_from_slice(b"0000000000 65535 f\r\n"),
            }
        }
        buf.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R {trailer_extra}>>\nstartxref\n{xref_at}\n%%EOF\n",
                max_num + 1
            )
            .as_bytes(),
        );
        buf
    }

    fn minimal_doc() -> Vec<u8> {
        build_pdf(
            &[
                (1, "<< /Type /Catalog /Pages 2 0 R >>"),
                (2, "<< /Type /Pages /Kids [] /Count 0 >>"),
            ],
            "",
        )
    }

    #[test]
    fn loads_minimal_document() {
        let doc = Document::from_bytes(minimal_doc()).unwrap();
        assert_eq!(doc.object_count(), 2);
        assert_eq!(doc.version().to_string(), "1.4");
        let cat = doc.catalog().unwrap();
        assert_eq!(
            cat.get(b"Type").unwrap().as_name().unwrap().as_bytes(),
            b"Catalog"
        );
    }

    #[test]
    fn resolve_follows_references_and_nulls_dangling() {
        let doc = Document::from_bytes(minimal_doc()).unwrap();
        let cat = doc.catalog().unwrap();
        // /Pages resolves through the reference to the Pages dict.
        let pages = doc.resolve(cat.get(b"Pages").unwrap());
        assert_eq!(
            pages.as_dict().unwrap().get(b"Count").unwrap().as_int(),
            Some(0)
        );
        // §7.3.10: dangling → null, not an error.
        let dangling = Object::Reference(ObjId::new(17, 0));
        assert_eq!(*doc.resolve(&dangling), Object::Null);
        // Stale generation → null too.
        let stale = Object::Reference(ObjId::new(2, 9));
        assert_eq!(*doc.resolve(&stale), Object::Null);
    }

    #[test]
    fn reference_cycle_resolves_to_null() {
        // `3 0 obj 3 0 R endobj` — legal syntax, must not loop.
        let doc = Document::from_bytes(build_pdf(
            &[
                (1, "<< /Type /Catalog /Pages 2 0 R >>"),
                (2, "<< /Type /Pages /Kids [] /Count 0 >>"),
                (3, "3 0 R"),
            ],
            "",
        ))
        .unwrap();
        let cyc = Object::Reference(ObjId::new(3, 0));
        assert_eq!(*doc.resolve(&cyc), Object::Null);
    }

    #[test]
    fn provenance_spans_recover_source_bytes() {
        // The whole point of the retained buffer: every object's span
        // slices back to its exact definition bytes.
        let doc = Document::from_bytes(minimal_doc()).unwrap();
        let io = doc.get(ObjId::new(1, 0)).unwrap();
        let raw = io.file_span().unwrap().slice(doc.bytes()).unwrap();
        assert!(raw.starts_with(b"1 0 obj"));
        assert!(raw.ends_with(b"endobj"));
    }

    #[test]
    fn catalog_version_upgrades_header() {
        // §7.5.5: effective version = max(header, catalog /Version).
        let doc = Document::from_bytes(build_pdf(
            &[
                (1, "<< /Type /Catalog /Pages 2 0 R /Version /1.7 >>"),
                (2, "<< /Type /Pages /Kids [] /Count 0 >>"),
            ],
            "",
        ))
        .unwrap();
        assert_eq!(doc.version().to_string(), "1.7");
    }

    #[test]
    fn catalog_version_cannot_downgrade_header() {
        let mut bytes = build_pdf(
            &[
                (1, "<< /Type /Catalog /Pages 2 0 R /Version /1.2 >>"),
                (2, "<< /Type /Pages /Kids [] /Count 0 >>"),
            ],
            "",
        );
        // Bump the header to 1.6; catalog says 1.2; max wins.
        let pos = bytes.windows(3).position(|w| w == b"1.4").unwrap();
        bytes[pos..pos + 3].copy_from_slice(b"1.6");
        let doc = Document::from_bytes(bytes).unwrap();
        assert_eq!(doc.version().to_string(), "1.6");
    }

    /// AMENDED BY `Pass 283.0`, and the old assertion is kept as the second
    /// half rather than deleted.
    ///
    /// This test was right for its time: it asserted that a cross-reference
    /// entry pointing at the wrong object refuses the whole document, *"rather
    /// than guessing which is right"*. pdfcer still does not guess — what
    /// changed is that not-guessing no longer means not-opening. The object
    /// the table promised is treated as **undefined** (§7.3.10), which is the
    /// standard's own answer for an object that is not there, and the operator
    /// is told which one was lost.
    ///
    /// The strict refusal survives by name under [`LoadOptions::strict`], and
    /// the second half of this test is the old one unchanged.
    #[test]
    fn an_object_that_will_not_load_is_unreadable_and_an_undefined_one_is_not() {
        use crate::graph::ObjectGraph;
        let bytes = build_pdf(
            &[
                (1, "<< /Type /Catalog /Pages 2 0 R /X 4 0 R /Y 9 0 R >>"),
                (2, "<< /Type /Pages /Kids [] /Count 0 >>"),
                (3, "(three)"),
                (4, "<< /Odd ) >>"),
            ],
            "",
        );
        let doc = Document::from_bytes(bytes).unwrap();
        assert!(
            doc.unreadable_object(ObjId::new(4, 0)),
            "{:?}",
            doc.load_anomalies()
        );
        // §7.3.10: an undefined object is null, not unreadable.
        assert!(!doc.unreadable_object(ObjId::new(9, 0)));
        assert!(!doc.unreadable_object(ObjId::new(3, 0)));
        assert!(doc.unreadable_in_chain(&Object::Reference(ObjId::new(4, 0))));
        assert!(!doc.unreadable_in_chain(&Object::Reference(ObjId::new(9, 0))));
        assert!(doc.view().unreadable_object(ObjId::new(4, 0)));
    }

    #[test]
    fn an_entry_offset_past_the_end_of_the_file_sends_the_load_to_recovery() {
        let mut bytes = minimal_doc();
        let entry = bytes.windows(8).rposition(|w| w == b" 00000 n").unwrap() - 10;
        bytes[entry..entry + 10].copy_from_slice(b"4294967295");
        let doc = Document::from_bytes(bytes).unwrap();
        let report = doc.recovery().expect("rebuilt by scan");
        assert_eq!(
            report.reason,
            crate::recover::RecoveryReason::EntryOutsideFile
        );
        assert!(crate::page_tree::pages(&doc).is_ok());
    }

    #[test]
    fn an_encrypt_reference_to_no_object_loads_unencrypted_and_says_so() {
        let objects = [
            (1, "<< /Type /Catalog /Pages 2 0 R >>"),
            (2, "<< /Type /Pages /Kids [] /Count 0 >>"),
            (4, "42"),
        ];
        let bytes = build_pdf(&objects, "/Encrypt 9 0 R ");
        let doc = Document::from_bytes(bytes.clone()).unwrap();
        assert!(doc.encryption().is_none());
        assert_eq!(
            doc.load_anomalies(),
            [LoadAnomaly::EncryptUndefined {
                object: ObjId::new(9, 0)
            }]
        );
        assert!(Document::from_bytes_with_options(bytes, None, LoadOptions::strict()).is_err());
        // An object that exists and is not a dictionary is still refused.
        let wrong = build_pdf(&objects, "/Encrypt 4 0 R ");
        assert!(Document::from_bytes(wrong).is_err());
    }

    #[test]
    fn an_object_id_mismatch_is_recorded_by_default_and_refused_under_strict() {
        // Corrupt the xref so object 2's entry points at object 1's offset.
        let bytes = minimal_doc();
        let text = String::from_utf8(bytes.clone()).unwrap();
        let obj1_off = text.find("1 0 obj").unwrap();
        let obj2_off = text.find("2 0 obj").unwrap();
        let entry = format!("{obj2_off:010} 00000 n");
        let entry_pos = text.find(&entry).unwrap();
        let mut corrupted = bytes;
        corrupted[entry_pos..entry_pos + 10].copy_from_slice(format!("{obj1_off:010}").as_bytes());

        // Default: the document opens, object 2 is absent, and the loss is
        // named.
        let doc = Document::from_bytes(corrupted.clone())
            .expect("a table/body disagreement about ONE object is not an unreadable file");
        assert!(doc.get(ObjId::new(2, 0)).is_none());
        assert!(
            doc.load_anomalies().iter().any(|a| matches!(
                a,
                LoadAnomaly::ObjectUnreadable { object, .. } if *object == ObjId::new(2, 0)
            )),
            "{:?}",
            doc.load_anomalies()
        );

        // Strict: the original assertion, unchanged.
        let err =
            Document::from_bytes_with_options(corrupted, None, LoadOptions::strict()).unwrap_err();
        assert!(matches!(err, DocError::ObjectIdMismatch { .. }));
    }

    #[test]
    fn missing_root_is_no_catalog() {
        let mut buf = b"%PDF-1.4\n".to_vec();
        let xref_at = buf.len();
        buf.extend_from_slice(b"xref\n0 1\n0000000000 65535 f\r\n");
        buf.extend_from_slice(
            format!("trailer\n<< /Size 1 >>\nstartxref\n{xref_at}\n%%EOF\n").as_bytes(),
        );
        let doc = Document::from_bytes(buf).unwrap();
        assert!(matches!(doc.catalog(), Err(DocError::NoCatalog)));
    }

    #[test]
    fn stream_with_indirect_length_loads_end_to_end() {
        // §7.3.10 EXAMPLE 3 through the full Document path.
        let doc = Document::from_bytes(build_pdf(
            &[
                (1, "<< /Type /Catalog /Pages 2 0 R >>"),
                (2, "<< /Type /Pages /Kids [] /Count 0 >>"),
                (3, "<< /Length 4 0 R >>\nstream\nhello wo\nendstream"),
                (4, "8"),
            ],
            "",
        ))
        .unwrap();
        let io = doc.get(ObjId::new(3, 0)).unwrap();
        let Object::Stream(s) = &io.value else {
            panic!("not a stream");
        };
        assert_eq!(s.data_span.slice(doc.bytes()).unwrap(), b"hello wo");
    }

    /// A file whose only object stream (object 3, an unknown filter) holds
    /// objects 4..=13, all listed in an uncompressed cross-reference stream.
    fn bad_objstm_with_ten_members() -> Vec<u8> {
        let mut buf = b"%PDF-1.5
"
        .to_vec();
        let bodies = [
            (1, "<< /Type /Catalog /Pages 2 0 R >>".to_string()),
            (2, "<< /Type /Pages /Kids [] /Count 0 >>".to_string()),
            (
                3,
                "<< /Type /ObjStm /N 10 /First 0 /Filter /NoSuchFilter /Length 4 >>
stream
xxxx
endstream"
                    .to_string(),
            ),
        ];
        let mut offsets = Vec::new();
        for (num, body) in &bodies {
            offsets.push(buf.len());
            buf.extend_from_slice(
                format!(
                    "{num} 0 obj
{body}
endobj
"
                )
                .as_bytes(),
            );
        }
        let xref_at = buf.len();
        // /W [1 4 2]: type, field 2, field 3.
        let mut rows: Vec<u8> = Vec::new();
        let mut row = |t: u8, f2: u32, f3: u16| {
            rows.push(t);
            rows.extend_from_slice(&f2.to_be_bytes());
            rows.extend_from_slice(&f3.to_be_bytes());
        };
        row(0, 0, 0xFFFF);
        for off in &offsets {
            row(1, u32::try_from(*off).unwrap(), 0);
        }
        for i in 0..10u16 {
            row(2, 3, i);
        }
        row(1, u32::try_from(xref_at).unwrap(), 0);
        buf.extend_from_slice(
            format!(
                "14 0 obj
<< /Type /XRef /Size 15 /W [1 4 2] /Root 1 0 R /Length {} >>
stream
",
                rows.len()
            )
            .as_bytes(),
        );
        buf.extend_from_slice(&rows);
        buf.extend_from_slice(
            format!(
                "
endstream
endobj
startxref
{xref_at}
%%EOF
"
            )
            .as_bytes(),
        );
        buf
    }

    #[test]
    fn a_failed_object_stream_is_decoded_once_per_load() {
        OBJSTM_DECODES.with(|n| n.set(0));
        let doc = Document::from_bytes(bad_objstm_with_ten_members())
            .expect("one bad object stream is not an unreadable file");
        assert_eq!(OBJSTM_DECODES.with(std::cell::Cell::get), 1);

        let reasons: Vec<(u32, &str)> = doc
            .load_anomalies()
            .iter()
            .filter_map(|a| match a {
                LoadAnomaly::ObjectUnreadable { object, reason } => {
                    Some((object.num, reason.as_str()))
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            reasons.iter().map(|r| r.0).collect::<Vec<_>>(),
            (4..=13).collect::<Vec<_>>(),
            "{reasons:?}"
        );
        assert!(reasons[0].1.contains("could not be decoded"), "{reasons:?}");
        assert!(reasons.iter().all(|r| r.1 == reasons[0].1), "{reasons:?}");

        // Strict: the first failure is still the error.
        let err = Document::from_bytes_with_options(
            bad_objstm_with_ten_members(),
            None,
            LoadOptions::strict(),
        )
        .unwrap_err();
        assert!(matches!(err, DocError::ObjectStream { .. }), "{err:?}");
    }
}
