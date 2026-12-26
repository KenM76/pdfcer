//! The page feature handles, generic over the session that hosts them
//! (`pdfcer_core::edit::PageOps` and `PageOpsMut` are these over
//! `EditSession`): every page-level edit (insert, delete, reorder, rotate,
//! boxes, scale, labels, tab order, cut and paste).

mod boxes;
mod delete;
mod labels;
mod page_boxes;
mod read;
mod scale;
mod stamping;

use pdfcer_annot::annot_change::PageTabs;
use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::object::Object;
use pdfcer_model::view::DocumentView;
use pdfcer_pagemarks::page_labels::DeletedPageLabels;
use pdfcer_session::session::encryption_forbids;
use pdfcer_session::signature_status::SignatureImpact;
use pdfcer_settings::{SeparationPolicy, WidgetTabTail};

use super::{PageEditError, PageImportHost};
use crate::ReorderedPageLabels;
use crate::outcome::{InsertOutcome, MergeOutcome};
use crate::page_box::{PageBoxChange, PageBoxEdit};
use crate::page_change::{
    CropBoxChange, CropBoxEdit, CropFollow, DeleteOutcome, MediaBoxChange, PageResize,
};
use crate::tab_order::TabSequence;

/// What the page handles need of the session beyond [`PageImportHost`].
pub trait PageHost: PageImportHost {
    /// The host's refusal type; every page refusal converts into it.
    type Error: From<PageEditError>;

    /// What an incremental save of the host does to its signatures; asked
    /// after a delete or cut has been committed.
    fn signature_impact_of_save(&self) -> SignatureImpact;

    /// The PDF/UA claim of the host's metadata: `None` for no claim,
    /// `Some(None)` for one whose part is unreadable.
    fn declared_pdfua_part(&self) -> Option<Option<String>>;

    /// The row tolerance, in points, that groups widgets into reading rows.
    fn tab_row_tolerance(&self) -> f64;

    /// The host's reading of `/Tabs /W`'s second group.
    fn widget_tab_tail(&self) -> WidgetTabTail;
}

/// Read-only page queries; a `Copy` borrow of the host.
#[derive(Debug)]
pub struct PageOps<'a, H> {
    /// The borrowed host.
    pub session: &'a H,
}

impl<H> Clone for PageOps<'_, H> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<H> Copy for PageOps<'_, H> {}

impl<'a, H> PageOps<'a, H> {
    /// The page queries over `session`.
    pub const fn new(session: &'a H) -> Self {
        Self { session }
    }
}

/// Page edits over a mutable borrow of the host: each verb commits one
/// undoable command.
#[derive(Debug)]
pub struct PageOpsMut<'a, H> {
    /// The borrowed host.
    pub session: &'a mut H,
}

impl<'a, H> PageOpsMut<'a, H> {
    /// The page edits over `session`.
    pub const fn new(session: &'a mut H) -> Self {
        Self { session }
    }
}
