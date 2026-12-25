//! Enlarge a placed image's samples in place (pdfcer-gui request G198), the
//! twin of [`EditSession::deskew_image`]; the verb is `pdfcer-deskew`'s.

#[cfg(doc)]
use super::{CommandKind, DeskewEncoding};
use super::{EditError, EditSession};
pub use pdfcer_deskew::ImageUpscale;
#[cfg(doc)]
use pdfcer_ocr::upscale::MAX_OUTPUT_PIXELS;
use pdfcer_ocr::upscale::Upscale;

impl EditSession {
    /// **Enlarge a placed image's samples** by `upscale`'s factor and
    /// kernel, every colour channel, keeping its colour space, `/Decode` and
    /// bit depth — one undo entry ([`CommandKind::UpscaleImage`]).
    ///
    /// Each output sample is the kernel's weighted sum rounded and clamped
    /// to the sample range; at 1 bit that is a threshold at one half, so a
    /// bilevel scan stays bilevel. `/Indexed` images take the nearest
    /// sample (palette indices cannot be blended). The result is a **new**
    /// image XObject in the source's codec family
    /// ([`super::DeskewEncoding::SameFamily`]) drawn by a `Do` that replaces
    /// this placement's own; the CTM is unchanged, so the image keeps its
    /// place and size on the page. Other placements of the old XObject keep
    /// drawing it; when there are none it is deleted in the same undo entry.
    /// Fold a run over many pages with
    /// [`Self::coalesce_last_same`].
    ///
    /// # Errors
    ///
    /// - [`EditError::ImageUpscaleUnsupported`] for an identity factor, a
    ///   result over [`MAX_OUTPUT_PIXELS`], and every image
    ///   [`Self::deskew_image`] refuses as [`EditError::DeskewUnsupported`]
    ///   (inline, `/SMask` or `/Mask`, embedded alpha, undecodable).
    /// - [`EditError::ReplaceImageOnOther`] when the object is a path, text
    ///   or a form XObject.
    /// - [`crate::vector::VectorEditError::ObjectOutOfRange`],
    ///   [`EditError::PageOutOfRange`], [`EditError::VectorEditNoContents`],
    ///   [`EditError::DocumentEncrypted`],
    ///   [`EditError::CertificationForbidsChange`],
    ///   [`EditError::ObjectCreationWouldExposeHiddenObjects`],
    ///   [`EditError::ObjectNumbersExhausted`].
    pub fn upscale_image(
        &mut self,
        page_index: usize,
        object_index: usize,
        upscale: Upscale,
    ) -> Result<ImageUpscale, EditError> {
        pdfcer_deskew::upscale_image(self, page_index, object_index, upscale)
    }
}
