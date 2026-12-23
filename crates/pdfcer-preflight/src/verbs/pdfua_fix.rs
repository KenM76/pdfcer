//! The PDF/UA fixups and the run that applies them in order and
//! re-validates (ISO 14289-1, ISO 14289-2), over a [`PdfuaFixHost`].

use super::conversion_txn::UndoGroupHost;
use super::ua_title::{Source, TitleOutcome};
use crate::pdfua_fixup::{
    FixPdfuaOptions, FixPdfuaReport, PdfuaFixup, PdfuaFixupOutcome, PdfuaFixupResult,
};
use crate::{PdfuaPart, PdfuaReport, lang_well_formed};
use pdfcer_session::kind::CommandKind;

/// What marking untagged content as artifacts did, as a fixup reports it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct ArtifactSummary {
    /// Content sequences marked.
    pub sequences: usize,
    /// Content items inside them.
    pub items: usize,
    /// Pages that gained a mark.
    pub pages_marked: usize,
    /// `(page index, reason)` for each page left unmarked.
    pub skipped: Vec<(usize, String)>,
    /// What a shell must show.
    pub disclosures: Vec<String>,
}

/// The session verbs the PDF/UA fixups drive. `Error` is rendered into the
/// fixup's refusal text and nothing more.
pub trait PdfuaFixHost: UndoGroupHost {
    /// The session's edit error.
    type Error: std::fmt::Display;
    /// Refuse when the document's permissions or certification forbid a
    /// metadata edit.
    ///
    /// # Errors
    ///
    /// The session's refusal.
    fn check_metadata_edit(&self) -> Result<(), Self::Error>;
    /// Set `/Lang`; `true` when anything changed.
    ///
    /// # Errors
    ///
    /// A malformed tag, or the edit gates.
    fn set_document_language(&mut self, tag: &str) -> Result<bool, Self::Error>;
    /// The document's `/Lang`, when it states one.
    fn document_language(&self) -> Option<String>;
    /// Set `/Tabs /S` where `part` forbids the page's order; the pages
    /// changed.
    ///
    /// # Errors
    ///
    /// The edit gates.
    fn set_pdfua_tab_order(&mut self, part: PdfuaPart) -> Result<Vec<usize>, Self::Error>;
    /// Set `/DisplayDocTitle` and the title it shows.
    ///
    /// # Errors
    ///
    /// The edit gates.
    fn set_display_doc_title(&mut self, title: Option<&str>) -> Result<TitleOutcome, Self::Error>;
    /// Mark every page's untagged content as artifacts.
    ///
    /// # Errors
    ///
    /// The document is untagged, or the edit gates.
    fn mark_untagged_as_artifacts(&mut self) -> Result<ArtifactSummary, Self::Error>;
    /// Write the PDF/UA identification; `true` when anything was written.
    ///
    /// # Errors
    ///
    /// The claim is withheld, or the edit gates.
    fn write_pdfua_identification(&mut self, part: PdfuaPart) -> Result<bool, Self::Error>;
    /// Validate the session as it stands.
    fn validate_pdfua(&self, part: PdfuaPart) -> PdfuaReport;
}

/// Run every fixup in order, as one undo entry, and re-validate.
///
/// # Errors
///
/// The metadata edit gate; each fixup's own refusal is a result.
pub fn fix_pdfua<H: PdfuaFixHost>(
    host: &mut H,
    part: PdfuaPart,
    options: &FixPdfuaOptions,
) -> Result<FixPdfuaReport, H::Error> {
    host.check_metadata_edit()?;
    let mut results = Vec::new();
    let mut disclosures = Vec::new();
    host.grouped(CommandKind::FixPdfua, |s| {
        results.push(fixup_language(s, options.lang.as_deref()));
        results.push(fixup_title(s, options.title.as_deref(), &mut disclosures));
        results.push(fixup_tabs(s, part));
        results.push(fixup_artifacts(s, &mut disclosures));
        results.push(fixup_identification(s, part));
    });
    Ok(FixPdfuaReport::new(
        results,
        disclosures,
        host.validate_pdfua(part),
    ))
}

/// Run one fixup, appending what a shell must show to `out`.
pub fn run_pdfua_step<H: PdfuaFixHost>(
    host: &mut H,
    step: PdfuaFixup,
    part: PdfuaPart,
    options: &FixPdfuaOptions,
    out: &mut Vec<String>,
) -> PdfuaFixupResult {
    match step {
        PdfuaFixup::Language => fixup_language(host, options.lang.as_deref()),
        PdfuaFixup::DisplayDocTitle => fixup_title(host, options.title.as_deref(), out),
        PdfuaFixup::TabOrder => fixup_tabs(host, part),
        PdfuaFixup::Artifacts => fixup_artifacts(host, out),
        PdfuaFixup::Identification => fixup_identification(host, part),
    }
}

fn fixup_language<H: PdfuaFixHost>(host: &mut H, lang: Option<&str>) -> PdfuaFixupResult {
    let fixup = PdfuaFixup::Language;
    let Some(tag) = lang else {
        return match host.document_language() {
            Some(l) if lang_well_formed(&l) => result(
                fixup,
                PdfuaFixupOutcome::AlreadyDone,
                format!("/Lang is {l}."),
            ),
            _ => result(
                fixup,
                PdfuaFixupOutcome::Skipped,
                "No language was given and the document states none; pdfcer does not \
                 guess a language."
                    .to_owned(),
            ),
        };
    };
    match host.set_document_language(tag) {
        Ok(true) => result(
            fixup,
            PdfuaFixupOutcome::Applied,
            format!("Set /Lang to {tag}."),
        ),
        Ok(false) => result(
            fixup,
            PdfuaFixupOutcome::AlreadyDone,
            format!("/Lang is {tag}."),
        ),
        Err(e) => refused(fixup, &e),
    }
}

fn fixup_title<H: PdfuaFixHost>(
    host: &mut H,
    title: Option<&str>,
    out: &mut Vec<String>,
) -> PdfuaFixupResult {
    let fixup = PdfuaFixup::DisplayDocTitle;
    let outcome = match host.set_display_doc_title(title) {
        Ok(o) => o,
        Err(e) => return refused(fixup, &e),
    };
    if outcome.source == Source::CopiedFromInfo && outcome.changed {
        out.push("Copied the /Info /Title into the XMP dc:title.".to_owned());
    }
    if outcome.packet_created {
        out.push("Created an XMP metadata stream to hold dc:title.".to_owned());
    }
    if outcome.changed {
        let detail = "Set /DisplayDocTitle true and the title it shows.";
        result(fixup, PdfuaFixupOutcome::Applied, detail.to_owned())
    } else {
        let detail = "/DisplayDocTitle is true and dc:title is present.";
        result(fixup, PdfuaFixupOutcome::AlreadyDone, detail.to_owned())
    }
}

fn fixup_tabs<H: PdfuaFixHost>(host: &mut H, part: PdfuaPart) -> PdfuaFixupResult {
    let fixup = PdfuaFixup::TabOrder;
    match host.set_pdfua_tab_order(part) {
        Ok(pages) if pages.is_empty() => {
            let detail = "Every page with annotations has a permitted tab order.";
            result(fixup, PdfuaFixupOutcome::AlreadyDone, detail.to_owned())
        }
        Ok(pages) => {
            let list: Vec<String> = pages
                .iter()
                .map(|p| p.saturating_add(1).to_string())
                .collect();
            let detail = format!("Set /Tabs /S on page(s) {}.", list.join(", "));
            result(fixup, PdfuaFixupOutcome::Applied, detail)
        }
        Err(e) => refused(fixup, &e),
    }
}

fn fixup_artifacts<H: PdfuaFixHost>(host: &mut H, out: &mut Vec<String>) -> PdfuaFixupResult {
    let fixup = PdfuaFixup::Artifacts;
    let report = match host.mark_untagged_as_artifacts() {
        Ok(r) => r,
        Err(e) => return refused(fixup, &e),
    };
    out.extend(report.disclosures);
    for (page, why) in &report.skipped {
        out.push(format!(
            "Page {}: not marked: {why}.",
            page.saturating_add(1)
        ));
    }
    if report.sequences == 0 {
        let detail = "No untagged content was found that could be marked.";
        return result(fixup, PdfuaFixupOutcome::AlreadyDone, detail.to_owned());
    }
    let detail = format!(
        "Marked {} item(s) on {} page(s) as artifacts.",
        report.items, report.pages_marked
    );
    result(fixup, PdfuaFixupOutcome::Applied, detail)
}

fn fixup_identification<H: PdfuaFixHost>(host: &mut H, part: PdfuaPart) -> PdfuaFixupResult {
    let fixup = PdfuaFixup::Identification;
    let n = part.number();
    match host.write_pdfua_identification(part) {
        Ok(true) => {
            let detail = format!("Wrote the PDF/UA-{n} identification.");
            result(fixup, PdfuaFixupOutcome::Applied, detail)
        }
        Ok(false) => {
            let detail = format!("The PDF/UA-{n} identification is present.");
            result(fixup, PdfuaFixupOutcome::AlreadyDone, detail)
        }
        Err(e) => refused(fixup, &e),
    }
}

fn result(fixup: PdfuaFixup, outcome: PdfuaFixupOutcome, detail: String) -> PdfuaFixupResult {
    PdfuaFixupResult::new(fixup, outcome, detail)
}

fn refused(fixup: PdfuaFixup, e: &impl std::fmt::Display) -> PdfuaFixupResult {
    result(fixup, PdfuaFixupOutcome::Refused, e.to_string())
}
