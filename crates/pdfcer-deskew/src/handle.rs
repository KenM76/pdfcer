//! The deskew feature handle: measure and correct a placed image's skew,
//! enlarge it, or replace it.

use pdfcer_import::image_author::ImageFit;
use pdfcer_import::image_import::ImportedImage;
use pdfcer_ocr::upscale::Upscale;
use pdfcer_samples::SkewEstimate;

use crate::deskew::ImageDeskew;
use crate::encode::DeskewEncoding;
use crate::host::DeskewHost;
use crate::replace::{ImageReplaceHost, ImageReplaceOutcome};
use crate::upscale::ImageUpscale;

/// Mutating placed-image verbs over a session.
pub struct DeskewMut<'a, H> {
    session: &'a mut H,
}

impl<'a, H> DeskewMut<'a, H> {
    /// A handle over `session`.
    pub const fn new(session: &'a mut H) -> Self {
        Self { session }
    }
}

impl<H: DeskewHost> DeskewMut<'_, H> {
    /// The index into `objects_mut().page_objects` of the page's largest image by
    /// area on the page — on a scanned page, the scan. `None` when the page
    /// draws no image (form XObjects are not counted).
    ///
    /// # Errors
    ///
    /// As `objects_mut().page_objects`.
    pub fn page_scan_image(&mut self, page_index: usize) -> Result<Option<usize>, H::Error> {
        self.session.largest_page_image(page_index)
    }

    /// **Measure the skew** of the image `object_index` on `page_index`
    /// (an index into `objects_mut().page_objects`), in the image's own sample
    /// grid. Read-only.
    ///
    /// Returns `Ok(None)` when the image holds too little ink to measure.
    /// The angle is relative to the image's rows; an image placed rotated
    /// on the page is measured before that rotation.
    ///
    /// # Errors
    ///
    /// As `Self::deskew_image`, except the angle checks.
    pub fn detect_image_skew(
        &mut self,
        page_index: usize,
        object_index: usize,
    ) -> Result<Option<SkewEstimate>, H::Error> {
        crate::deskew::detect_image_skew(self.session, page_index, object_index)
    }

    /// **Straighten a placed image**: rotate its samples `angle_degrees`
    /// clockwise as displayed about the image centre — the correction for a
    /// skew `Self::detect_image_skew` measured as `angle_degrees` — one
    /// undo entry (`CommandKind::DeskewImage`).
    ///
    /// The result is a **new** image XObject of the same size, colour space,
    /// `/Decode` and bit depth, encoded as `DeskewEncoding::SameFamily`
    /// (`Self::deskew_image_with` chooses otherwise), drawn by a `Do` that
    /// replaces this placement's own; the CTM in force is unchanged, so the
    /// image stays where it was on the page. Other placements of the old
    /// XObject keep drawing it; when there are none, it is unbound from the
    /// page and deleted in the same undo entry
    /// (`ImageDeskew::replaced_dropped`). Corners the rotation uncovers
    /// take the image's background value (`crate::deskew`).
    ///
    /// # Errors
    ///
    /// - `EditError::DeskewUnsupported` for an inline image, an image with
    ///   `/SMask`, `/Mask` or embedded alpha, an image whose samples cannot
    ///   be decoded, a non-finite angle, one beyond ±`MAX_SKEW_DEGREES`, or
    ///   one smaller than `MIN_DESKEW_DEGREES`.
    /// - `EditError::ReplaceImageOnOther` when the object is a path, text
    ///   or a form XObject.
    /// - `crate::vector::VectorH::Error::ObjectOutOfRange`,
    ///   `EditError::PageOutOfRange`, `EditError::VectorEditNoContents`,
    ///   `EditError::DocumentEncrypted`,
    ///   `EditError::CertificationForbidsChange`,
    ///   `EditError::ObjectCreationWouldExposeHiddenObjects`,
    ///   `EditError::ObjectNumbersExhausted`.
    pub fn deskew_image(
        &mut self,
        page_index: usize,
        object_index: usize,
        angle_degrees: f64,
    ) -> Result<ImageDeskew, H::Error> {
        self.deskew_image_with(
            page_index,
            object_index,
            angle_degrees,
            DeskewEncoding::SameFamily,
        )
    }

    /// `Self::deskew_image`, encoding the new image as `encoding` asks.
    /// A forced `DeskewEncoding::Dct` on an image JPEG cannot hold is
    /// written `FlateDecode`, with a note saying so.
    ///
    /// # Errors
    ///
    /// As `Self::deskew_image`.
    pub fn deskew_image_with(
        &mut self,
        page_index: usize,
        object_index: usize,
        angle_degrees: f64,
        encoding: DeskewEncoding,
    ) -> Result<ImageDeskew, H::Error> {
        crate::deskew::deskew_image_with(
            self.session,
            page_index,
            object_index,
            angle_degrees,
            encoding,
        )
    }

    /// **Enlarge a placed image's samples** by `upscale`'s factor and
    /// kernel, every colour channel, keeping its colour space, `/Decode` and
    /// bit depth — one undo entry (`CommandKind::UpscaleImage`).
    ///
    /// Each output sample is the kernel's weighted sum rounded and clamped
    /// to the sample range; at 1 bit that is a threshold at one half, so a
    /// bilevel scan stays bilevel. `/Indexed` images take the nearest
    /// sample (palette indices cannot be blended). The result is a **new**
    /// image XObject in the source's codec family
    /// (`super::DeskewEncoding::SameFamily`) drawn by a `Do` that replaces
    /// this placement's own; the CTM is unchanged, so the image keeps its
    /// place and size on the page. Other placements of the old XObject keep
    /// drawing it; when there are none it is deleted in the same undo entry.
    /// Fold a run over many pages with
    /// `Self::coalesce_last_same`.
    ///
    /// # Errors
    ///
    /// - `EditError::ImageUpscaleUnsupported` for an identity factor, a
    ///   result over `MAX_OUTPUT_PIXELS`, and every image
    ///   `Self::deskew_image` refuses as `EditError::DeskewUnsupported`
    ///   (inline, `/SMask` or `/Mask`, embedded alpha, undecodable).
    /// - `EditError::ReplaceImageOnOther` when the object is a path, text
    ///   or a form XObject.
    /// - `crate::vector::VectorH::Error::ObjectOutOfRange`,
    ///   `EditError::PageOutOfRange`, `EditError::VectorEditNoContents`,
    ///   `EditError::DocumentEncrypted`,
    ///   `EditError::CertificationForbidsChange`,
    ///   `EditError::ObjectCreationWouldExposeHiddenObjects`,
    ///   `EditError::ObjectNumbersExhausted`.
    pub fn upscale_image(
        &mut self,
        page_index: usize,
        object_index: usize,
        upscale: Upscale,
    ) -> Result<ImageUpscale, H::Error> {
        crate::upscale::upscale_image(self.session, page_index, object_index, upscale)
    }
}

impl<H: ImageReplaceHost> DeskewMut<'_, H> {
    /// **Replace the pixels of a placed image**, keeping where it is drawn,
    /// its size and its stacking order — one undo entry
    /// (`CommandKind::ReplaceImage`).
    ///
    /// `object_index` indexes `objects_mut().page_objects`. The image's `Do` (or
    /// its whole inline `BI … EI`, §8.9.7) is replaced by a `Do` of a new
    /// image XObject at the same point in the content stream, so the CTM in
    /// force — position, size, rotation, clip, opacity and layer — is the
    /// one the old image had. An image occupies the unit square under that
    /// CTM (ISO 32000-1 §8.9.4), so the new image is fitted to the same
    /// unit square:
    ///
    /// - `ImageFit::Stretch` fills it exactly, distorting a different
    ///   aspect ratio;
    /// - `ImageFit::Contain` keeps the new image's displayed aspect ratio,
    ///   measured against the old image's extent on the page, and centres
    ///   it. The image is then drawn under an extra `q … cm … Q`.
    ///
    /// The source's EXIF orientation is applied as `Self::add_image`
    /// applies it. Only this placement changes: other placements of the old
    /// XObject keep drawing it, and its bytes remain in an incremental save
    /// (redaction is the verb that removes content from a file).
    ///
    /// # Errors
    ///
    /// - `EditError::ReplaceImageOnOther` when the object is a path, text
    ///   or a form XObject.
    /// - `EditError::ImageRectDegenerate` when the old image's extent has
    ///   no area.
    /// - `crate::vector::VectorH::Error::ObjectOutOfRange`,
    ///   `EditError::PageOutOfRange`, `EditError::VectorEditNoContents`,
    ///   `EditError::DocumentEncrypted`,
    ///   `EditError::CertificationForbidsChange`,
    ///   `EditError::ObjectCreationWouldExposeHiddenObjects`.
    pub fn replace_image(
        &mut self,
        page_index: usize,
        object_index: usize,
        image: &ImportedImage,
        fit: ImageFit,
    ) -> Result<ImageReplaceOutcome, H::Error> {
        crate::replace::replace_image(self.session, page_index, object_index, image, fit)
    }
}
