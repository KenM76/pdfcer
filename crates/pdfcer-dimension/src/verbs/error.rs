//! The refusal type of the ce dimension verbs.

use pdfcer_annot::verbs::AnnotEditError;
use pdfcer_model::object::ObjId;
use pdfcer_model::page_tree::PageTreeError;

use crate::{DimensionId, FractionMode, GroupId, ModelError};

/// A refusal from a verb in this module, one variant per
/// `pdfcer_core::edit::EditError` variant of the same name and shape; the
/// meaning and the operator-facing message live on that type.
///
/// Workspace-internal. Exhaustive on purpose, so core's `From` impl fails to
/// compile when a variant is added here without its counterpart.
#[derive(Debug, Clone)]
#[allow(missing_docs)] // each variant is documented on its EditError twin
pub enum DimensionEditError {
    /// A refusal of the annotation layer underneath.
    Annot(AnnotEditError),
    DocumentEncrypted,
    ObjectNumbersExhausted,
    PageTree(PageTreeError),
    DimensionModel(ModelError),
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
    ObjectCreationWouldExposeHiddenObjects {
        count: usize,
    },
    FieldObjectIsInPageTree {
        name: String,
        object: u32,
    },
    CarrierIsNotAStream {
        key: &'static str,
        id: ObjId,
        what: &'static str,
        verb: &'static str,
    },
    SidecarWrittenByNewerBuild {
        found: i64,
        supported: i64,
    },
    DimensionNotFound {
        id: u32,
    },
    DimensionGroupNotFound {
        id: u32,
    },
    DimensionGroupNotHideable {
        id: u32,
    },
    DimensionGroupIsDefault {
        id: u32,
    },
    DimensionGroupNotEmpty {
        id: u32,
        members: usize,
    },
    DimensionGroupSelfReassign {
        id: u32,
    },
    InvalidTolerance {
        reason: String,
    },
    MarkupOpacityOutOfRange {
        value: f64,
    },
    LineTypeScaleOutOfRange {
        value: f64,
    },
    DimensionFormatOutOfRange {
        fraction: FractionMode,
    },
    ResizeFactorInvalid {
        axis: &'static str,
        value: f64,
    },
    NoExtensionLines {
        id: u32,
    },
    ExtensionGapOutOfRange {
        id: u32,
        gap: f64,
        reach: f64,
    },
    NotACircularDimension {
        id: u32,
    },
    AreaNeedsClosedOutline,
    AreaNeedsThreeVertices {
        vertices: usize,
    },
    CentreGeometryDegenerate {
        reason: &'static str,
    },
    CentreGeometryHasNoLabel {
        id: u32,
    },
    CentreMarkRequired {
        id: u32,
    },
    NotACentreMarkHost {
        id: u32,
    },
    DimensionLabelEmpty,
    DimensionLabelTooLong {
        found: usize,
        max: usize,
    },
    DimensionLabelUnprintable {
        chars: String,
    },
    AnchorCycle {
        id: u32,
        target: u32,
    },
    AnchorRoleNotOnTarget {
        target: u32,
    },
    AnchorConditionNeedsLinear {
        id: u32,
    },
    AnchorAcrossPages {
        id: u32,
        target: u32,
    },
    AnchorPointOutOfRange {
        id: u32,
        point: usize,
        count: usize,
    },
    DimensionHasNoVertices {
        id: u32,
    },
    VertexNotPlaceable {
        id: u32,
        x: f64,
        y: f64,
    },
    VertexIndexOutOfRange {
        id: u32,
        index: usize,
        count: usize,
    },
    PerimeterWouldBeDegenerate {
        id: u32,
        shape: &'static str,
        remaining: usize,
        minimum: usize,
    },
    DimensionVertexCountFixed {
        id: u32,
        count: usize,
    },
}

impl DimensionEditError {
    /// No ce dimension has this id.
    pub(super) fn no_dimension(id: DimensionId) -> Self {
        Self::DimensionNotFound { id: id.0 }
    }

    /// No group has this id.
    pub(super) fn no_group(id: GroupId) -> Self {
        Self::DimensionGroupNotFound { id: id.0 }
    }
}

impl From<PageTreeError> for DimensionEditError {
    fn from(e: PageTreeError) -> Self {
        Self::PageTree(e)
    }
}

impl From<ModelError> for DimensionEditError {
    fn from(e: ModelError) -> Self {
        Self::DimensionModel(e)
    }
}

impl From<AnnotEditError> for DimensionEditError {
    fn from(e: AnnotEditError) -> Self {
        Self::Annot(e)
    }
}
