//! The page clipboard: copy pages out as a clip document, cut them, paste a
//! clip back in.

use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::document::Document;
use pdfcer_model::page_tree;
use pdfcer_model::view::DocumentView;
use pdfcer_pagemarks::page_labels::DeletedPageLabels;
use pdfcer_session::fold;
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;
use pdfcer_session::signature_status::SignatureImpact;

use super::import::PageImportHost;
use super::{PageEditError, check_permission, delete_pages_with_labels};
use crate::outcome::InsertOutcome;
use crate::separation::SeparationPolicy;
use crate::{InsertPosition, PageClip, extract};

/// `PageOps::copy_pages`: the pages at `indices`, as a standalone clip.
///
/// # Errors
///
/// [`PageEditError::PageOutOfRange`] naming the first index past the tree,
/// [`PageEditError::PageTree`] for an unwalkable tree, and
/// [`PageEditError::PageOp`] when the extraction itself refuses.
pub fn copy_pages(core: &SessionCore, indices: &[usize]) -> Result<PageClip, PageEditError> {
    let count = page_tree::page_slots(core)?.len();
    if let Some(&bad) = indices.iter().find(|i| **i >= count) {
        return Err(PageEditError::PageOutOfRange { index: bad, count });
    }
    let (bytes, report) = extract(&core.view(), indices).map_err(PageEditError::PageOp)?;
    Ok(PageClip::new(
        bytes,
        indices.len(),
        report.form_fields_dropped,
    ))
}

/// `PageOpsMut::cut_pages`: copy the pages, delete them, and fold the two
/// commands into one undo step labelled [`CommandKind::CutSelection`].
///
/// `impact` states what an incremental save does to the host's signatures,
/// as for [`delete_pages_with_labels`].
///
/// # Errors
///
/// [`PageEditError::DocumentEncrypted`] when the password withholds assembly,
/// plus everything [`copy_pages`] and [`delete_pages_with_labels`] return.
pub fn cut_pages<H: PageImportHost + ?Sized>(
    host: &mut H,
    indices: &[usize],
    impact: impl Fn(&H) -> SignatureImpact,
) -> Result<PageClip, PageEditError> {
    check_permission(host.core(), PermissionBit::Assemble)?;
    let clip = copy_pages(host.core(), indices)?;
    delete_pages_with_labels(
        host,
        indices,
        SeparationPolicy::default(),
        DeletedPageLabels::default(),
        impact,
    )?;
    // The fold's result is deliberately ignored: a `false` means only that
    // the stack was shorter than asked, and the cut already happened.
    let _ = fold::coalesce(host, 1, CommandKind::CutSelection);
    Ok(clip)
}

/// `PageOpsMut::paste_pages`: reopen the clip as a document and hand every
/// one of its pages to `insert`, which owns the insertion and its host-side
/// bookkeeping.
///
/// # Errors
///
/// [`PageEditError::DocumentEncrypted`] when the password withholds assembly,
/// [`PageEditError::ClipUnreadable`] when the clip bytes no longer parse,
/// [`PageEditError::PageTree`] for an unwalkable clip, and whatever `insert`
/// refuses with.
pub fn paste_pages<H: PageImportHost + ?Sized>(
    host: &mut H,
    clip: &PageClip,
    position: InsertPosition,
    insert: impl FnOnce(
        &mut H,
        &DocumentView<'_>,
        &[usize],
        InsertPosition,
    ) -> Result<InsertOutcome, PageEditError>,
) -> Result<InsertOutcome, PageEditError> {
    check_permission(host.core(), PermissionBit::Assemble)?;
    let doc = Document::from_bytes(clip.bytes.clone())
        .map_err(|e| PageEditError::ClipUnreadable(e.to_string()))?;
    let view = DocumentView::new(&doc, doc.bytes(), doc.version());
    let pages: Vec<usize> = (0..page_tree::pages_in(&doc)?.len()).collect();
    insert(host, &view, &pages, position)
}
