//! The page feature handle: every page-level edit (insert, delete, reorder,
//! rotate, boxes, scale, labels, tab order, cut and paste), reached as
//! `session.page_ops()` (queries) or `session.page_ops_mut()` (edits).
//!
//! The handles live in `pdfcer_pageops::verbs::page_handle`; this module
//! fixes them to [`EditSession`] and supplies the host.
//!
//! Named `page_ops` because `EditSession::pages()` is the page-tree query
//! every caller already uses; it stays on the session, with `page_slots()`.
//!
//! Each verb keeps a `#[deprecated]` forwarder of its old name on
//! [`EditSession`], deleted when `pdfcer-gui` reports the migration
//! (decision 234 item 3a).

use crate::edit::*;
use pdfcer_pageops::verbs::page_handle as handle;

/// Read-only page queries on an [`EditSession`]; a `Copy` borrow, obtained
/// with [`EditSession::page_ops`].
pub type PageOps<'a> = handle::PageOps<'a, EditSession>;

/// Page edits on an [`EditSession`]: each verb commits one undoable
/// command. Obtain it with [`EditSession::page_ops_mut`].
pub type PageOpsMut<'a> = handle::PageOpsMut<'a, EditSession>;

impl handle::PageHost for EditSession {
    type Error = EditError;

    fn signature_impact_of_save(&self) -> SignatureImpact {
        self.signing()
            .signature_impact_of_save(SaveMode::Incremental)
    }

    fn declared_pdfua_part(&self) -> Option<Option<String>> {
        pdfcer_preflight::claim::declared_pdfua_part(&self.view())
    }

    fn tab_row_tolerance(&self) -> f64 {
        self.tab_row_tolerance
    }

    fn widget_tab_tail(&self) -> WidgetTabTail {
        self.widget_tab_tail
    }
}

impl EditSession {
    /// The page queries of this session.
    pub const fn page_ops(&self) -> PageOps<'_> {
        PageOps::new(self)
    }

    /// The page edits of this session.
    pub const fn page_ops_mut(&mut self) -> PageOpsMut<'_> {
        PageOpsMut::new(self)
    }
}

// Deprecated forwarders: counted by `tools/check-forwarders.py`, not by the
// type-size gate.
impl EditSession {
    /// Forwarder for [`PageOpsMut::set_named_pages`].
    #[deprecated(
        since = "0.194.0",
        note = "use `page_ops_mut().set_named_pages`; forwarder: gui"
    )]
    pub fn set_named_pages(&mut self, names: Vec<Object>) -> Result<(), EditError> {
        self.page_ops_mut().set_named_pages(names)
    }

    /// Forwarder for [`PageOpsMut::set_page_rotation`].
    #[deprecated(
        since = "0.194.0",
        note = "use `page_ops_mut().set_page_rotation`; forwarder: gui"
    )]
    pub fn set_page_rotation(&mut self, page_index: usize, degrees: i32) -> Result<(), EditError> {
        self.page_ops_mut().set_page_rotation(page_index, degrees)
    }

    /// Forwarder for [`PageOpsMut::rotate_page_by`].
    #[deprecated(
        since = "0.194.0",
        note = "use `page_ops_mut().rotate_page_by`; forwarder: gui"
    )]
    pub fn rotate_page_by(&mut self, page_index: usize, delta: i32) -> Result<(), EditError> {
        self.page_ops_mut().rotate_page_by(page_index, delta)
    }

    /// Forwarder for [`PageOpsMut::set_media_box`].
    #[deprecated(
        since = "0.194.0",
        note = "use `page_ops_mut().set_media_box`; forwarder: gui"
    )]
    pub fn set_media_box(
        &mut self,
        page_index: usize,
        rect: page_tree::Rect,
    ) -> Result<MediaBoxChange, EditError> {
        self.page_ops_mut().set_media_box(page_index, rect)
    }

    /// Forwarder for [`PageOpsMut::set_media_boxes`].
    #[deprecated(
        since = "0.194.0",
        note = "use `page_ops_mut().set_media_boxes`; forwarder: gui"
    )]
    pub fn set_media_boxes(
        &mut self,
        indices: &[usize],
        rect: page_tree::Rect,
    ) -> Result<Vec<MediaBoxChange>, EditError> {
        self.page_ops_mut().set_media_boxes(indices, rect)
    }

    /// Forwarder for [`PageOpsMut::scale_pages`].
    #[deprecated(
        since = "0.194.0",
        note = "use `page_ops_mut().scale_pages`; forwarder: gui"
    )]
    pub fn scale_pages(
        &mut self,
        indices: &[usize],
        request: &crate::pageops::ScaleRequest,
    ) -> Result<crate::pageops::ScaleReport, EditError> {
        self.page_ops_mut().scale_pages(indices, request)
    }

    /// Forwarder for [`PageOpsMut::set_crop_boxes`].
    #[deprecated(
        since = "0.194.0",
        note = "use `page_ops_mut().set_crop_boxes`; forwarder: gui"
    )]
    pub fn set_crop_boxes(
        &mut self,
        indices: &[usize],
        edit: CropBoxEdit,
    ) -> Result<Vec<CropBoxChange>, EditError> {
        self.page_ops_mut().set_crop_boxes(indices, edit)
    }

    /// Forwarder for [`PageOpsMut::resize_pages`].
    #[deprecated(
        since = "0.194.0",
        note = "use `page_ops_mut().resize_pages`; forwarder: gui"
    )]
    pub fn resize_pages(
        &mut self,
        indices: &[usize],
        rect: page_tree::Rect,
        follow: CropFollow,
    ) -> Result<Vec<PageResize>, EditError> {
        self.page_ops_mut().resize_pages(indices, rect, follow)
    }

    /// Forwarder for [`PageOps::page_tab_sequence`].
    #[deprecated(
        since = "0.194.0",
        note = "use `page_ops().page_tab_sequence`; forwarder: gui"
    )]
    pub fn page_tab_sequence(&self, page_index: usize) -> Result<TabSequence, EditError> {
        self.page_ops().page_tab_sequence(page_index)
    }

    /// Forwarder for [`PageOpsMut::set_page_tabs`].
    #[deprecated(
        since = "0.194.0",
        note = "use `page_ops_mut().set_page_tabs`; forwarder: gui"
    )]
    pub fn set_page_tabs(
        &mut self,
        page_index: usize,
        tabs: PageTabs,
    ) -> Result<PageTabs, EditError> {
        self.page_ops_mut().set_page_tabs(page_index, tabs)
    }

    /// Forwarder for [`PageOpsMut::delete_pages`].
    #[deprecated(
        since = "0.194.0",
        note = "use `page_ops_mut().delete_pages`; forwarder: gui"
    )]
    pub fn delete_pages(&mut self, indices: &[usize]) -> Result<DeleteOutcome, EditError> {
        self.page_ops_mut().delete_pages(indices)
    }

    /// Forwarder for [`PageOpsMut::delete_pages_with`].
    #[deprecated(
        since = "0.194.0",
        note = "use `page_ops_mut().delete_pages_with`; forwarder: gui"
    )]
    pub fn delete_pages_with(
        &mut self,
        indices: &[usize],
        separations: SeparationPolicy,
    ) -> Result<DeleteOutcome, EditError> {
        self.page_ops_mut().delete_pages_with(indices, separations)
    }

    /// Forwarder for [`PageOpsMut::delete_pages_with_labels`].
    #[deprecated(
        since = "0.194.0",
        note = "use `page_ops_mut().delete_pages_with_labels`; forwarder: gui"
    )]
    pub fn delete_pages_with_labels(
        &mut self,
        indices: &[usize],
        separations: SeparationPolicy,
        labels: DeletedPageLabels,
    ) -> Result<DeleteOutcome, EditError> {
        self.page_ops_mut()
            .delete_pages_with_labels(indices, separations, labels)
    }

    /// Forwarder for [`PageOpsMut::set_page_labels`].
    #[deprecated(
        since = "0.194.0",
        note = "use `page_ops_mut().set_page_labels`; forwarder: gui"
    )]
    pub fn set_page_labels(
        &mut self,
        first: usize,
        last: usize,
        format: &crate::page_labels::LabelFormat,
    ) -> Result<usize, EditError> {
        self.page_ops_mut().set_page_labels(first, last, format)
    }

    /// Forwarder for [`PageOpsMut::clear_page_labels`].
    #[deprecated(
        since = "0.194.0",
        note = "use `page_ops_mut().clear_page_labels`; forwarder: gui"
    )]
    pub fn clear_page_labels(&mut self) -> Result<bool, EditError> {
        self.page_ops_mut().clear_page_labels()
    }

    /// Forwarder for [`PageOpsMut::reorder_pages`].
    #[deprecated(
        since = "0.194.0",
        note = "use `page_ops_mut().reorder_pages`; forwarder: gui"
    )]
    pub fn reorder_pages(&mut self, new_order: &[usize]) -> Result<(), EditError> {
        self.page_ops_mut().reorder_pages(new_order)
    }

    /// Forwarder for [`PageOpsMut::reorder_pages_with_labels`].
    #[deprecated(
        since = "0.194.0",
        note = "use `page_ops_mut().reorder_pages_with_labels`; forwarder: gui"
    )]
    pub fn reorder_pages_with_labels(
        &mut self,
        new_order: &[usize],
        labels: ReorderedPageLabels,
    ) -> Result<usize, EditError> {
        self.page_ops_mut()
            .reorder_pages_with_labels(new_order, labels)
    }

    /// Forwarder for [`PageOpsMut::merge_document`].
    #[deprecated(
        since = "0.194.0",
        note = "use `page_ops_mut().merge_document`; forwarder: gui"
    )]
    pub fn merge_document(
        &mut self,
        source: &DocumentView<'_>,
        position: crate::pageops::InsertPosition,
    ) -> Result<MergeOutcome, EditError> {
        self.page_ops_mut().merge_document(source, position)
    }

    /// Forwarder for [`PageOpsMut::insert_pages`].
    #[deprecated(
        since = "0.194.0",
        note = "use `page_ops_mut().insert_pages`; forwarder: gui"
    )]
    pub fn insert_pages(
        &mut self,
        source: &DocumentView<'_>,
        source_pages: &[usize],
        position: crate::pageops::InsertPosition,
    ) -> Result<InsertOutcome, EditError> {
        self.page_ops_mut()
            .insert_pages(source, source_pages, position)
    }

    /// Forwarder for [`PageOpsMut::insert_pages_with`].
    #[deprecated(
        since = "0.194.0",
        note = "use `page_ops_mut().insert_pages_with`; forwarder: gui"
    )]
    pub fn insert_pages_with(
        &mut self,
        source: &DocumentView<'_>,
        source_pages: &[usize],
        position: crate::pageops::InsertPosition,
        labels: crate::pageops::InsertedPageLabels,
    ) -> Result<InsertOutcome, EditError> {
        self.page_ops_mut()
            .insert_pages_with(source, source_pages, position, labels)
    }

    /// Forwarder for [`PageOpsMut::insert_pages_with_options`].
    #[deprecated(
        since = "0.194.0",
        note = "use `page_ops_mut().insert_pages_with_options`; forwarder: gui"
    )]
    pub fn insert_pages_with_options(
        &mut self,
        source: &DocumentView<'_>,
        source_pages: &[usize],
        position: crate::pageops::InsertPosition,
        opts: &crate::pageops::InsertOptions,
    ) -> Result<InsertOutcome, EditError> {
        self.page_ops_mut()
            .insert_pages_with_options(source, source_pages, position, opts)
    }

    /// Forwarder for [`PageOpsMut::rotate_pages`].
    #[deprecated(
        since = "0.194.0",
        note = "use `page_ops_mut().rotate_pages`; forwarder: gui"
    )]
    pub fn rotate_pages(&mut self, indices: &[usize], delta: i32) -> Result<usize, EditError> {
        self.page_ops_mut().rotate_pages(indices, delta)
    }

    /// Forwarder for [`PageOps::copy_pages`].
    #[deprecated(
        since = "0.194.0",
        note = "use `page_ops().copy_pages`; forwarder: gui"
    )]
    pub fn copy_pages(&self, indices: &[usize]) -> Result<crate::pageops::PageClip, EditError> {
        self.page_ops().copy_pages(indices)
    }

    /// Forwarder for [`PageOpsMut::cut_pages`].
    #[deprecated(
        since = "0.194.0",
        note = "use `page_ops_mut().cut_pages`; forwarder: gui"
    )]
    pub fn cut_pages(&mut self, indices: &[usize]) -> Result<crate::pageops::PageClip, EditError> {
        self.page_ops_mut().cut_pages(indices)
    }

    /// Forwarder for [`PageOpsMut::paste_pages`].
    #[deprecated(
        since = "0.194.0",
        note = "use `page_ops_mut().paste_pages`; forwarder: gui"
    )]
    pub fn paste_pages(
        &mut self,
        clip: &crate::pageops::PageClip,
        position: crate::pageops::InsertPosition,
    ) -> Result<InsertOutcome, EditError> {
        self.page_ops_mut().paste_pages(clip, position)
    }

    /// Forwarder for [`PageOpsMut::set_page_boxes`].
    #[deprecated(
        since = "0.194.0",
        note = "use `page_ops_mut().set_page_boxes`; forwarder: gui"
    )]
    pub fn set_page_boxes(
        &mut self,
        edits: &[PageBoxEdit],
    ) -> Result<Vec<PageBoxChange>, EditError> {
        self.page_ops_mut().set_page_boxes(edits)
    }
}
