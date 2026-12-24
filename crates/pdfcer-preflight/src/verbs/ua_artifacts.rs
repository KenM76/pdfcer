//! Mark untagged page content as artifacts (ISO 14289-1 §7.1 ¶2, ISO
//! 14289-2 §8.2.2; Matterhorn 01-005), over an [`ArtifactHost`]. The
//! planning is [`plan_page`]; this is the verb that writes it.

use std::collections::HashSet;

use pdfcer_model::object::{ObjId, Object};
use pdfcer_model::page_tree::{Page, PageTreeError};
use pdfcer_session::kind::CommandKind;

use super::conversion_txn::UndoGroupHost;
use crate::{claimed_mcids, plan_page};

/// What marking untagged content as artifacts did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct ArtifactMarkReport {
    /// `(page index, content items wrapped)` for each page rewritten, 0-based.
    pub marked: Vec<(usize, usize)>,
    /// `/Artifact` sequences inserted, over all pages.
    pub sequences: usize,
    /// Content items they cover, over all pages.
    pub items: usize,
    /// `(page index, reason)` for each requested page left alone.
    pub skipped: Vec<(usize, String)>,
    /// What pdfcer inferred or could not reach, in sentences.
    pub disclosures: Vec<String>,
}

/// Why the run refuses before touching a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtifactRefusal {
    /// The catalog has no `/StructTreeRoot`.
    NotTagged,
    /// A requested page index is past the last page.
    PageOutOfRange {
        /// The requested 0-based index.
        index: usize,
        /// How many pages the document has.
        count: usize,
    },
}

/// The session verbs marking artifacts drives.
pub trait ArtifactHost: UndoGroupHost {
    /// The session's edit error.
    type Error: From<PageTreeError>;
    /// Refuse when the document's permissions or certification forbid a
    /// content edit.
    ///
    /// # Errors
    ///
    /// The session's refusal.
    fn check_content_edit(&self) -> Result<(), Self::Error>;
    /// The error that reports `refusal`.
    fn refusal(refusal: ArtifactRefusal) -> Self::Error;
    /// The document's pages as the operator has them.
    ///
    /// # Errors
    ///
    /// The page tree cannot be walked.
    fn pages(&self) -> Result<Vec<Page>, PageTreeError>;
    /// Commit the rewrite of `content_id` (a stream of `page`) to `content`,
    /// pushing what the splice inferred onto `disclosures`.
    ///
    /// # Errors
    ///
    /// The content-write errors.
    fn rewrite_page_content(
        &mut self,
        content_id: ObjId,
        page: &Page,
        content: Vec<u8>,
        disclosures: &mut Vec<String>,
    ) -> Result<(), Self::Error>;
}

/// Wrap content that is neither tagged nor an artifact in
/// `/Artifact BMC … EMC` (ISO 32000-1 §14.8.2.2.2) on the tagged pages in
/// `pages` (0-based; empty means every page). One undo step; only the
/// content streams that change are rewritten.
///
/// This is an **inference**: it treats every untagged item as decorative,
/// which hides it from assistive technology. The report's `disclosures`
/// says so, and names what was left: sequences whose `/MCID` the structure
/// tree does not claim, and forms mixing tagged and untagged content.
/// Annotation appearances are not page content and are not touched.
///
/// A page is *tagged* when it has `/StructParents` or the structure tree
/// claims one of its MCIDs; a page that is not is skipped, since marking
/// all of it as artifacts would hide a whole page. Wraps never split a text
/// object, a `q`/`Q` pair or a compatibility section, and never enclose
/// tagged content (§14.6).
///
/// # Errors
///
/// [`ArtifactRefusal::NotTagged`] with no `/StructTreeRoot`;
/// [`ArtifactRefusal::PageOutOfRange`]; the host's encryption and
/// certification refusals and content-write errors.
pub fn mark_untagged_as_artifacts<H: ArtifactHost>(
    host: &mut H,
    pages: &[usize],
) -> Result<ArtifactMarkReport, H::Error> {
    host.check_content_edit()?;
    let claimed = claimed_mcids(&host.core().view())
        .ok_or_else(|| H::refusal(ArtifactRefusal::NotTagged))?;
    let count = host.pages()?.len();
    let wanted: Vec<usize> = if pages.is_empty() {
        (0..count).collect()
    } else {
        pages.to_vec()
    };
    if let Some(&index) = wanted.iter().find(|&&i| i >= count) {
        return Err(H::refusal(ArtifactRefusal::PageOutOfRange { index, count }));
    }
    let mut report = ArtifactMarkReport::default();
    host.grouped(CommandKind::MarkUntaggedAsArtifacts, |h| {
        wanted
            .iter()
            .try_for_each(|&i| mark_page_artifacts(h, i, &claimed, &mut report))
    })?;
    if report.sequences > 0 {
        report.disclosures.insert(
            0,
            format!(
                "Treated {} untagged content item(s) as decorative and marked them as \
                 artifacts; assistive technology will skip them. Tag any that carry meaning.",
                report.items
            ),
        );
    }
    Ok(report)
}

fn mark_page_artifacts<H: ArtifactHost>(
    host: &mut H,
    index: usize,
    claimed: &HashSet<(ObjId, i64)>,
    report: &mut ArtifactMarkReport,
) -> Result<(), H::Error> {
    let pages = host.pages()?;
    let Some(page) = pages.get(index) else {
        return Err(H::refusal(ArtifactRefusal::PageOutOfRange {
            index,
            count: pages.len(),
        }));
    };
    let struct_parents = matches!(
        host.core().value(page.id),
        Some(Object::Dict(d)) if d.contains_key(b"StructParents")
    );
    if !struct_parents && !claimed.iter().any(|(p, _)| *p == page.id) {
        let why = "the page has no tagged content, so marking it all as artifacts would \
                   hide it from assistive technology";
        report.skipped.push((index, why.to_owned()));
        return Ok(());
    }
    let plan = match plan_page(&host.core().view(), page, claimed) {
        Ok(plan) => plan,
        Err(why) => {
            report.skipped.push((index, why));
            return Ok(());
        }
    };
    disclose_plan(report, index, &plan);
    if plan.sequences == 0 {
        return Ok(());
    }
    let Some(&content_id) = page.contents.first() else {
        return Ok(());
    };
    let mut disclosures = Vec::new();
    host.rewrite_page_content(content_id, page, plan.content, &mut disclosures)?;
    report.marked.push((index, plan.items));
    report.sequences = report.sequences.saturating_add(plan.sequences);
    report.items = report.items.saturating_add(plan.items);
    report.disclosures.extend(disclosures);
    Ok(())
}

fn disclose_plan(report: &mut ArtifactMarkReport, index: usize, plan: &crate::ArtifactPlan) {
    let n = index.saturating_add(1);
    if plan.orphan_marks > 0 {
        report.disclosures.push(format!(
            "Page {n}: {} marked-content sequence(s) carry an /MCID the structure tree does \
             not claim; they were left as they are.",
            plan.orphan_marks
        ));
    }
    for form in &plan.mixed_forms {
        report.disclosures.push(format!(
            "Page {n}: the form XObject {form} mixes tagged and untagged content; its \
             untagged content was left, since a wrap around the form would enclose its tags."
        ));
    }
    if !plan.unread_forms.is_empty() {
        report.disclosures.push(format!(
            "Page {n}: left {} form XObject(s) that could not be read in full; untagged content may remain inside them.",
            plan.unread_forms.len()
        ));
    }
}
