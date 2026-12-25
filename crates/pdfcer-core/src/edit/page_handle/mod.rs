//! The page feature handle: every page-level edit (insert, delete, reorder,
//! rotate, boxes, scale, labels, tab order, cut and paste), reached as
//! `session.page_ops()` (queries) or `session.page_ops_mut()` (edits).
//!
//! The handles live in `pdfcer_pageops::verbs::page_handle`; this module
//! fixes them to [`EditSession`] and supplies the host.
//!
//! Named `page_ops` because `EditSession::pages()` is the page-tree query
//! every caller already uses; it stays on the session, beside `revision().page_slots()`.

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
