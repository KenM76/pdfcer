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
    /// Moved: [`DeskewMut::upscale_image`](crate::edit::DeskewMut).
    #[deprecated(
        since = "0.202.0",
        note = "use session.deskew_mut().upscale_image(..); forwarder: gui"
    )]
    pub fn upscale_image(
        &mut self,
        page_index: usize,
        object_index: usize,
        upscale: Upscale,
    ) -> Result<ImageUpscale, EditError> {
        self.deskew_mut()
            .upscale_image(page_index, object_index, upscale)
    }
}
