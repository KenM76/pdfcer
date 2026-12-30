//! Save options: producer policy, RC4 handling, edited-stream compression and the xref/trailer EOL choices.

/// What [`save_full`](super::save_full) does with `/Producer` (§14.3.3 Table 317).
///
/// ## Why this is a policy knob and not a constant
///
/// Decision 001 §6.1 obligation 6 — restated as decision 007's R41 at
/// its actual enforcement point, which is this module — requires that
/// pdfcer leave **no non-suppressible output fingerprint**. No build
/// hash, no edition marker, no producer id the operator cannot turn
/// off. This is the structural prevention of the specific behavior that
/// disqualified `oxidize-pdf` as a foundation for pdfcer.
///
/// [`save_incremental`](super::save_incremental) has no such knob **by construction**: it never
/// rewrites `/Info` at all, because doing so would mean appending a
/// revision to a document the operator did not change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum ProducerPolicy {
    /// Emit `/Producer (pdfcer <version>)` into an existing document
    /// information dictionary. The default for a full rewrite, which is
    /// an operator-initiated act of authorship rather than a
    /// passthrough.
    ///
    /// **Only rewrites an `/Info` that already exists.** If the base
    /// document has no information dictionary, none is created. That is
    /// a deliberate narrowing of "sets `/Producer`": manufacturing an
    /// `/Info` object on a file that had none is exactly the
    /// stamp-our-name-on-everything behavior R41 exists to prevent, in
    /// miniature. The narrowing is recorded rather than silent.
    ///
    /// ## Contrast with an operator metadata edit (Pass 3.1)
    ///
    /// `pdfcer_core::edit::OutputMut::set_info_field` **does** create an
    /// `/Info` dictionary when the base file has none, and that is not
    /// an inconsistency. R41 forbids pdfcer writing *its own* identity
    /// into a file the operator did not ask it to mark. An operator who
    /// types a document title has asked, explicitly, for exactly that
    /// dictionary to exist and to say exactly that. The distinction the
    /// rule actually draws is **who authored the value**, not whether
    /// the object is new:
    ///
    /// | | writes `/Info` | creates `/Info` | why |
    /// |---|---|---|---|
    /// | `ProducerPolicy::Set` | yes | **no** | pdfcer authored it; creating a whole object to hold a producer id is a fingerprint |
    /// | operator metadata edit | yes | **yes** | the operator authored it and asked for it by name |
    /// | `save_incremental`, no edit | **no** | no | nothing changed, so nothing is written |
    #[default]
    Set,
    /// Leave `/Info` byte-untouched. Required for any byte-comparison
    /// harness, and available to operators who want a rewrite that is
    /// as close to a passthrough as a rewrite can be.
    Preserve,
}

/// The producer string [`ProducerPolicy::Set`] writes.
///
/// Deliberately just the crate name and version: **no build hash, no
/// timestamp, no edition marker, no host identifier** (R41). Anything
/// that varies between two builds of the same version would make
/// pdfcer's output non-reproducible and would be a fingerprint.
#[must_use]
pub fn producer_string() -> String {
    format!("pdfcer {}", env!("CARGO_PKG_VERSION"))
}

/// Whether an incremental save of an RC4-encrypted document keeps the
/// document's RC4 handler. Set with
/// [`Document::set_rc4_append`](crate::document::Document::set_rc4_append).
///
/// RC4 is deprecated in ISO 32000-2 (§7.6.2) and pdfcer never chooses it;
/// this only decides whether an existing RC4 document can take an
/// incremental edit. Decision 190.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Rc4Append {
    /// Refuse the save with [`WriteError::Rc4AppendRefused`](super::WriteError::Rc4AppendRefused). The default.
    #[default]
    Refuse,
    /// Append under the document's RC4 key. Existing signatures stay valid;
    /// the save reports how many objects reused a keystream in
    /// [`SaveReport::rc4_keystream_reused`](super::SaveReport::rc4_keystream_reused).
    Preserve,
}

/// Whether a document opened without its password
/// ([`DocumentEncryption::has_key`](crate::document::DocumentEncryption::has_key)
/// is `false`) may gain a new attachment. Set with
/// [`Document::set_unencrypted_attachments`](crate::document::Document::set_unencrypted_attachments).
///
/// Such a document encrypts its embedded files and nothing else (ISO 32000-1
/// §7.6.5, `/EFF`), and a password-less open has no key to encrypt another one
/// with. The new file can only be stored unencrypted, beside encrypted
/// neighbours. That is allowed unless the caller refuses it, and every save
/// that does it says so: a shell must show
/// [`KeylessSave::unencrypted_attachments`](super::KeylessSave::unencrypted_attachments)
/// to the operator each time it is not empty.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum UnencryptedAttachments {
    /// Refuse the attachment: the verb with its own error, the save with
    /// [`WriteError::AttachmentKeyUnavailable`](super::WriteError::AttachmentKeyUnavailable).
    /// For a caller that will not have an unencrypted file beside encrypted
    /// ones.
    Refuse,
    /// Store the new embedded file unencrypted, under its own `/Identity`
    /// crypt filter (§7.4.10, §7.6.5) so no reader decrypts it. The save
    /// names it in [`KeylessSave::unencrypted_attachments`](super::KeylessSave::unencrypted_attachments).
    #[default]
    Allow,
}

/// Options controlling a save.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct SaveOptions {
    /// `/Producer` handling for [`save_full`](super::save_full). Ignored by
    /// [`save_incremental`](super::save_incremental), which never touches `/Info`.
    pub producer: ProducerPolicy,
    /// Which of §7.5.4's three permitted two-byte terminators ends a
    /// classic cross-reference **entry** (spec ambiguity `EOL-A1`, R169).
    ///
    /// Default [`XrefEntryEol::SpaceLf`] — the form pdfcer has always
    /// emitted. **Evidence tier (c), downgrade pending**: the spec RAG
    /// calls `SP LF` *"the common choice"* but the register's §11.3 flags
    /// that the claim carries no citation and should either gain one or
    /// drop to tier (d).
    ///
    /// Applies to **newly written** cross-reference entries only, so an
    /// incremental save changes nothing about the base revision's bytes.
    pub xref_entry_eol: XrefEntryEol,
    /// Whether an end-of-line byte follows the final `%%EOF` (spec
    /// ambiguity `EOL-A2`, R169).
    ///
    /// Default [`TrailingEol::Lf`] — what pdfcer has always emitted.
    /// **Evidence tier (d)**, a reasoned guess and the safe side of one:
    /// §7.2.3 needs an EOL before a following `N G obj` on the append
    /// path anyway, and a trailing EOL never breaks a backward `%%EOF`
    /// scan.
    pub trailing_eol: TrailingEol,
    /// How an **edited** stream whose source was `/FlateDecode` is written.
    ///
    /// Default [`EditedStreamCompression::KeepSourceFilter`]: edit routes
    /// stage decoded bytes, so without this a 1.6 MB compressed content
    /// stream is saved as 14 MB of plain text.
    pub edited_stream_compression: EditedStreamCompression,
}

/// How a save writes an edited stream whose base-revision value was
/// compressed with `/FlateDecode` (§7.4.4) and whose edited value carries
/// no filter.
///
/// Applies only to that case: untouched streams are copied as they were,
/// an edited stream that still declares a filter is written as it is, and
/// a stream with no base value (created by the session) is written as
/// authored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EditedStreamCompression {
    /// Re-apply `/FlateDecode` (no predictor), keeping the producer's
    /// choice to compress. **The default.**
    #[default]
    KeepSourceFilter,
    /// Write the edited bytes unfiltered — larger, but readable in a text
    /// editor.
    AsAuthored,
}

impl SaveOptions {
    /// Options that leave every byte pdfcer did not have to change
    /// exactly as it was — the settings the round-trip harness and the
    /// per-object byte-identity gate run under.
    ///
    /// The two §7.5 end-of-line knobs stay at their **defaults** here
    /// rather than tracking the operator's persisted choice, and that is
    /// deliberate: `identity()` names a byte-comparison posture, and a
    /// harness whose expected bytes depend on a settings file is a harness
    /// that fails on one machine and passes on another. An operator-facing
    /// save path applies the persisted values explicitly; this one does
    /// not, and says so.
    #[must_use]
    pub fn identity() -> Self {
        Self {
            producer: ProducerPolicy::Preserve,
            xref_entry_eol: XrefEntryEol::default(),
            trailing_eol: TrailingEol::default(),
            edited_stream_compression: EditedStreamCompression::default(),
        }
    }

    /// Set how an edited, formerly Flate-compressed stream is written,
    /// consuming and returning `self`.
    #[must_use]
    pub const fn with_edited_stream_compression(mut self, c: EditedStreamCompression) -> Self {
        self.edited_stream_compression = c;
        self
    }

    /// Set the classic cross-reference entry terminator (`EOL-A1`),
    /// consuming and returning `self`.
    ///
    /// **BYTES blast radius.** Every value §7.5.4 permits is conforming,
    /// so this changes bytes and nothing else; it exists so an operator
    /// matching another tool's output byte-for-byte can.
    #[must_use]
    pub const fn with_xref_entry_eol(mut self, eol: XrefEntryEol) -> Self {
        self.xref_entry_eol = eol;
        self
    }

    /// Set whether a trailing end-of-line follows `%%EOF` (`EOL-A2`),
    /// consuming and returning `self`.
    #[must_use]
    pub const fn with_trailing_eol(mut self, eol: TrailingEol) -> Self {
        self.trailing_eol = eol;
        self
    }

    /// Set the `/Producer` policy, consuming and returning `self`.
    ///
    /// A setter rather than a struct-literal field because
    /// `SaveOptions` is `#[non_exhaustive]`: downstream crates
    /// (`pdfcer`, `pdfce-gui`, the round-trip harness) cannot use a
    /// struct expression at all, and adding an option in a later Pass
    /// must not be a breaking change for them.
    #[must_use]
    pub const fn with_producer(mut self, producer: ProducerPolicy) -> Self {
        self.producer = producer;
        self
    }
}

/// Which of §7.5.4's three permitted two-byte terminators ends a classic
/// cross-reference **entry** (spec ambiguity `EOL-A1`).
///
/// # The choice being made
///
/// §7.5.4 fixes the entry at exactly 20 bytes and permits three, and only
/// three, forms for bytes 18–19. `LF CR`, a bare `LF`, a bare `CR`,
/// `SP SP` and `SP CR LF` are **not** legal and are deliberately not
/// offered here — a settings file is not a licence to emit a
/// non-conforming file.
///
/// # Default: [`Self::MatchSource`] — the register's own recommendation
///
/// **Changed on the operator's ruling of 2026-08-08** ("change the shipped
/// default so that we match the file's existing 2-byte EOL"), replacing a
/// fixed `SP LF`.
///
/// `iso32000__ref__ambiguity_settings_register.md` §5.11 recommended
/// exactly this and pdfcer shipped the fixed form anyway, because
/// implementing "match the source" needed an observation of the base
/// file's bytes that no channel carried. The register said plainly that
/// the shipped default was *"arguably wrong on pdfcer's own invariant"*,
/// and it was right: **rule 3 says objects pdfcer did not logically touch
/// are re-emitted byte-identical, and a full rewrite of a `CR LF` file
/// under a fixed `SP LF` changes two bytes in every entry of the table.**
/// On a 5,000-object file that is a 10,000-byte diff in a document nobody
/// edited — the exact diff minimal-diff editing exists to prevent.
///
/// The channel now exists: [`crate::xref::observed_entry_eol`] reads the
/// form back out of the base file, and the writer resolves
/// [`Self::MatchSource`] against it. This is the same idea
/// `Document::section_shape` already served at a coarser grain — *the base
/// file's own form* (R33) — one level finer.
///
/// **Evidence tier is no longer (d)-shaped at all**, which is the quiet
/// win here. The old default rested on the RAG's uncited claim that
/// `SP LF` is *"the common choice"* — flagged in the register's §11.3 as
/// carrying no source and pending a downgrade. The new default rests on
/// nothing external: it derives the answer from the file in front of it,
/// so there is no guess left to grade. The uncited claim now governs only
/// the fallback, where there is genuinely nothing to match.
///
/// **BYTES blast radius, zero render effect.** Every value is conforming,
/// so no operator disclosure is needed when one is chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum XrefEntryEol {
    /// Write whichever of the three forms the file being saved already
    /// used, falling back to `SP LF` when there is nothing to match.
    ///
    /// **The shipped default.** "Nothing to match" means a
    /// cross-reference *stream* file (§7.5.8 is binary and has no entry
    /// EOL), a file whose table is non-conforming at that position, or a
    /// document pdfcer assembled from nothing — see
    /// [`crate::xref::observed_entry_eol`].
    #[default]
    MatchSource,
    /// Always `SP LF` (`20 0A`), whatever the source used.
    SpaceLf,
    /// Always `SP CR` (`20 0D`).
    SpaceCr,
    /// Always `CR LF` (`0D 0A`).
    CrLf,
}

impl XrefEntryEol {
    /// The concrete two bytes to emit, resolving [`Self::MatchSource`]
    /// against the file being saved.
    ///
    /// `base` is the bytes of the document this save is derived from —
    /// empty for a document assembled from nothing. Kept as a method on
    /// the setting rather than a branch in the writer so that every
    /// caller resolves it the same way; a second resolution site is how
    /// an incremental save and a full rewrite would come to disagree
    /// about the same file.
    #[must_use]
    pub fn resolve(self, base: &[u8]) -> Self {
        match self {
            Self::MatchSource => crate::xref::observed_entry_eol(base).unwrap_or(Self::SpaceLf),
            other => other,
        }
    }

    /// The two bytes themselves. [`Self::MatchSource`] resolves to the
    /// fallback here, so callers that have a base file must call
    /// [`Self::resolve`] first.
    #[must_use]
    pub const fn bytes(self) -> [u8; 2] {
        match self {
            Self::SpaceLf | Self::MatchSource => *b" \n",
            Self::SpaceCr => *b" \r",
            Self::CrLf => *b"\r\n",
        }
    }
}

/// Whether the writer puts an end-of-line byte after the final `%%EOF`
/// (spec ambiguity `EOL-A2`).
///
/// # The disagreement being resolved
///
/// §7.5.1 requires every line to be EOL-terminated; §7.5.5 says the last
/// line *"contains only"* `%%EOF`. **Both readings are self-consistent and
/// the standard does not choose between them.**
///
/// # Default: [`Self::Lf`] — **EVIDENCE TIER (d)**
///
/// Tier (d) — **a guess**, and the safe side of one: §7.2.3 requires the
/// incremental-append path to have an EOL before a following `12 0 obj`
/// anyway, and a trailing EOL never breaks a reader's backward `%%EOF`
/// scan. Low value as a knob; it exists because the choice is currently
/// hard-coded, is labelled in the source as a recorded spec ambiguity, and
/// an engineer who finds that label will ask where the switch is.
///
/// **BYTES blast radius — one byte.** No disclosure needed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TrailingEol {
    /// Terminate the `%%EOF` line with `LF`. **The shipped default.**
    #[default]
    Lf,
    /// End the file at the final `F` of `%%EOF`.
    None,
}
