//! Set or reset any of a page's four visible-region boxes — crop, bleed,
//! trim, art — with a rectangle per page, as one undoable command
//! (ISO 32000-2 §14.11.2, Table 30).

use super::*;

impl<H: PageHost> PageOpsMut<'_, H> {
    /// Apply box changes to any set of pages, each with its own rectangle,
    /// as **one** undoable command (ISO 32000-2 §14.11.2, Table 30).
    ///
    /// A crop change follows [`crate::edit::PageOpsMut::set_crop_boxes`] exactly. A
    /// bleed, trim or art change writes the page's own entry (they are not
    /// inheritable), keeps the base file's spelling when it already
    /// denotes the result, and on reset removes the entry so the box
    /// defaults to the crop box. All changes to one page land in one
    /// write. Cropping hides content; it removes nothing.
    ///
    /// Returns one [`PageBoxChange`] per edit, ordered by page, then crop
    /// before bleed, trim and art; a bleed/trim/art default is judged
    /// against the crop box this same call leaves.
    ///
    /// # Errors
    ///
    /// Raised before anything is committed:
    /// - [`EditError::PageBoxRepeated`] — two edits name the same box on the
    ///   same page.
    /// - [`EditError::CropBoxEmpty`] / [`EditError::PageBoxEmpty`] — a
    ///   rectangle with no area, a non-finite coordinate, or no overlap
    ///   with the media box.
    /// - [`EditError::PageOutOfRange`], [`EditError::NotADictionary`],
    ///   [`EditError::DocumentEncrypted`], and the certification gate.
    ///
    /// # Example
    ///
    /// ```ignore
    /// # use pdfcer_model::document::Document;
    /// # use pdfcer_core::edit::EditSession;
    /// # use pdfcer_pageops::page_box::{PageBox, PageBoxEdit};
    /// # use pdfcer_pageops::page_change::CropBoxEdit;
    /// # use pdfcer_core::pdfcer_model::page_tree::Rect;
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let bytes: Vec<u8> =
    ///     include_bytes!("../../../../fixtures/synthetic/hello.pdf").to_vec();
    /// let mut session = EditSession::new(Document::from_bytes(bytes)?);
    /// let trim = Rect::from_corners(18.0, 18.0, 100.0, 100.0);
    /// let changes = session.page_ops_mut().set_page_boxes(&[
    ///     PageBoxEdit::new(0, PageBox::Trim, CropBoxEdit::Set(trim)),
    /// ])?;
    /// assert_eq!(changes[0].after, trim);
    /// session.page_ops_mut().set_page_boxes(&[PageBoxEdit::new(0, PageBox::Trim, CropBoxEdit::Reset)])?;
    /// assert!(!session.history().is_modified(), "set then reset is net zero");
    /// # Ok(())
    /// # }
    /// ```
    pub fn set_page_boxes(
        &mut self,
        edits: &[PageBoxEdit],
    ) -> Result<Vec<PageBoxChange>, H::Error> {
        Ok(crate::verbs::set_page_boxes(self.session, edits)?)
    }
}
