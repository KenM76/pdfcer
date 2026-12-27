//! The exit-code constants; the contract is documented on `mod exit` in `main.rs`.

/// Everything succeeded.
pub const SUCCESS: u8 = 0;
/// A generic runtime failure with no more specific code.
pub const RUNTIME_ERROR: u8 = 1;
// 2 is reserved by clap for CLI-usage / argument-parse errors.
/// The input file could not be opened or read (not found, permission
/// denied, I/O error). Maps from [`pdfcer_model::PdfError::Io`].
pub const IO_ERROR: u8 = 3;
/// The input is not a PDF, or its header is malformed. Maps from
/// [`pdfcer_model::PdfError::MissingHeader`] /
/// [`pdfcer_model::PdfError::MalformedVersion`].
pub const NOT_A_PDF: u8 = 4;
/// `round-trip`: the save completed, the output reloads, but it is
/// **not byte-identical** to the input where the mode promised it
/// would be.
///
/// This is the Pass 3.0 headline gate's failure code. It is
/// deliberately distinct from [`RUNTIME_ERROR`]: nothing crashed and
/// nothing refused — pdfcer produced a working PDF that differs from
/// its input, which is a violation of `ARCHITECTURE.md` §5's
/// round-trip invariant and a *correctness* result, not an error.
/// A corpus script needs to count these separately.
pub const NOT_BYTE_IDENTICAL: u8 = 5;
/// `round-trip`: the save produced bytes, but `pdfcer-core` could not
/// load them back.
///
/// Strictly worse than [`NOT_BYTE_IDENTICAL`] — the writer emitted a
/// file that is not a valid PDF by pdfcer's own reckoning.
pub const RELOAD_FAILED: u8 = 6;
/// `round-trip`: the output reloads, but re-rendering page 1 at the
/// same scale produces a **different raster** than the input does.
///
/// The semantic oracle. Byte identity is a syntactic claim; this is
/// the one that says the document still *means* the same thing.
/// Available only because the render stack shipped before the
/// writer.
pub const RASTER_DIFFERS: u8 = 7;
/// `round-trip`: pdfcer **refused** the requested save by name — e.g.
/// a full rewrite of a §7.5.8.4 hybrid-reference file, which would
/// destroy the file's pre-1.5 readability.
///
/// A refusal is a correct outcome, not a defect, so it gets its own
/// code: a corpus run must be able to tally "declined, by name" apart
/// from "produced a wrong file".
pub const SAVE_REFUSED: u8 = 8;
/// An **edit** was refused by name before any save was attempted —
/// a rotation that is not a multiple of 90 (ISO 32000-1 Table 30), a
/// page index past the end of the document, a malformed `/Info`.
///
/// Distinct from [`SAVE_REFUSED`] (which is about writing) and from
/// [`RUNTIME_ERROR`] (which is about failing): the document was
/// readable and pdfcer declined to perform the operation as asked.
/// A batch script needs to tell "this file is unsuitable for this
/// edit" apart from "this file is broken". `redact-apply` also returns
/// it, writing nothing, when removed text is still drawn.
pub const EDIT_REFUSED: u8 = 9;
/// A redaction **apply** completed the removal but the diligence
/// carrier sweep disclosed a residual it could not scrub (XFA, a
/// structure-tree ActualText copy, an embedded file), and the operator
/// did **not** pass `--acknowledge-residuals`. The output was still
/// written (the covered content IS removed), but the non-zero code
/// forces a script to see the disclosure — the refusal-acknowledgement
/// gate (ui-spec §4.4): no path where partial reads as complete.
/// Also returned, with the file written, when the absence check could
/// not say `verified` and `--acknowledge-unverified` was not passed.
pub const REDACTION_RESIDUALS: u8 = 10;
/// The document **opened**, but only via cross-reference **recovery**
///: its stored cross-reference table could not be parsed
/// and pdfcer rebuilt it by scanning for `N G obj` headers
/// (rebuild-by-scan). The content is available, but a batch script
/// needs to tell "opened clean" from "opened via recovery" — a
/// recovered document forces a full-rewrite save (incremental is
/// refused) and its bytes were reconstructed, not read as authored.
/// A distinct, documented status per the R20 counted-diagnostics
/// tradition (fuzzy-never-sneaky).
pub const OPENED_VIA_RECOVERY: u8 = 11;
/// `verify-signatures`: at least one signature FAILED integrity — the
/// bytes under it were altered after signing, or its signature value
/// does not verify with its own certificate. The output was printed;
/// this is the one exit code a script must treat as "do not trust
/// this document".
pub const SIGNATURE_FAILED: u8 = 12;
/// `verify-signatures`: no signature failed, but at least one could
/// not be verified — a subfilter, algorithm or curve pdfcer does not
/// implement, a malformed CMS, a missing certificate. Named in the
/// output. Distinct from `SIGNATURE_FAILED`
/// because "pdfcer cannot say" is not "the document was tampered with".
pub const SIGNATURE_UNVERIFIABLE: u8 = 13;
/// `optimize`: the rewrite would not be strictly smaller than the input
/// and removes nothing, so nothing was written (decision 191). Not a
/// failure: the input is already as small as the chosen settings make
/// it. A run that removes something (clean-up, `--discard`) is written
/// and exits 0 even when it is not smaller.
pub const NOT_SMALLER: u8 = 14;
/// `optimize --target-size`: even the lossiest budget step is larger
/// than the target. The closest file was still written (unless
/// `--dry-run`) and the report names every step tried.
pub const OVER_BUDGET: u8 = 15;
/// `compare --exit-code`: the compared text differs. The report was
/// printed. Without `--exit-code` a completed comparison exits 0.
pub const DOCUMENTS_DIFFER: u8 = 16;
/// `print`: the network printer could not be reached, or CUPS's `lp`
/// is not installed. Nothing was sent.
pub const PRINTER_UNREACHABLE: u8 = 17;
/// `preflight` / `validate-pdfx`: an error-severity rule produced a
/// finding, or findings were dropped at the cap. The report was printed.
pub const PREFLIGHT_FAILED: u8 = 18;
/// The subcommand exists but this build cannot run it (a feature or a
/// model is absent). Distinct code so a script can tell "this build
/// cannot do that" apart from a real failure.
pub const UNIMPLEMENTED: u8 = 64;
