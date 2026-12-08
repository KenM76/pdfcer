//! The PDF/UA fixups and their report (ISO 14289-1, ISO 14289-2). The edits
//! themselves are `EditSession::fix_pdfua` in pdfcer-core.

use crate::PdfuaReport;

/// One PDF/UA fixup, in the order `EditSession::fix_pdfua` (pdfcer-core) runs them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum PdfuaFixup {
    /// Catalog `/Lang` (`EditSession::set_document_language` (pdfcer-core)).
    Language,
    /// `/DisplayDocTitle` and `dc:title` (`EditSession::set_display_doc_title` (pdfcer-core)).
    DisplayDocTitle,
    /// `/Tabs` on annotated pages (`EditSession::set_pdfua_tab_order` (pdfcer-core)).
    TabOrder,
    /// Untagged content as artifacts (`EditSession::mark_untagged_as_artifacts` (pdfcer-core)).
    Artifacts,
    /// The `pdfuaid` claim (`EditSession::write_pdfua_identification` (pdfcer-core)).
    Identification,
}

impl PdfuaFixup {
    /// A stable lower-case name for reports and JSON.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Language => "language",
            Self::DisplayDocTitle => "display-doc-title",
            Self::TabOrder => "tab-order",
            Self::Artifacts => "artifacts",
            Self::Identification => "identification",
        }
    }
}

/// How one fixup ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum PdfuaFixupOutcome {
    /// It wrote something.
    Applied,
    /// The document already satisfied it; nothing written.
    AlreadyDone,
    /// It was refused; the detail says why. Nothing written.
    Refused,
    /// It was not attempted; the detail says why (e.g. no language given).
    Skipped,
}

impl PdfuaFixupOutcome {
    /// A stable lower-case name for reports and JSON.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Applied => "applied",
            Self::AlreadyDone => "already-done",
            Self::Refused => "refused",
            Self::Skipped => "skipped",
        }
    }
}

/// One fixup's result in a [`FixPdfuaReport`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct PdfuaFixupResult {
    /// Which fixup.
    pub fixup: PdfuaFixup,
    /// How it ended.
    pub outcome: PdfuaFixupOutcome,
    /// What it did, or why not, in a sentence.
    pub detail: String,
}

impl PdfuaFixupResult {
    /// One fixup's result: what ran, how it ended, and why.
    #[doc(hidden)] // workspace-internal: built by pdfcer-core, not API
    #[must_use]
    pub fn new(fixup: PdfuaFixup, outcome: PdfuaFixupOutcome, detail: String) -> Self {
        Self {
            fixup,
            outcome,
            detail,
        }
    }
}

/// What `EditSession::fix_pdfua` (pdfcer-core) may use that the document cannot say.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct FixPdfuaOptions {
    /// The document's language as a BCP 47 tag (`en-US`). Without it, and
    /// with no `/Lang` already, the language fixup is skipped: pdfcer does
    /// not guess a language.
    pub lang: Option<String>,
    /// A title to set when the document should show a different one, or has
    /// none. Without it the existing title is used; with none, the title
    /// fixup is refused.
    pub title: Option<String>,
}

impl FixPdfuaOptions {
    /// Set [`Self::lang`].
    #[must_use]
    pub fn with_lang(mut self, tag: impl Into<String>) -> Self {
        self.lang = Some(tag.into());
        self
    }

    /// Set [`Self::title`].
    #[must_use]
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }
}

/// What `EditSession::fix_pdfua` (pdfcer-core) did and the verdict afterwards.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct FixPdfuaReport {
    /// Each fixup, in the order run.
    pub results: Vec<PdfuaFixupResult>,
    /// What pdfcer inferred or could not reach, in sentences.
    pub disclosures: Vec<String>,
    /// `EditSession::validate_pdfua` (pdfcer-core) run after the fixups.
    pub validation: PdfuaReport,
}

impl FixPdfuaReport {
    /// The report for one `fix_pdfua` run, from its parts.
    #[doc(hidden)] // workspace-internal: built by pdfcer-core, not API
    #[must_use]
    pub fn new(
        results: Vec<PdfuaFixupResult>,
        disclosures: Vec<String>,
        validation: PdfuaReport,
    ) -> Self {
        Self {
            results,
            disclosures,
            validation,
        }
    }

    /// Whether the `pdfuaid` claim is now in the document.
    #[must_use]
    pub fn identified(&self) -> bool {
        self.results.iter().any(|r| {
            r.fixup == PdfuaFixup::Identification
                && matches!(
                    r.outcome,
                    PdfuaFixupOutcome::Applied | PdfuaFixupOutcome::AlreadyDone
                )
        })
    }
}
