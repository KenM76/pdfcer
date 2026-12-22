//! Why a markup authoring verb refused.

use pdfcer_annot::markup_note::MarkupDateError;
use pdfcer_annot::verbs::AnnotEditError;
use pdfcer_fonts::vartext::VarTextError;
use pdfcer_model::object::ObjId;
use pdfcer_model::page_tree::PageTreeError;

/// A refusal from a markup authoring verb, one for one with the
/// `pdfcer_core::edit::EditError` variant it converts into; the operator-facing
/// message lives on that type.
///
/// Guard refusals shared with the other annotation verbs (encryption,
/// certification, page range, hidden objects, annotation lookup, wrong verb,
/// `/Annots` patching, object numbers) travel inside [`Self::Annot`], whose
/// own conversion is variant for variant. Exhaustive on purpose, so the
/// conversion fails to compile when a variant is added without its twin.
#[derive(Debug)]
#[allow(missing_docs)] // each variant is documented on its EditError twin
pub enum MarkupAuthorFault {
    Annot(AnnotEditError),
    PageTree(PageTreeError),
    Date(MarkupDateError),
    VarText(VarTextError),
    BorderEffectIntensityOutOfRange {
        given: f64,
    },
    EmptyGeometry,
    TooFewVertices {
        subtype: &'static str,
        needed: usize,
        given: usize,
    },
    FreeTextNoteConflictsWithText {
        spec_text: String,
        note_text: String,
    },
    AnnotationIsCeDimension {
        id: ObjId,
    },
    AnnotationContentsLocked {
        id: ObjId,
        subtype: String,
    },
}

impl From<AnnotEditError> for MarkupAuthorFault {
    fn from(e: AnnotEditError) -> Self {
        Self::Annot(e)
    }
}

impl From<PageTreeError> for MarkupAuthorFault {
    fn from(e: PageTreeError) -> Self {
        Self::PageTree(e)
    }
}

impl From<MarkupDateError> for MarkupAuthorFault {
    fn from(e: MarkupDateError) -> Self {
        Self::Date(e)
    }
}

impl From<VarTextError> for MarkupAuthorFault {
    fn from(e: VarTextError) -> Self {
        Self::VarText(e)
    }
}
