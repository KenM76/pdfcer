//! Mark untagged page content as artifacts (ISO 14289-1 §7.1 ¶2, ISO
//! 14289-2 §8.2.2; Matterhorn 01-005). The verb lives in
//! `pdfcer_preflight::verbs::ua_artifacts`; this is the session's seat.

use super::{CommandKind, EditError, EditSession};
use pdfcer_model::object::ObjId;
use pdfcer_model::page_tree::{Page, PageTreeError};
pub use pdfcer_preflight::verbs::ua_artifacts::ArtifactMarkReport;
use pdfcer_preflight::verbs::ua_artifacts::{ArtifactHost, ArtifactRefusal};

impl EditSession {
    /// Moved: [`PreflightMut::mark_untagged_as_artifacts`](crate::edit::PreflightMut).
    #[deprecated(
        since = "0.202.0",
        note = "use session.preflight_mut().mark_untagged_as_artifacts(..); forwarder: gui"
    )]
    pub fn mark_untagged_as_artifacts(
        &mut self,
        pages: &[usize],
    ) -> Result<ArtifactMarkReport, EditError> {
        self.preflight_mut().mark_untagged_as_artifacts(pages)
    }
}

impl ArtifactHost for EditSession {
    type Error = EditError;

    fn check_content_edit(&self) -> Result<(), EditError> {
        crate::edit::pdfua_title::check_content_edit(self)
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
        let (command, _) = crate::edit::page_content::text_edit_command(
            self,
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
