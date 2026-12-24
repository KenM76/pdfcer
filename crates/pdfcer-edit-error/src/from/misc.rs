//! Conversions from the single-purpose verb errors of the feature crates.

use crate::EditError;
use pdfcer_model::page_tree::PageTreeError;

impl From<pdfcer_annot::verbs::GroupEditError> for EditError {
    fn from(e: pdfcer_annot::verbs::GroupEditError) -> Self {
        match e {
            pdfcer_annot::verbs::GroupEditError::Annot(e) => e.into(),
            pdfcer_annot::verbs::GroupEditError::Group(e) => Self::AnnotationGroup(e),
        }
    }
}

impl From<pdfcer_vector::verbs::annot_restyle::RestyleError> for EditError {
    fn from(e: pdfcer_vector::verbs::annot_restyle::RestyleError) -> Self {
        use pdfcer_vector::verbs::annot_restyle::RestyleError as R;
        match e {
            R::Annot(e) => e.into(),
            R::StylePropertyNotApplicable {
                id,
                subtype,
                property,
            } => Self::StylePropertyNotApplicable {
                id,
                subtype,
                property,
            },
            R::AnnotationIsCeDimension { id } => Self::AnnotationIsCeDimension { id },
            R::MarkupOpacityOutOfRange { value } => Self::MarkupOpacityOutOfRange { value },
            R::MarkerAppearanceForeign { id } => Self::MarkerAppearanceForeign { id },
        }
    }
}

impl From<pdfcer_deskew::DeskewFault> for EditError {
    fn from(f: pdfcer_deskew::DeskewFault) -> Self {
        match f {
            pdfcer_deskew::DeskewFault::Unsupported { reason } => {
                Self::DeskewUnsupported { reason }
            }
            pdfcer_deskew::DeskewFault::UpscaleUnsupported { reason } => {
                Self::ImageUpscaleUnsupported { reason }
            }
            pdfcer_deskew::DeskewFault::ObjectNumbersExhausted => Self::ObjectNumbersExhausted,
        }
    }
}

impl From<pdfcer_deskew::PlacedFault> for EditError {
    fn from(f: pdfcer_deskew::PlacedFault) -> Self {
        use pdfcer_deskew::PlacedFault as P;
        match f {
            P::PageTree(e) => Self::PageTree(e),
            P::PageOutOfRange { index, count } => Self::PageOutOfRange { index, count },
            P::NoContents { page_index } => Self::VectorEditNoContents { page_index },
            P::Content(e) => Self::VectorEditContent(e),
            P::ObjectOutOfRange { index, count } => {
                pdfcer_vector::VectorEditError::ObjectOutOfRange { index, count }.into()
            }
            P::NotAnImage { index, kind } => Self::ReplaceImageOnOther { index, kind },
            P::Deskew(f) => f.into(),
        }
    }
}

impl From<pdfcer_print_ready::FlattenFault> for EditError {
    fn from(f: pdfcer_print_ready::FlattenFault) -> Self {
        match f {
            pdfcer_print_ready::FlattenFault::PpiOutOfRange { ppi, min, max } => {
                Self::FlattenPpiOutOfRange { ppi, min, max }
            }
            pdfcer_print_ready::FlattenFault::PageOutOfRange { index, count } => {
                Self::PageOutOfRange { index, count }
            }
            pdfcer_print_ready::FlattenFault::Failed { page, reason } => {
                Self::TransparencyFlattenFailed { page, reason }
            }
            pdfcer_print_ready::FlattenFault::NotADictionary { id, key } => {
                Self::NotADictionary { id, key }
            }
            pdfcer_print_ready::FlattenFault::ObjectNumbersExhausted => {
                Self::ObjectNumbersExhausted
            }
            pdfcer_print_ready::FlattenFault::PageTree(e) => Self::PageTree(e),
        }
    }
}

impl From<pdfcer_metadata::verbs::InfoError> for EditError {
    fn from(e: pdfcer_metadata::verbs::InfoError) -> Self {
        match e {
            pdfcer_metadata::verbs::InfoError::DocumentEncrypted => Self::DocumentEncrypted,
            pdfcer_metadata::verbs::InfoError::InfoKeyReserved { key } => {
                Self::InfoKeyReserved { key }
            }
            pdfcer_metadata::verbs::InfoError::InvalidInfoKey { problem } => {
                Self::InvalidInfoKey { problem }
            }
            pdfcer_metadata::verbs::InfoError::NotADictionary { id, key } => {
                Self::NotADictionary { id, key }
            }
            pdfcer_metadata::verbs::InfoError::ObjectNumbersExhausted => {
                Self::ObjectNumbersExhausted
            }
            pdfcer_metadata::verbs::InfoError::ObjectCreationWouldExposeHiddenObjects { count } => {
                Self::ObjectCreationWouldExposeHiddenObjects { count }
            }
        }
    }
}

impl From<pdfcer_print_ready::InkFault> for EditError {
    fn from(f: pdfcer_print_ready::InkFault) -> Self {
        match f {
            pdfcer_print_ready::InkFault::NameRefused { name, reason } => {
                Self::InkNameRefused { name, reason }
            }
            pdfcer_print_ready::InkFault::AliasRefused { reason } => {
                Self::InkAliasRefused { reason }
            }
        }
    }
}

impl From<pdfcer_forms::verbs::link::LinkEditError> for EditError {
    fn from(e: pdfcer_forms::verbs::link::LinkEditError) -> Self {
        use pdfcer_forms::verbs::link::LinkEditError as L;
        match e {
            L::Annot(e) => e.into(),
            L::Outline(e) => e.into(),
            L::LinkVerbOnOther { id, subtype } => Self::LinkVerbOnOther { id, subtype },
            L::LinkUriInvalid { reason } => Self::LinkUriInvalid { reason },
            L::LinkBorderWidthInvalid { given } => Self::LinkBorderWidthInvalid { given },
            L::EmptyGeometry => Self::EmptyGeometry,
            L::NamedDestinationNotFound { name } => Self::NamedDestinationNotFound { name },
        }
    }
}

impl From<pdfcer_preflight::verbs::ua_title::TitleFault> for EditError {
    fn from(fault: pdfcer_preflight::verbs::ua_title::TitleFault) -> Self {
        match fault {
            pdfcer_preflight::verbs::ua_title::TitleFault::DocumentTitleMissing => Self::DocumentTitleMissing,
            pdfcer_preflight::verbs::ua_title::TitleFault::PdfuaIdentificationWithheld { part, reasons } => {
                Self::PdfuaIdentificationWithheld { part, reasons }
            }
            pdfcer_preflight::verbs::ua_title::TitleFault::XmpPacketUnwritable { reason } => Self::XmpPacketUnwritable { reason },
            pdfcer_preflight::verbs::ua_title::TitleFault::ObjectCreationWouldExposeHiddenObjects { count } => {
                Self::ObjectCreationWouldExposeHiddenObjects { count }
            }
            pdfcer_preflight::verbs::ua_title::TitleFault::LanguageTagMalformed { tag } => Self::LanguageTagMalformed { tag },
            pdfcer_preflight::verbs::ua_title::TitleFault::NoPageTreeRoot => Self::PageTree(PageTreeError::NoPageTreeRoot),
            pdfcer_preflight::verbs::ua_title::TitleFault::NotADictionary { id, key } => Self::NotADictionary { id, key },
            pdfcer_preflight::verbs::ua_title::TitleFault::ObjectNumbersExhausted => Self::ObjectNumbersExhausted,
        }
    }
}

impl From<pdfcer_import::verbs::place::PlaceFault> for EditError {
    fn from(fault: pdfcer_import::verbs::place::PlaceFault) -> Self {
        match fault {
            pdfcer_import::verbs::place::PlaceFault::RectDegenerate { w, h } => {
                EditError::ImageRectDegenerate { w, h }
            }
            pdfcer_import::verbs::place::PlaceFault::PageOutOfRange { index, count } => {
                EditError::PageOutOfRange { index, count }
            }
            pdfcer_import::verbs::place::PlaceFault::SourcePageOutOfRange { index, count } => {
                EditError::SourcePageOutOfRange { index, count }
            }
            pdfcer_import::verbs::place::PlaceFault::SourceContent(e) => {
                EditError::VectorEditContent(e)
            }
            pdfcer_import::verbs::place::PlaceFault::NotADictionary { id, key } => {
                EditError::NotADictionary { id, key }
            }
            pdfcer_import::verbs::place::PlaceFault::ObjectNumbersExhausted => {
                EditError::ObjectNumbersExhausted
            }
        }
    }
}

impl From<pdfcer_print_ready::PrintReadyFault> for EditError {
    fn from(f: pdfcer_print_ready::PrintReadyFault) -> Self {
        match f {
            pdfcer_print_ready::PrintReadyFault::PageTree(e) => Self::PageTree(e),
            pdfcer_print_ready::PrintReadyFault::NotADictionary { id, key } => {
                Self::NotADictionary { id, key }
            }
            pdfcer_print_ready::PrintReadyFault::ObjectNumbersExhausted => {
                Self::ObjectNumbersExhausted
            }
            pdfcer_print_ready::PrintReadyFault::AnnotationInPageTree { object } => {
                Self::FieldObjectIsInPageTree {
                    name: "the annotation".to_owned(),
                    object,
                }
            }
        }
    }
}

impl From<pdfcer_xfa::verbs::XfaFault> for EditError {
    fn from(fault: pdfcer_xfa::verbs::XfaFault) -> Self {
        match fault {
            pdfcer_xfa::verbs::XfaFault::NotDynamic => EditError::XfaNotDynamic,
            pdfcer_xfa::verbs::XfaFault::Signed { signatures } => {
                EditError::XfaSigned { signatures }
            }
            pdfcer_xfa::verbs::XfaFault::NotADictionary { id, key } => {
                EditError::NotADictionary { id, key }
            }
            pdfcer_xfa::verbs::XfaFault::ObjectNumbersExhausted => {
                EditError::ObjectNumbersExhausted
            }
        }
    }
}

impl From<pdfcer_vector::verbs::markup_reshape::ReshapeError> for EditError {
    fn from(e: pdfcer_vector::verbs::markup_reshape::ReshapeError) -> Self {
        match e {
            pdfcer_vector::verbs::markup_reshape::ReshapeError::Annot(e) => e.into(),
            pdfcer_vector::verbs::markup_reshape::ReshapeError::MarkupSpec(e) => Self::MarkupSpec(e),
            pdfcer_vector::verbs::markup_reshape::ReshapeError::AnnotationIsCeDimension { id } => Self::AnnotationIsCeDimension { id },
            pdfcer_vector::verbs::markup_reshape::ReshapeError::AnnotationLocked { id, subtype } => {
                Self::AnnotationLocked { id, subtype }
            }
            pdfcer_vector::verbs::markup_reshape::ReshapeError::NotADictionary { id, key } => Self::NotADictionary { id, key },
            pdfcer_vector::verbs::markup_reshape::ReshapeError::AnnotationVertexIndexOutOfRange {
                id,
                subtype,
                index,
                count,
            } => Self::AnnotationVertexIndexOutOfRange {
                id,
                subtype,
                index,
                count,
            },
            pdfcer_vector::verbs::markup_reshape::ReshapeError::AnnotationVertexNotPlaceable { id, x, y } => {
                Self::AnnotationVertexNotPlaceable { id, x, y }
            }
            pdfcer_vector::verbs::markup_reshape::ReshapeError::GeometryNotReshapable {
                id,
                subtype,
                edit,
                reason,
            } => Self::GeometryNotReshapable {
                id,
                subtype,
                edit,
                reason,
            },
            pdfcer_vector::verbs::markup_reshape::ReshapeError::InkPointIndexOutOfRange {
                id,
                stroke,
                index,
                count,
            } => Self::InkPointIndexOutOfRange {
                id,
                stroke,
                index,
                count,
            },
            pdfcer_vector::verbs::markup_reshape::ReshapeError::InkStrokeIndexOutOfRange { id, index, count } => {
                Self::InkStrokeIndexOutOfRange { id, index, count }
            }
            pdfcer_vector::verbs::markup_reshape::ReshapeError::InkStrokeWouldBreachPointFloor { id, stroke, count } => {
                Self::InkStrokeWouldBreachPointFloor { id, stroke, count }
            }
            pdfcer_vector::verbs::markup_reshape::ReshapeError::InkVerbOnNonInk { id, subtype } => Self::InkVerbOnNonInk { id, subtype },
            pdfcer_vector::verbs::markup_reshape::ReshapeError::InkWouldBeEmpty { id, strokes } => Self::InkWouldBeEmpty { id, strokes },
            pdfcer_vector::verbs::markup_reshape::ReshapeError::ReshapeWouldBreachVertexFloor {
                id,
                subtype,
                remaining,
                minimum,
            } => Self::ReshapeWouldBreachVertexFloor {
                id,
                subtype,
                remaining,
                minimum,
            },
            pdfcer_vector::verbs::markup_reshape::ReshapeError::TextMarkupVerbOnOther { id, subtype } => {
                Self::TextMarkupVerbOnOther { id, subtype }
            }
            pdfcer_vector::verbs::markup_reshape::ReshapeError::EmptyGeometry => Self::EmptyGeometry,
        }
    }
}

impl From<pdfcer_vector::verbs::resize::ResizeError> for EditError {
    fn from(e: pdfcer_vector::verbs::resize::ResizeError) -> Self {
        match e {
            pdfcer_vector::verbs::resize::ResizeError::Annot(e) => e.into(),
            pdfcer_vector::verbs::resize::ResizeError::MarkupSpec(e) => Self::MarkupSpec(e),
            pdfcer_vector::verbs::resize::ResizeError::VariableText(e) => Self::VariableText(e),
            pdfcer_vector::verbs::resize::ResizeError::FixedSizeMarker { subtype, why } => {
                Self::ResizeFixedSizeMarker { subtype, why }
            }
            pdfcer_vector::verbs::resize::ResizeError::AppearanceNotRebuildable {
                subtype,
                uniform,
                why,
            } => Self::ResizeAppearanceNotRebuildable {
                subtype,
                uniform,
                why,
            },
        }
    }
}

impl From<pdfcer_vector::verbs::markup_style::MarkupStyleError> for EditError {
    fn from(e: pdfcer_vector::verbs::markup_style::MarkupStyleError) -> Self {
        match e {
            pdfcer_vector::verbs::markup_style::MarkupStyleError::Annot(e) => e.into(),
            pdfcer_vector::verbs::markup_style::MarkupStyleError::MarkupSpec(e) => Self::MarkupSpec(e),
            pdfcer_vector::verbs::markup_style::MarkupStyleError::VariableText(e) => Self::VariableText(e),
            pdfcer_vector::verbs::markup_style::MarkupStyleError::StylePropertyNotApplicable {
                id,
                subtype,
                property,
            } => Self::StylePropertyNotApplicable {
                id,
                subtype,
                property,
            },
            pdfcer_vector::verbs::markup_style::MarkupStyleError::StampLabelEmpty { id } => Self::StampLabelEmpty { id },
            pdfcer_vector::verbs::markup_style::MarkupStyleError::FreeTextIsRichText { id } => Self::FreeTextIsRichText { id },
            pdfcer_vector::verbs::markup_style::MarkupStyleError::FreeTextAppearanceForeign { id } => {
                Self::FreeTextAppearanceForeign { id }
            }
            pdfcer_vector::verbs::markup_style::MarkupStyleError::MarkupOpacityOutOfRange { value } => {
                Self::MarkupOpacityOutOfRange { value }
            }
            pdfcer_vector::verbs::markup_style::MarkupStyleError::BorderEffectIntensityOutOfRange { given } => {
                Self::BorderEffectIntensityOutOfRange { given }
            }
            pdfcer_vector::verbs::markup_style::MarkupStyleError::AnnotationIsCeDimension { id } => {
                Self::AnnotationIsCeDimension { id }
            }
            pdfcer_vector::verbs::markup_style::MarkupStyleError::AnnotationLocked { id, subtype } => {
                Self::AnnotationLocked { id, subtype }
            }
            pdfcer_vector::verbs::markup_style::MarkupStyleError::NotADictionary { id, key } => Self::NotADictionary { id, key },
        }
    }
}

impl From<pdfcer_preflight::verbs::ObjectNumbersExhausted> for EditError {
    fn from(_: pdfcer_preflight::verbs::ObjectNumbersExhausted) -> Self {
        Self::ObjectNumbersExhausted
    }
}

use pdfcer_vector::verbs::paste::PasteError;

impl From<PasteError<EditError>> for EditError {
    fn from(e: PasteError<EditError>) -> Self {
        match e {
            pdfcer_vector::verbs::paste::PasteError::Object(e) => e.into(),
            pdfcer_vector::verbs::paste::PasteError::Annot(e) => e.into(),
            pdfcer_vector::verbs::paste::PasteError::Host(e) => e,
        }
    }
}

impl From<pdfcer_vector::markup_options::MarkupOptionsError> for EditError {
    fn from(e: pdfcer_vector::markup_options::MarkupOptionsError) -> Self {
        use pdfcer_vector::markup_options::MarkupOptionsError as R;
        match e {
            R::OpacityOutOfRange { value } => Self::MarkupOpacityOutOfRange { value },
            R::HandSignature(e) => Self::HandSignature(e),
            R::Note(e) => e.into(),
        }
    }
}

impl From<pdfcer_annot::markup_note::MarkupDateError> for EditError {
    fn from(e: pdfcer_annot::markup_note::MarkupDateError) -> Self {
        Self::MarkupDateMalformed {
            value: e.value,
            why: e.why,
        }
    }
}
