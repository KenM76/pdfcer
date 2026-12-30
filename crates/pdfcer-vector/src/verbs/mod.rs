//! Object edit verb bodies over the session base (decision 230).
//!
//! Workspace-internal: `pdfcer_core::edit::Objects` and `ObjectsMut` are the
//! public surface, and each method there is a one-line delegator mapping
//! [`ObjectEditError`] onto `pdfcer_core::edit::EditError` variant for variant.
//! A verb takes any [`ObjectHost`](host::ObjectHost), so the wrapper's commit
//! hooks and decomposition memo run exactly as when the body lived in core.

pub mod adopt;
pub mod annot_handle;
pub mod annot_opacity;
pub mod annot_restyle;
pub mod bake_appearances;
pub mod clip_annot;
pub mod copy;
pub mod cut;
pub mod delete;
pub mod form_group;
pub mod form_paint;
pub mod form_transform;
pub mod group;
pub mod host;
pub mod layer;
pub mod listing;
pub mod markup_rebake;
pub mod markup_regen;
pub mod markup_reshape;
pub mod markup_respan;
pub mod markup_style;
pub mod moving;
pub mod node_handle;
pub mod nodes;
pub mod objects_handle;
pub mod page_snap;
pub mod paint;
pub mod paste;
pub mod paste_annot;
pub mod paste_dimension;
pub mod paste_dimension_carry;
pub mod region;
pub mod resize;
pub mod resources;
pub mod restack;
pub mod review_markup;
pub mod shape_handle;
pub mod stroke_style;
pub mod surgery;
pub mod text_runs;
pub mod transform;
pub mod unshare;

use pdfcer_model::content::ContentError;
use pdfcer_model::object::ObjId;
use pdfcer_model::page_tree::PageTreeError;

use crate::{ClipError, VectorEditError};

/// A refusal from a verb in this module, one variant per
/// `pdfcer_core::edit::EditError` variant of the same name and shape; the
/// meaning and the operator-facing message live on that type.
///
/// Workspace-internal. Exhaustive on purpose, so core's `From` impl fails to
/// compile when a variant is added here without its counterpart.
#[derive(Debug)]
#[allow(missing_docs)] // each variant is documented on its EditError twin
pub enum ObjectEditError {
    DocumentEncrypted,
    CertificationForbidsChange { permission: u8 },
    PageTree(PageTreeError),
    PageOutOfRange { index: usize, count: usize },
    VectorEditNoContents { page_index: usize },
    VectorEditContent(ContentError),
    VectorEdit(VectorEditError),
    Clip(ClipError),
    Group(crate::group::GroupError),
    FormLeafOutOfRange { index: usize, count: usize },
    FormLeafSelectionSpansForms { first: ObjId, other: ObjId },
    NotADictionary { id: ObjId, key: &'static str },
    FormInheritsResources { form: ObjId },
    ObjectNumbersExhausted,
    ObjectCreationWouldExposeHiddenObjects { count: usize },
    FormNotOnPage { form: u32, page_index: usize },
    FormNestedInAnotherForm { form: u32 },
    LayerNotFound { id: ObjId },
    LayerContentNotRewritable { stream: ObjId, reason: &'static str },
    HandSignature(crate::hand_sig::HandSignatureError),
}

impl From<PageTreeError> for ObjectEditError {
    fn from(e: PageTreeError) -> Self {
        Self::PageTree(e)
    }
}

impl From<crate::hand_sig::HandSignatureError> for ObjectEditError {
    fn from(e: crate::hand_sig::HandSignatureError) -> Self {
        Self::HandSignature(e)
    }
}

impl From<crate::group::GroupError> for ObjectEditError {
    fn from(e: crate::group::GroupError) -> Self {
        Self::Group(e)
    }
}

impl From<ClipError> for ObjectEditError {
    fn from(e: ClipError) -> Self {
        Self::Clip(e)
    }
}

impl From<VectorEditError> for ObjectEditError {
    fn from(e: VectorEditError) -> Self {
        Self::VectorEdit(e)
    }
}
