//! Looking up a placed image on a page, read-only, for any [`DocumentView`].

use crate::DeskewFault;
use crate::deskew::{detect_skew_of, largest_image};
use pdfcer_model::page_tree::{self, Page, PageTreeError};
use pdfcer_model::view::DocumentView;
use pdfcer_samples::SkewEstimate;
use pdfcer_vector::{ImageObject, ImageSource, Matrix, PageObjects, VectorObject, decompose_page};

/// Why a placed image could not be looked up, one for one with the
/// `pdfcer_core::edit::EditError` variants it converts into.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum PlacedFault {
    /// The page tree cannot be read.
    #[error(transparent)]
    PageTree(#[from] PageTreeError),
    /// `EditError::PageOutOfRange`.
    #[error("page {index} is out of range ({count} pages)")]
    PageOutOfRange {
        /// The index asked for.
        index: usize,
        /// The page count.
        count: usize,
    },
    /// `EditError::VectorEditNoContents`: the page has no content stream.
    #[error("page {page_index} has no content stream")]
    NoContents {
        /// The page.
        page_index: usize,
    },
    /// `EditError::VectorEditContent`: the content stream does not parse.
    #[error("the page content cannot be read: {0}")]
    Content(#[source] pdfcer_model::content::ContentError),
    /// `VectorEditError::ObjectOutOfRange`.
    #[error("object {index} is out of range ({count} objects)")]
    ObjectOutOfRange {
        /// The index asked for.
        index: usize,
        /// The object count.
        count: usize,
    },
    /// `EditError::ReplaceImageOnOther`: the object is not an image.
    #[error("page object {index} is {kind}, not an image")]
    NotAnImage {
        /// The object index.
        index: usize,
        /// `"path"`, `"text"` or `"form"`.
        kind: &'static str,
    },
    /// The image cannot be measured.
    #[error(transparent)]
    Deskew(#[from] DeskewFault),
}

fn view_page_objects(
    view: &DocumentView<'_>,
    page_index: usize,
) -> Result<(Page, PageObjects), PlacedFault> {
    let mut pages = page_tree::pages_in(view.graph())?;
    let count = pages.len();
    if page_index >= count {
        return Err(PlacedFault::PageOutOfRange {
            index: page_index,
            count,
        });
    }
    let page = pages.swap_remove(page_index);
    if page.contents.is_empty() {
        return Err(PlacedFault::NoContents { page_index });
    }
    let model = decompose_page(view, &page, Matrix::IDENTITY).map_err(PlacedFault::Content)?;
    Ok((page, model))
}

/// The index of the largest placed image on page `page_index`, read-only.
///
/// # Errors
///
/// The page is out of range, has no content, or its content does not parse.
pub fn view_page_scan_image(
    view: &DocumentView<'_>,
    page_index: usize,
) -> Result<Option<usize>, PlacedFault> {
    Ok(largest_image(&view_page_objects(view, page_index)?.1))
}

/// The skew of placed image `object_index` on page `page_index`, read-only.
///
/// # Errors
///
/// As [`view_page_scan_image`], an object that is not an image, and an
/// image the correction would refuse.
pub fn view_detect_image_skew(
    view: &DocumentView<'_>,
    page_index: usize,
    object_index: usize,
) -> Result<Option<SkewEstimate>, PlacedFault> {
    let (page, model) = view_page_objects(view, page_index)?;
    let placed = placed_image(&model, object_index)?;
    Ok(detect_skew_of(view, placed, (*page.resources).clone())?)
}

/// Placed image `object_index` of `model`, a form XObject excluded.
///
/// # Errors
///
/// [`PlacedFault::ObjectOutOfRange`] or [`PlacedFault::NotAnImage`].
pub fn placed_image(model: &PageObjects, object_index: usize) -> Result<ImageObject, PlacedFault> {
    match model.objects.get(object_index) {
        None => Err(PlacedFault::ObjectOutOfRange {
            index: object_index,
            count: model.objects.len(),
        }),
        Some(VectorObject::Image(img)) if img.source != ImageSource::Form => Ok(img.clone()),
        Some(other) => Err(PlacedFault::NotAnImage {
            index: object_index,
            kind: match other {
                VectorObject::Path(_) => "path",
                VectorObject::Text(_) => "text",
                VectorObject::Image(_) => "form",
            },
        }),
    }
}
