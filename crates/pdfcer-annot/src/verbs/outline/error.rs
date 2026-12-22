//! What an outline verb refuses with.

use pdfcer_model::object::ObjId;
use pdfcer_model::page_tree::PageTreeError;

use crate::verbs::AnnotEditError;

/// A refusal from an outline verb: an [`AnnotEditError`], or one variant per
/// `pdfcer_core::edit::EditError` variant of the same name and shape; the
/// meaning and the operator-facing message live on that type.
///
/// Workspace-internal. Exhaustive on purpose, so core's `From` impl fails to
/// compile when a variant is added here without its counterpart.
#[derive(Debug, Clone)]
#[allow(missing_docs)] // each variant is documented on its EditError twin
pub enum OutlineEditError {
    Annot(AnnotEditError),
    FieldObjectIsInPageTree { name: String, object: u32 },
    OutlineRootIsNotAnItem { id: ObjId },
    OutlineItemNotFound { id: u32 },
    OutlineMoveIntoOwnSubtree { item: ObjId, target: ObjId },
    UnsupportedDestination { kind: &'static str },
    NamedDestinationNotFound { name: String },
    SelectionTooLargeForOneUndo { targets: usize, limit: usize },
    FieldNameEmpty,
    NamedDestinationTaken { name: String },
    NameTreeUnsupported,
}

impl From<AnnotEditError> for OutlineEditError {
    fn from(e: AnnotEditError) -> Self {
        Self::Annot(e)
    }
}

impl From<PageTreeError> for OutlineEditError {
    fn from(e: PageTreeError) -> Self {
        Self::Annot(e.into())
    }
}

/// `id` is not the dictionary the verb needs to read `key` from.
pub(super) fn not_a_dictionary(id: ObjId, key: &'static str) -> OutlineEditError {
    AnnotEditError::NotADictionary { id, key }.into()
}

/// `id` is not an item of this document's outline.
pub(super) const fn not_found(id: ObjId) -> OutlineEditError {
    OutlineEditError::OutlineItemNotFound { id: id.num }
}
