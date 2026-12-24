//! Region export steps over a one-page copy (decision 230): inlining the form
//! XObjects that cross the region's edge, and framing the page to it.
//!
//! Workspace-internal: `pdfcer_core::edit::region::extract_region` is the
//! public surface and maps [`StepError`] onto its `RegionError` variant for
//! variant. Each step reads and returns serialized one-page revisions, so none
//! needs an edit session.

pub mod frame;
pub mod inline;
pub mod report;

use pdfcer_model::content::ContentError;
use pdfcer_model::document::DocError;
use pdfcer_model::page_tree::PageTreeError;
use pdfcer_model::writer::WriteError;

/// A refusal from a step in this module.
///
/// Exhaustive on purpose, so core's `From` impl fails to compile when a
/// variant is added here without its counterpart on `RegionError`.
#[derive(Debug)]
#[allow(missing_docs)] // each variant is documented on its RegionError twin
pub enum StepError {
    PageTree(PageTreeError),
    NoPages,
    Content(ContentError),
    Write(WriteError),
    Reload(DocError),
    NoObjectNumber,
}

impl From<PageTreeError> for StepError {
    fn from(e: PageTreeError) -> Self {
        Self::PageTree(e)
    }
}

impl From<ContentError> for StepError {
    fn from(e: ContentError) -> Self {
        Self::Content(e)
    }
}

impl From<WriteError> for StepError {
    fn from(e: WriteError) -> Self {
        Self::Write(e)
    }
}

impl From<DocError> for StepError {
    fn from(e: DocError) -> Self {
        Self::Reload(e)
    }
}

/// What form inlining counts, added to the export report by the caller.
#[derive(Debug, Default)]
pub struct InlineTally {
    /// Forms wholly outside the region that were removed.
    pub forms_dropped: usize,
    /// Forms crossing the edge that were written into page content.
    pub forms_inlined: usize,
    /// Forms crossing the edge that stayed forms.
    pub forms_kept_straddling: usize,
    /// Disclosures, in the order they arose.
    pub notes: Vec<String>,
}

/// What framing counts, added to the export report by the caller.
#[derive(Debug, Default)]
pub struct FrameTally {
    /// Entries of the page's `/Annots` that were dropped.
    pub annotations_removed: usize,
    /// Page boxes clamped to, or removed for lying outside, the region.
    pub boxes_clamped: usize,
}
