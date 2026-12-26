//! Page edits over any session host: the bodies of the page verbs on
//! `pdfcer_core::edit::EditSession`. Each commits one undoable command, or
//! commits nothing and returns a [`PageEditError`].
//!
//! Workspace-internal: call the `EditSession` verbs instead.

mod boxes;
mod clear_content;
mod clipboard;
mod delete;
mod dimension_merge;
mod fields_carry;
mod import;
mod labels;
mod merge_carry;
mod outline_carry;
mod page_boxes;
pub mod page_handle;
mod page_import;
mod printer_marks;
mod reorder;
mod rotate;
mod scale;
mod scale_query;
mod splice;
mod stamp;
mod tab_order;
mod tabs;

pub use boxes::{resize_pages, set_crop_boxes, set_media_box, set_media_boxes};
pub use clear_content::clear_page_content;
pub use clipboard::{copy_pages, cut_pages, paste_pages};
pub use delete::delete_pages_with_labels;
pub use fields_carry::{
    AcroFormMerge, FieldCarryReport, carry_inserted_fields, merge_acroform, splice_acroform,
};
pub use import::{
    PageImportGuard, PageImportHost, PageImportReport, begin_page_import, import_object,
    import_pages, import_value, page_import_report, page_import_separations,
};
pub use labels::{clear_page_labels, set_named_pages, set_page_labels};
pub use merge_carry::{
    DestMerge, OcMerge, append_named_destinations, import_outline_items, merge_named_destinations,
    merge_optional_content, unique_dest_key,
};
pub use page_boxes::set_page_boxes;
pub use page_import::{insert_pages, merge_document};
pub use printer_marks::add_printer_marks;
pub use reorder::{preserve_inherited, reorder_pages_with_labels};
pub use rotate::{normalize_rotation, rotate_page_by, rotate_pages, set_page_rotation};
pub use scale::scale_pages;
pub use scale_query::shared_measures;
pub use splice::{
    InsertLabelSpan, PageSplice, copy_and_splice, insert_page_labels, merge_page_labels,
};
pub use stamp::{
    LabelStyle, check_page_stamp, remove_bates, selected_pages, stamp_bates, stamp_running_text,
    write_page_labels,
};
pub use tab_order::page_tab_sequence;
pub use tabs::{page_has_annotations, set_page_tabs};

use pdfcer_annot::verbs::outline::OutlineEditError;
use pdfcer_model::PdfVersion;
use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::object::{ObjId, Object};
use pdfcer_model::page_tree::PageTreeError;
use pdfcer_pagemarks::bates::BatesError;
use pdfcer_pagemarks::printer_marks::PrinterMarksError;
use pdfcer_pagemarks::running_text::RunningTextError;
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::{SessionCore, encryption_forbids};
use pdfcer_session::signature_status::census;

use crate::page_box::PageBox;
use crate::separation::SeparationSplitRefused;

/// A refusal from a verb in this module, one variant per
/// `pdfcer_core::edit::EditError` variant of the same name and shape; the
/// meaning and the operator-facing message live on that type.
///
/// Workspace-internal. Exhaustive on purpose, so core's `From` impl fails to
/// compile when a variant is added here without its counterpart.
#[derive(Debug, Clone)]
#[allow(missing_docs)] // each variant is documented on its EditError twin
pub enum PageEditError {
    DocumentEncrypted,
    ObjectNumbersExhausted,
    PageTree(PageTreeError),
    PageOutOfRange {
        index: usize,
        count: usize,
    },
    NotADictionary {
        id: ObjId,
        key: &'static str,
    },
    CertificationForbidsChange {
        permission: u8,
    },
    RotationNotMultipleOf90 {
        degrees: i32,
    },
    MediaBoxDegenerate {
        w: f64,
        h: f64,
    },
    CropBoxEmpty {
        page_index: usize,
    },
    PageBoxEmpty {
        page_index: usize,
        target: PageBox,
    },
    PageBoxRepeated {
        page_index: usize,
        target: PageBox,
    },
    InvertedPageRange {
        first: usize,
        last: usize,
    },
    NotAPermutation {
        expected: usize,
        got: usize,
    },
    WouldRemoveEveryPage {
        removing: usize,
        total: usize,
    },
    SeparationSplit(SeparationSplitRefused),
    AnnotsNotAnArray {
        page: ObjId,
    },
    TabsValueUndefined {
        value: String,
    },
    TabsNeedPdf20 {
        page: ObjId,
        value: &'static str,
        version: PdfVersion,
    },
    TabsBreakPdfUa {
        page: ObjId,
        value: String,
        part: String,
        permitted: &'static str,
    },
    ScaleRefusedCeDimensions {
        page_index: usize,
        count: usize,
    },
    ScaleRefused(crate::scale_refusal::ScaleRefusal),
    Outline(OutlineEditError),
    ObjectCreationWouldExposeHiddenObjects {
        count: usize,
    },
    Bates(BatesError),
    RunningText(RunningTextError),
    PrinterMarks(PrinterMarksError),
    PageOp(crate::PageOpError),
    ClipUnreadable(String),
}

impl From<BatesError> for PageEditError {
    fn from(e: BatesError) -> Self {
        Self::Bates(e)
    }
}

impl From<RunningTextError> for PageEditError {
    fn from(e: RunningTextError) -> Self {
        Self::RunningText(e)
    }
}

impl From<PrinterMarksError> for PageEditError {
    fn from(e: PrinterMarksError) -> Self {
        Self::PrinterMarks(e)
    }
}

impl From<OutlineEditError> for PageEditError {
    fn from(e: OutlineEditError) -> Self {
        Self::Outline(e)
    }
}

impl From<PageTreeError> for PageEditError {
    fn from(e: PageTreeError) -> Self {
        Self::PageTree(e)
    }
}

impl From<SeparationSplitRefused> for PageEditError {
    fn from(e: SeparationSplitRefused) -> Self {
        Self::SeparationSplit(e)
    }
}

impl From<crate::scale_refusal::ScaleRefusal> for PageEditError {
    fn from(e: crate::scale_refusal::ScaleRefusal) -> Self {
        Self::ScaleRefused(e)
    }
}

/// Refuse an encrypted document whose password does not grant `bit`.
fn check_permission(core: &SessionCore, bit: PermissionBit) -> Result<(), PageEditError> {
    if encryption_forbids(&core.base, &[bit]) {
        return Err(PageEditError::DocumentEncrypted);
    }
    Ok(())
}

/// Refuse a page edit on a certified document: no `/P` value of Table 254
/// permits one.
fn check_certification(core: &SessionCore) -> Result<(), PageEditError> {
    match census(core).structural_refusal() {
        Some(permission) => Err(PageEditError::CertificationForbidsChange { permission }),
        None => Ok(()),
    }
}

/// `indices` ascending, each once.
fn distinct_sorted(indices: &[usize]) -> Vec<usize> {
    let mut out = indices.to_vec();
    out.sort_unstable();
    out.dedup();
    out
}

/// The base file's own entry for `key`, looked up physically: a `null`
/// value is an entry (unlike `Dict::get`, §7.3.7), so restoring the base's
/// spelling restores its bytes.
fn base_own_entry<'a>(core: &'a SessionCore, id: ObjId, key: &[u8]) -> Option<&'a Object> {
    let dict = core.base.get(id)?.value.as_dict()?;
    dict.0
        .iter()
        .find(|(k, _)| k.as_bytes() == key)
        .map(|(_, value)| value)
}

/// Commit `objects` as one command of `kind`.
fn commit_writes<H: SessionHost + ?Sized>(
    host: &mut H,
    kind: CommandKind,
    objects: Vec<ObjectWrite>,
) {
    apply::commit(
        host,
        Command {
            kind,
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );
}
