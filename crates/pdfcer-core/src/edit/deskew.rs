//! Measure and correct the skew of a placed scan image (pdfcer-gui request
//! G165). The verbs are `pdfcer-deskew`'s; the image analysis is in
//! [`crate::deskew`].

use super::{CommandKind, EditError, EditSession, ObjectWrite};
use crate::object::{Dict, ObjId};
use crate::page_tree::{self, Page};
use crate::span::ByteSpan;
use crate::vector::{ImageObject, Matrix, PageObjects, decompose_page};
use crate::view::DocumentView;
pub use pdfcer_deskew::{DeskewEncoding, ImageDeskew, MIN_DESKEW_DEGREES};
use pdfcer_deskew::{DeskewFault, DeskewHost};
use pdfcer_samples::SkewEstimate;

impl EditSession {
    /// The index into [`Self::page_objects`] of the page's largest image by
    /// area on the page — on a scanned page, the scan. `None` when the page
    /// draws no image (form XObjects are not counted).
    ///
    /// # Errors
    ///
    /// As [`Self::page_objects`].
    pub fn page_scan_image(&mut self, page_index: usize) -> Result<Option<usize>, EditError> {
        Ok(pdfcer_deskew::largest_image(
            &*self.objects_mut().page_objects(page_index)?,
        ))
    }

    /// **Measure the skew** of the image `object_index` on `page_index`
    /// (an index into [`Self::page_objects`]), in the image's own sample
    /// grid. Read-only.
    ///
    /// Returns `Ok(None)` when the image holds too little ink to measure.
    /// The angle is relative to the image's rows; an image placed rotated
    /// on the page is measured before that rotation.
    ///
    /// # Errors
    ///
    /// As [`Self::deskew_image`], except the angle checks.
    pub fn detect_image_skew(
        &mut self,
        page_index: usize,
        object_index: usize,
    ) -> Result<Option<SkewEstimate>, EditError> {
        pdfcer_deskew::detect_image_skew(self, page_index, object_index)
    }

    /// **Straighten a placed image**: rotate its samples `angle_degrees`
    /// clockwise as displayed about the image centre — the correction for a
    /// skew [`Self::detect_image_skew`] measured as `angle_degrees` — one
    /// undo entry ([`CommandKind::DeskewImage`]).
    ///
    /// The result is a **new** image XObject of the same size, colour space,
    /// `/Decode` and bit depth, encoded as [`DeskewEncoding::SameFamily`]
    /// ([`Self::deskew_image_with`] chooses otherwise), drawn by a `Do` that
    /// replaces this placement's own; the CTM in force is unchanged, so the
    /// image stays where it was on the page. Other placements of the old
    /// XObject keep drawing it; when there are none, it is unbound from the
    /// page and deleted in the same undo entry
    /// ([`ImageDeskew::replaced_dropped`]). Corners the rotation uncovers
    /// take the image's background value ([`crate::deskew`]).
    ///
    /// # Errors
    ///
    /// - [`EditError::DeskewUnsupported`] for an inline image, an image with
    ///   `/SMask`, `/Mask` or embedded alpha, an image whose samples cannot
    ///   be decoded, a non-finite angle, one beyond ±[`MAX_SKEW_DEGREES`], or
    ///   one smaller than [`MIN_DESKEW_DEGREES`].
    /// - [`EditError::ReplaceImageOnOther`] when the object is a path, text
    ///   or a form XObject.
    /// - [`crate::vector::VectorEditError::ObjectOutOfRange`],
    ///   [`EditError::PageOutOfRange`], [`EditError::VectorEditNoContents`],
    ///   [`EditError::DocumentEncrypted`],
    ///   [`EditError::CertificationForbidsChange`],
    ///   [`EditError::ObjectCreationWouldExposeHiddenObjects`],
    ///   [`EditError::ObjectNumbersExhausted`].
    pub fn deskew_image(
        &mut self,
        page_index: usize,
        object_index: usize,
        angle_degrees: f64,
    ) -> Result<ImageDeskew, EditError> {
        self.deskew_image_with(
            page_index,
            object_index,
            angle_degrees,
            DeskewEncoding::SameFamily,
        )
    }

    /// [`Self::deskew_image`], encoding the new image as `encoding` asks.
    /// A forced [`DeskewEncoding::Dct`] on an image JPEG cannot hold is
    /// written `FlateDecode`, with a note saying so.
    ///
    /// # Errors
    ///
    /// As [`Self::deskew_image`].
    pub fn deskew_image_with(
        &mut self,
        page_index: usize,
        object_index: usize,
        angle_degrees: f64,
        encoding: DeskewEncoding,
    ) -> Result<ImageDeskew, EditError> {
        pdfcer_deskew::deskew_image_with(self, page_index, object_index, angle_degrees, encoding)
    }
}

/// The page `page_index` of `view` and its decomposition, as
/// [`EditSession::page_objects`] builds it on the session's own view.
fn view_page_objects(
    view: &DocumentView<'_>,
    page_index: usize,
) -> Result<(Page, PageObjects), EditError> {
    let mut pages = page_tree::pages_in(view.graph())?;
    let count = pages.len();
    if page_index >= count {
        return Err(EditError::PageOutOfRange {
            index: page_index,
            count,
        });
    }
    let page = pages.swap_remove(page_index);
    if page.contents.is_empty() {
        return Err(EditError::VectorEditNoContents { page_index });
    }
    let model =
        decompose_page(view, &page, Matrix::IDENTITY).map_err(EditError::VectorEditContent)?;
    Ok((page, model))
}

/// [`EditSession::page_scan_image`] on any [`DocumentView`], read-only: the
/// index, into [`decompose_page`]`(view, page, Matrix::IDENTITY)`, of the
/// page's largest image by area. On [`EditSession::view`] it is the index
/// [`EditSession::page_objects`] uses.
///
/// # Errors
///
/// [`EditError::PageTree`], [`EditError::PageOutOfRange`],
/// [`EditError::VectorEditNoContents`], [`EditError::VectorEditContent`].
pub fn page_scan_image(
    view: &DocumentView<'_>,
    page_index: usize,
) -> Result<Option<usize>, EditError> {
    Ok(pdfcer_deskew::largest_image(
        &view_page_objects(view, page_index)?.1,
    ))
}

/// [`EditSession::detect_image_skew`] on any [`DocumentView`], read-only:
/// the same angle and confidence, so a shell can measure on a worker thread
/// and commit with [`EditSession::deskew_image`]. `object_index` is as in
/// [`page_scan_image`].
///
/// The session method's edit refusals (encryption permissions,
/// certification, hidden objects) are not applied: they guard the
/// correction, not the measurement.
///
/// # Errors
///
/// As [`page_scan_image`], plus [`EditError::DeskewUnsupported`] and
/// [`EditError::ReplaceImageOnOther`] and
/// [`crate::vector::VectorEditError::ObjectOutOfRange`] as
/// [`EditSession::deskew_image`] reports them.
pub fn detect_image_skew(
    view: &DocumentView<'_>,
    page_index: usize,
    object_index: usize,
) -> Result<Option<SkewEstimate>, EditError> {
    let (page, model) = view_page_objects(view, page_index)?;
    let placed = super::image_replace::placed_image(&model, object_index)?;
    Ok(pdfcer_deskew::detect_skew_of(view, placed, page.resources)?)
}

impl From<DeskewFault> for EditError {
    fn from(f: DeskewFault) -> Self {
        match f {
            DeskewFault::Unsupported { reason } => Self::DeskewUnsupported { reason },
            DeskewFault::UpscaleUnsupported { reason } => Self::ImageUpscaleUnsupported { reason },
            DeskewFault::ObjectNumbersExhausted => Self::ObjectNumbersExhausted,
        }
    }
}

/// The image-placement half of `pdfcer-deskew`'s verbs.
impl DeskewHost for EditSession {
    type Error = EditError;

    fn editable_placed_image(
        &mut self,
        page_index: usize,
        object_index: usize,
    ) -> Result<ImageObject, EditError> {
        Self::editable_placed_image(self, page_index, object_index)
    }

    fn page_resources(&mut self, page_index: usize) -> Result<Dict, EditError> {
        Ok(self
            .pages()?
            .get(page_index)
            .map(|p| p.resources.clone())
            .unwrap_or_default())
    }

    fn repoint_image_placement(
        &mut self,
        kind: CommandKind,
        page_index: usize,
        span: ByteSpan,
        image_id: ObjId,
        prior: Vec<ObjectWrite>,
        invocation: fn(&[u8]) -> Vec<u8>,
    ) -> Result<Vec<u8>, EditError> {
        Self::repoint_image_placement(self, kind, page_index, span, image_id, prior, invocation)
    }

    fn drop_replaced_image(
        &mut self,
        kind: CommandKind,
        page_index: usize,
        old: ObjId,
    ) -> Result<bool, EditError> {
        Self::drop_replaced_image(self, kind, page_index, old)
    }
}
