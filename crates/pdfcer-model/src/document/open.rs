//! Opening a document: the path, byte and password entry points.

use super::*;

impl Document {
    /// Load a document from a file on disk.
    ///
    /// # Errors
    ///
    /// [`DocError`] — I/O, header, xref, or object-level failure; every
    /// variant carries the offending offset/object for diagnostics.
    pub fn load(path: &Path) -> Result<Self, DocError> {
        Self::from_bytes(std::fs::read(path)?)
    }

    /// Load a document from disk, supplying a password for an encrypted file.
    ///
    /// `password` is `None` to mean "no password known" — which is **not** the
    /// same as an empty password. §7.6.3.1 requires a reader to try the empty
    /// user password first and silently in *either* case, so `None` still
    /// opens a permissions-only document with no prompt; what `None` means is
    /// that if that fails, there is nothing else to try and the load returns
    /// [`DocError::PasswordRequired`].
    ///
    /// Either the user or the owner password opens the document
    /// (§7.6.3.1). Which one it was is reported by
    /// [`Document::encryption`].
    ///
    /// # Errors
    ///
    /// [`DocError`] — as [`Document::load`], plus [`DocError::Encryption`] for
    /// a configuration pdfcer will not decrypt and
    /// [`DocError::PasswordRequired`] when no supplied password authenticated.
    pub fn load_with_password(path: &Path, password: Option<&[u8]>) -> Result<Self, DocError> {
        Self::from_bytes_with_password(std::fs::read(path)?, password)
    }

    /// Load a document from disk under explicit [`LoadOptions`] — the
    /// path-shaped twin of [`Document::from_bytes_with_options`].
    ///
    /// Every shell opens a file, so the tolerant-versus-strict choice is
    /// offered on the path entry point too. Re-loading under
    /// [`LoadOptions::new().with_duplicate_keys(DuplicateKeyPolicy::KeepFirst)`]
    /// is the operator's intervention; [`Document::load_anomalies`] tells a
    /// shell there was a decision to intervene in.
    ///
    /// [`LoadOptions::new().with_duplicate_keys(DuplicateKeyPolicy::KeepFirst)`]: LoadOptions::with_duplicate_keys
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use std::path::Path;
    /// use pdfcer_model::document::{Document, LoadOptions};
    /// use pdfcer_model::parser::DuplicateKeyPolicy;
    ///
    /// let path = Path::new("drawing.pdf");
    /// let doc = Document::load(path)?;
    /// if !doc.load_anomalies().is_empty() {
    ///     // Offer the operator the other reading; nothing forces them to take it.
    ///     let other = Document::load_with_options(
    ///         path,
    ///         None,
    ///         LoadOptions::new().with_duplicate_keys(DuplicateKeyPolicy::KeepFirst),
    ///     )?;
    ///     let _ = other;
    /// }
    /// # Ok::<(), pdfcer_model::document::DocError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`DocError`] — as [`Document::load_with_password`]. Under
    /// [`LoadOptions::strict()`] this refuses every malformation `Pass 283.0`
    /// taught the loader to decide.
    pub fn load_with_options(
        path: &Path,
        password: Option<&[u8]>,
        options: LoadOptions,
    ) -> Result<Self, DocError> {
        Self::from_bytes_with_options(std::fs::read(path)?, password, options)
    }

    /// Load a document from bytes (takes ownership — the buffer is
    /// retained for the document's lifetime; see module docs).
    ///
    /// # Errors
    ///
    /// [`DocError`] — see [`Document::load`].
    pub fn from_bytes(buf: Vec<u8>) -> Result<Self, DocError> {
        Self::from_bytes_with_password(buf, None)
    }

    /// Load a COS-family file whose header is NOT `%PDF-` — a `%PPKLITE-`
    /// address book or a `%FDF-` file — reusing the exact tokenizer, classic-
    /// xref parser and object assembly the strict PDF path uses (`Pass 10.2`).
    ///
    /// `markers` are the accepted first-line tokens (e.g. `[b"%PPKLITE-"]`).
    /// Only the STRICT path runs: there is no rebuild-by-scan recovery (these
    /// files are written by Acrobat and well-formed; a malformed one is an
    /// error, not a file to guess at) and no password (a trust store carries no
    /// `/Encrypt`). The result is an ordinary [`Document`] — `get`, `trailer`,
    /// `resolve` and the [`crate::graph::ObjectGraph`] impl all work — so a
    /// reader (e.g. [`crate::trust_store`]) walks it with the normal object
    /// model instead of a bespoke parser.
    ///
    /// # Errors
    ///
    /// [`DocError::Header`] if none of `markers` matches; [`DocError::Xref`] if
    /// the cross-reference chain does not parse; other [`DocError`] object-level
    /// failures as [`from_bytes_with_password`](Self::from_bytes_with_password).
    #[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
    pub fn from_cos_bytes(buf: Vec<u8>, markers: &[&[u8]]) -> Result<Self, DocError> {
        let header_version = crate::probe_cos_header(&buf, markers).map_err(DocError::Header)?;
        let mut loaded = xref::load_xref_chain(&buf).map_err(DocError::Xref)?;
        loaded.hide_above_size();
        let hybrid = loaded.hybrid_partition();
        Self::assemble(
            buf,
            header_version,
            loaded.table,
            loaded.trailer,
            loaded.startxref,
            loaded.newest_shape,
            loaded.highest_object_number,
            loaded.suppressed_by_size,
            hybrid,
            None,
            Credential::Password(None),
            LoadOptions::default(),
        )
    }

    /// Load a document from bytes, supplying a password for an encrypted file.
    ///
    /// See [`Document::load_with_password`] for what `None` means (it is not
    /// the empty password).
    ///
    /// # Errors
    ///
    /// [`DocError`] — see [`Document::load_with_password`].
    pub fn from_bytes_with_password(
        buf: Vec<u8>,
        password: Option<&[u8]>,
    ) -> Result<Self, DocError> {
        Self::from_bytes_with_options(buf, password, LoadOptions::default())
    }

    /// Load a document, choosing how its self-contradictions are decided
    /// (`Pass 283.0`).
    ///
    /// The intervention half of the operator's ruling: a shell that has shown
    /// the operator what pdfcer chose (via [`Document::load_anomalies`]) and
    /// been told to take the other value re-loads the same bytes through here.
    /// Everything else is identical to [`Document::from_bytes_with_password`],
    /// which is this with the defaults.
    ///
    /// # Errors
    ///
    /// [`DocError`] — see [`Document::load_with_password`].
    pub fn from_bytes_with_options(
        buf: Vec<u8>,
        password: Option<&[u8]>,
        options: LoadOptions,
    ) -> Result<Self, DocError> {
        Self::from_bytes_inner(buf, Credential::Password(password), options)
    }

    /// Load `buf` — bytes produced by saving this document incrementally —
    /// decrypting under this document's file key and access, with no
    /// password. An unencrypted document loads `buf` like
    /// [`Document::from_bytes`].
    ///
    /// The contract is that `buf` keeps this document's `/Encrypt` and
    /// `/ID[0]` (an incremental save carries both, ISO 32000-2 §7.6.3); bytes
    /// from anywhere else decrypt to noise.
    ///
    /// # Errors
    ///
    /// [`DocError`] — see [`Document::load`].
    pub fn reopen_appended(&self, buf: Vec<u8>) -> Result<Self, DocError> {
        let credential = match &self.encryption {
            Some(e) => Credential::Reuse(e),
            None => Credential::Password(None),
        };
        Self::from_bytes_inner(buf, credential, LoadOptions::default())
    }

    fn from_bytes_inner(
        buf: Vec<u8>,
        credential: Credential<'_>,
        options: LoadOptions,
    ) -> Result<Self, DocError> {
        // 1. Header (§7.5.2 via the Pass 0 probe).
        match crate::probe_header(&buf) {
            // Header OK: try the strict §7.5.5 cross-reference load.
            Ok(header_version) => match xref::load_xref_chain(&buf) {
                Ok(mut loaded) => {
                    if entry_outside_file(&loaded.table, buf.len())
                        && let Ok(rec) =
                            recover::recover(&buf, recover::RecoveryReason::EntryOutsideFile)
                    {
                        return Self::assemble_recovered(
                            buf,
                            Some(header_version),
                            rec,
                            credential,
                        );
                    }
                    loaded.apply_size_policy(options.size);
                    let hybrid = loaded.hybrid_partition();
                    let size_note = size_under_reported(&loaded);
                    let renumber_note =
                        (loaded.shifted_subsections > 0).then_some(LoadAnomaly::XrefRenumbered {
                            subsections: loaded.shifted_subsections,
                        });
                    let mut doc = Self::assemble(
                        buf,
                        header_version,
                        loaded.table,
                        loaded.trailer,
                        loaded.startxref,
                        loaded.newest_shape,
                        loaded.highest_object_number,
                        loaded.suppressed_by_size,
                        hybrid,
                        None,
                        credential,
                        options,
                    )?;
                    doc.anomalies
                        .extend(size_note.into_iter().chain(renumber_note));
                    Ok(doc)
                }
                // The strict path failed. Decision 013: attempt
                // rebuild-by-scan recovery, but ONLY on the specific
                // failure kinds that mean the cross-reference machinery is
                // unparseable — never on a future unknown kind
                // (`recovery_reason_for` returns `None`). A recovered
                // `/Encrypt` is decrypted under the same credential.
                Err(e) => match recover::recovery_reason_for(&e.kind) {
                    None => Err(DocError::Xref(e)),
                    Some(reason) => match recover::recover(&buf, reason) {
                        Ok(rec) => {
                            Self::assemble_recovered(buf, Some(header_version), rec, credential)
                        }
                        Err(other) => Err(DocError::Recovery(other)),
                    },
                },
            },
            // Header probe failed ("not a PDF", offset-start, leading junk).
            // Rebuild-by-scan is header-independent (absolute offsets), so
            // it also opens an offset-start file (decision 007 §10 item 6).
            // Attempt recovery, but succeed ONLY if the scan finds objects
            // AND a `/Catalog`; otherwise the ORIGINAL header error stands
            // ("not a PDF").
            Err(header_err) => match recover::recover(&buf, recover::RecoveryReason::MissingHeader)
            {
                Ok(rec) => Self::assemble_recovered(buf, None, rec, credential),
                Err(_) => Err(DocError::Header(header_err)),
            },
        }
    }
}

/// Whether an in-use entry (ISO 32000-2 §7.5.4: its offset is "the byte
/// offset of the object, starting from the beginning of the PDF file") names
/// a byte the file does not have. Such a table is provably wrong about that
/// object, so the document is rebuilt by scan; when the scan finds no
/// document the strict reading stands and the object is undefined (§7.3.10).
fn entry_outside_file(table: &xref::XrefTable, len: usize) -> bool {
    table.iter().any(|(_, entry)| {
        matches!(entry, xref::XrefEntry::InUse { offset, .. }
            if usize::try_from(offset).map_or(true, |o| o >= len))
    })
}

/// The disclosure for entries an under-reported `/Size` would have hidden and
/// [`xref::size::SizePolicy::KeepListedEntries`] kept (`Pass 970.0`).
fn size_under_reported(loaded: &xref::LoadedXref) -> Option<LoadAnomaly> {
    let kept = xref::size::entries_at_or_above_size(&loaded.table, &loaded.trailer);
    (kept > 0).then(|| LoadAnomaly::SizeUnderReported {
        size: xref::size::trailer_size(&loaded.trailer).unwrap_or(0),
        highest: loaded.highest_object_number,
        kept,
    })
}
