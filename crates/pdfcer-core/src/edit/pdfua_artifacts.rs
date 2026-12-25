//! Mark untagged page content as artifacts (ISO 14289-1 §7.1 ¶2, ISO
//! 14289-2 §8.2.2; Matterhorn 01-005). The verb lives in
//! `pdfcer_preflight::verbs::ua_artifacts`; this is the session's seat.

use super::{CommandKind, EditError, EditSession};
use pdfcer_model::object::ObjId;
use pdfcer_model::page_tree::{Page, PageTreeError};
pub use pdfcer_preflight::verbs::ua_artifacts::ArtifactMarkReport;
use pdfcer_preflight::verbs::ua_artifacts::{self as artifacts, ArtifactHost, ArtifactRefusal};

impl EditSession {
    /// Wrap content that is neither tagged nor an artifact in
    /// `/Artifact BMC … EMC` (ISO 32000-1 §14.8.2.2.2) on the tagged pages
    /// in `pages` (0-based; empty means every page). One undo step; only
    /// the content streams that change are rewritten.
    ///
    /// This is an **inference**: it treats every untagged item as
    /// decorative, which hides it from assistive technology. The report's
    /// `disclosures` says so, and names what was left: sequences whose
    /// `/MCID` the structure tree does not claim, and forms mixing tagged
    /// and untagged content. Annotation appearances are not page content
    /// and are not touched.
    ///
    /// A page is *tagged* when it has `/StructParents` or the structure
    /// tree claims one of its MCIDs; a page that is not is skipped, since
    /// marking all of it as artifacts would hide a whole page. Wraps never
    /// split a text object, a `q`/`Q` pair or a compatibility section, and
    /// never enclose tagged content (§14.6).
    ///
    /// # Errors
    ///
    /// [`EditError::DocumentNotTagged`] with no `/StructTreeRoot`;
    /// [`EditError::PageOutOfRange`]; the encryption and certification
    /// refusals; the content-write errors.
    pub fn mark_untagged_as_artifacts(
        &mut self,
        pages: &[usize],
    ) -> Result<ArtifactMarkReport, EditError> {
        artifacts::mark_untagged_as_artifacts(self, pages)
    }
}

impl ArtifactHost for EditSession {
    type Error = EditError;

    fn check_content_edit(&self) -> Result<(), EditError> {
        EditSession::check_content_edit(self)
    }
    fn refusal(refusal: ArtifactRefusal) -> EditError {
        match refusal {
            ArtifactRefusal::NotTagged => EditError::DocumentNotTagged,
            ArtifactRefusal::PageOutOfRange { index, count } => {
                EditError::PageOutOfRange { index, count }
            }
        }
    }
    fn pages(&self) -> Result<Vec<Page>, PageTreeError> {
        EditSession::pages(self)
    }
    fn rewrite_page_content(
        &mut self,
        content_id: ObjId,
        page: &Page,
        content: Vec<u8>,
        disclosures: &mut Vec<String>,
    ) -> Result<(), EditError> {
        let (command, _) = self.text_edit_command(
            CommandKind::MarkUntaggedAsArtifacts,
            content_id,
            page,
            content,
            Vec::new(),
            disclosures,
        )?;
        self.revision_mut().commit(command);
        Ok(())
    }
}
