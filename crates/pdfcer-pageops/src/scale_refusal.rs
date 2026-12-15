//! Why a page scale is refused before anything is written.

use pdfcer_model::object::ObjId;

/// A refusal of `pdfcer_core::edit::PageOpsMut::scale_pages` that the operator
/// can act on; each is raised before any page is rewritten, so the document
/// is unchanged.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum ScaleRefusal {
    /// A selected page carries a `/Redact` mark whose `/Rect` or
    /// `/QuadPoints` cannot be mapped in full to numbers a PDF real can hold
    /// (a string, an odd count, a value that overflows).
    ///
    /// The quadrilaterals say what a redaction removes (ISO 32000-2
    /// §12.5.6.23); leaving them behind while the content moves would make
    /// the mark remove the wrong area.
    #[error(
        "page {} has a redaction mark whose area can't be moved with the page: apply or \
         redraw it first",
        page_index + 1
    )]
    Redaction {
        /// 0-based page index.
        page_index: usize,
    },

    /// A measurement scale on a selected page would, at the new size, hold a
    /// conversion factor a PDF real cannot write (out of range, or rounded
    /// to zero).
    #[error(
        "page {} has a measurement scale that the new size would turn into a number a PDF \
         cannot hold",
        page_index + 1
    )]
    MeasureFactor {
        /// 0-based page index.
        page_index: usize,
    },
    /// The measure chosen to reuse is not a rectilinear measure.
    #[error("object {} is not a rectilinear measure, so it cannot be reused", object.num)]
    ReuseNotAMeasure {
        /// The object asked for.
        object: ObjId,
    },
    /// The measure chosen to reuse does not carry the conversion factor (or
    /// unit) page `page_index` needs after scaling.
    #[error(
        "object {} does not carry the measurement scale page {} needs after scaling",
        object.num,
        page_index + 1
    )]
    ReuseMismatch {
        /// The object asked for.
        object: ObjId,
        /// 0-based page index.
        page_index: usize,
    },
    /// A measurement scale could not be copied.
    #[error("page {} has a measurement scale that could not be copied", page_index + 1)]
    MeasureNotCopied {
        /// 0-based page index.
        page_index: usize,
    },
    /// An annotation on a selected page is shared with an unscaled page and
    /// cannot be copied without leaving a pop-up, reply or field link
    /// pointing at the wrong annotation.
    #[error(
        "page {} shares annotation {} with a page that is not being scaled, and it is linked \
         to a pop-up, reply or form field, so it can't be copied for this page",
        page_index + 1,
        object.num
    )]
    SharedAnnotation {
        /// 0-based page index.
        page_index: usize,
        /// The shared annotation.
        object: ObjId,
    },
    /// An article bead (or the `/B` array holding it) on a selected page is
    /// also listed by a page that is not being scaled. A bead belongs to one
    /// page (`/P`, ISO 32000-2 §12.4.3) and is chained to its neighbours
    /// through `/N` and `/V`, so a copy would leave the thread pointing at the
    /// original.
    #[error(
        "page {} shares article bead {} with a page that is not being scaled, so it can't be \
         moved with this page",
        page_index + 1,
        object.num
    )]
    SharedBead {
        /// 0-based page index.
        page_index: usize,
        /// The shared bead, or the shared `/B` array.
        object: ObjId,
    },
    /// A viewport shared with an unscaled page could not be copied.
    #[error("page {} has a viewport that could not be copied", page_index + 1)]
    ViewportNotCopied {
        /// 0-based page index.
        page_index: usize,
    },
}
