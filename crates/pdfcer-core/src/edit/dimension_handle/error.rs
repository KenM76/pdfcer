//! `DimensionEditError` → [`EditError`], variant for variant: the ce dimension
//! verb bodies in `pdfcer_dimension::verbs` refuse with the twin, and the
//! public surface reports the original.

use crate::edit::EditError;
use pdfcer_dimension::verbs::DimensionEditError as D;

/// `from` as the [`EditError`] variant of the same name and fields.
macro_rules! same_variant {
    ($from:expr, { $($variant:ident $({ $($field:ident),* })? $(($inner:ident))?),* $(,)? }) => {
        match $from {
            D::Annot(e) => e.into(),
            $(D::$variant $({ $($field),* })? $(($inner))? => {
                EditError::$variant $({ $($field),* })? $(($inner))?
            })*
        }
    };
}

impl From<D> for EditError {
    fn from(e: D) -> Self {
        same_variant!(e, {
            DocumentEncrypted,
            ObjectNumbersExhausted,
            PageTree(e),
            DimensionModel(e),
            PageOutOfRange { index, count },
            NotADictionary { id, key },
            CertificationForbidsChange { permission },
            ObjectCreationWouldExposeHiddenObjects { count },
            FieldObjectIsInPageTree { name, object },
            CarrierIsNotAStream { key, id, what, verb },
            SidecarWrittenByNewerBuild { found, supported },
            DimensionNotFound { id },
            DimensionGroupNotFound { id },
            DimensionGroupNotHideable { id },
            DimensionGroupIsDefault { id },
            DimensionGroupNotEmpty { id, members },
            DimensionGroupSelfReassign { id },
            InvalidTolerance { reason },
            MarkupOpacityOutOfRange { value },
            LineTypeScaleOutOfRange { value },
            DimensionFormatOutOfRange { fraction },
            ResizeFactorInvalid { axis, value },
            NoExtensionLines { id },
            ExtensionGapOutOfRange { id, gap, reach },
            NotACircularDimension { id },
            AreaNeedsClosedOutline,
            AreaNeedsThreeVertices { vertices },
            CentreGeometryDegenerate { reason },
            CentreGeometryHasNoLabel { id },
            CentreMarkRequired { id },
            NotACentreMarkHost { id },
            DimensionLabelEmpty,
            DimensionLabelTooLong { found, max },
            DimensionLabelUnprintable { chars },
            AnchorCycle { id, target },
            AnchorRoleNotOnTarget { target },
            AnchorConditionNeedsLinear { id },
            AnchorAcrossPages { id, target },
            AnchorPointOutOfRange { id, point, count },
            DimensionHasNoVertices { id },
            VertexNotPlaceable { id, x, y },
            VertexIndexOutOfRange { id, index, count },
            PerimeterWouldBeDegenerate { id, shape, remaining, minimum },
            DimensionVertexCountFixed { id, count },
        })
    }
}
