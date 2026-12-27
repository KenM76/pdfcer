//! Measure and correct the skew of a placed scan image (pdfcer-gui request
//! G165). The verbs are `pdfcer-deskew`'s; the image analysis is in
//! [`crate::deskew`].

use super::{CommandKind, EditError, EditSession, ObjectWrite};
use crate::vector::ImageObject;
use pdfcer_deskew::DeskewHost;
pub use pdfcer_deskew::{DeskewEncoding, ImageDeskew, MIN_DESKEW_DEGREES};
use pdfcer_model::object::{Dict, ObjId};
use pdfcer_model::span::ByteSpan;
use pdfcer_model::view::DocumentView;
use pdfcer_samples::SkewEstimate;

/// Placed-image deskew, upscale and replace verbs.
pub type DeskewMut<'a> = pdfcer_deskew::DeskewMut<'a, EditSession>;

impl EditSession {
    /// The placed-image deskew, upscale and replace verbs.
    pub const fn deskew_mut(&mut self) -> DeskewMut<'_> {
        DeskewMut::new(self)
    }

    /// Moved: [`DeskewMut::page_scan_image`](crate::edit::DeskewMut).
    #[deprecated(
        since = "0.202.0",
        note = "use session.deskew_mut().page_scan_image(..); forwarder: gui"
    )]
    pub fn page_scan_image(&mut self, page_index: usize) -> Result<Option<usize>, EditError> {
        self.deskew_mut().page_scan_image(page_index)
    }

    /// Moved: [`DeskewMut::detect_image_skew`](crate::edit::DeskewMut).
    #[deprecated(
        since = "0.202.0",
        note = "use session.deskew_mut().detect_image_skew(..); forwarder: gui"
    )]
    pub fn detect_image_skew(
        &mut self,
        page_index: usize,
        object_index: usize,
    ) -> Result<Option<SkewEstimate>, EditError> {
        self.deskew_mut()
            .detect_image_skew(page_index, object_index)
    }

    /// Moved: [`DeskewMut::deskew_image`](crate::edit::DeskewMut).
    #[deprecated(
        since = "0.202.0",
        note = "use session.deskew_mut().deskew_image(..); forwarder: gui"
    )]
    pub fn deskew_image(
        &mut self,
        page_index: usize,
        object_index: usize,
        angle_degrees: f64,
    ) -> Result<ImageDeskew, EditError> {
        self.deskew_mut()
            .deskew_image(page_index, object_index, angle_degrees)
    }

    /// Moved: [`DeskewMut::deskew_image_with`](crate::edit::DeskewMut).
    #[deprecated(
        since = "0.202.0",
        note = "use session.deskew_mut().deskew_image_with(..); forwarder: gui"
    )]
    pub fn deskew_image_with(
        &mut self,
        page_index: usize,
        object_index: usize,
        angle_degrees: f64,
        encoding: DeskewEncoding,
    ) -> Result<ImageDeskew, EditError> {
        self.deskew_mut()
            .deskew_image_with(page_index, object_index, angle_degrees, encoding)
    }
}

/// [`EditSession::page_scan_image`] on any [`DocumentView`], read-only: the
/// index, into the page's decomposition, of the
/// page's largest image by area. On [`EditSession::view`] it is the index
/// [`objects_mut().page_objects`](crate::edit::EditSession::objects_mut) uses.
///
/// # Errors
///
/// [`EditError::PageTree`], [`EditError::PageOutOfRange`],
/// [`EditError::VectorEditNoContents`], [`EditError::VectorEditContent`].
pub fn page_scan_image(
    view: &DocumentView<'_>,
    page_index: usize,
) -> Result<Option<usize>, EditError> {
    Ok(pdfcer_deskew::view_page_scan_image(view, page_index)?)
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
    Ok(pdfcer_deskew::view_detect_image_skew(
        view,
        page_index,
        object_index,
    )?)
}

/// The image-placement half of `pdfcer-deskew`'s verbs.
impl DeskewHost for EditSession {
    type Error = EditError;

    fn editable_placed_image(
        &mut self,
        page_index: usize,
        object_index: usize,
    ) -> Result<ImageObject, EditError> {
        crate::edit::image_replace::editable_placed_image(self, page_index, object_index)
    }

    fn largest_page_image(&mut self, page_index: usize) -> Result<Option<usize>, EditError> {
        Ok(pdfcer_deskew::largest_image(
            &*self.objects_mut().page_objects(page_index)?,
        ))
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
        crate::edit::image_replace::repoint_image_placement(
            self, kind, page_index, span, image_id, prior, invocation,
        )
    }

    fn drop_replaced_image(
        &mut self,
        kind: CommandKind,
        page_index: usize,
        old: ObjId,
    ) -> Result<bool, EditError> {
        pdfcer_deskew::drop_replaced_image(self, kind, page_index, old)
    }
}
