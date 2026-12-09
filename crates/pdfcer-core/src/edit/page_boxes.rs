//! Set or reset any of a page's four visible-region boxes — crop, bleed,
//! trim, art — with a rectangle per page, as one undoable command
//! (ISO 32000-2 §14.11.2, Table 30).

use super::PageOpsMut;
use super::{EditError, PageBoxChange, PageBoxEdit};

impl PageOpsMut<'_> {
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
    /// ```
    /// # use pdfcer_core::document::Document;
    /// # use pdfcer_core::edit::{CropBoxEdit, EditSession, PageBox, PageBoxEdit};
    /// # use pdfcer_core::page_tree::Rect;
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
    /// assert!(!session.is_modified(), "set then reset is net zero");
    /// # Ok(())
    /// # }
    /// ```
    pub fn set_page_boxes(
        &mut self,
        edits: &[PageBoxEdit],
    ) -> Result<Vec<PageBoxChange>, EditError> {
        Ok(pdfcer_pageops::verbs::set_page_boxes(self.session, edits)?)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)] // Tests fail loudly.
mod tests {
    use super::super::{CommandKind, CropBoxEdit, CropBoxEntry, EditSession, PageBox};
    use super::*;
    use crate::document::Document;
    use crate::page_tree::Rect;

    const PAGES: usize = 3;

    /// Three letter-size pages, the media box on the `Pages` node.
    fn session() -> EditSession {
        let page = "<< /Type /Page /Parent 2 0 R /Resources << >> >>";
        let pdf = crate::edit::tests::build(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 /MediaBox [0 0 612 792] >>",
                page,
                page,
                page,
            ],
            "",
        );
        EditSession::new(Document::from_bytes(pdf).unwrap())
    }

    fn rect(a: f64, b: f64, c: f64, d: f64) -> Rect {
        Rect::from_corners(a, b, c, d)
    }

    #[test]
    fn several_boxes_on_several_pages_are_one_undo_entry() {
        let mut s = session();
        let edits = [
            PageBoxEdit::new(
                2,
                PageBox::Trim,
                CropBoxEdit::Set(rect(9.0, 9.0, 603.0, 783.0)),
            ),
            PageBoxEdit::new(
                0,
                PageBox::Crop,
                CropBoxEdit::Set(rect(36.0, 36.0, 576.0, 756.0)),
            ),
            PageBoxEdit::new(
                0,
                PageBox::Art,
                CropBoxEdit::Set(rect(50.0, 50.0, 300.0, 300.0)),
            ),
        ];
        let changes = s.page_ops_mut().set_page_boxes(&edits).unwrap();
        let order: Vec<_> = changes.iter().map(|c| (c.page_index, c.target)).collect();
        assert_eq!(
            order,
            [(0, PageBox::Crop), (0, PageBox::Art), (2, PageBox::Trim)]
        );
        assert_eq!(s.undo_kind(), Some(CommandKind::SetPageBoxes { count: 2 }));
        assert_eq!(
            s.pages().unwrap()[0].crop_box,
            rect(36.0, 36.0, 576.0, 756.0)
        );
        s.undo().unwrap();
        assert!(!s.is_modified());
    }

    #[test]
    fn a_print_box_defaults_to_the_crop_this_call_leaves() {
        let mut s = session();
        let crop = rect(100.0, 100.0, 500.0, 700.0);
        let changes = s
            .page_ops_mut()
            .set_page_boxes(&[
                PageBoxEdit::new(1, PageBox::Bleed, CropBoxEdit::Reset),
                PageBoxEdit::new(1, PageBox::Crop, CropBoxEdit::Set(crop)),
            ])
            .unwrap();
        assert_eq!(changes[1].target, PageBox::Bleed);
        assert_eq!(changes[1].before, rect(0.0, 0.0, 612.0, 792.0));
        assert_eq!(changes[1].after, crop);
        assert_eq!(changes[1].entry, CropBoxEntry::Absent);
    }

    #[test]
    fn an_overhanging_trim_is_written_as_asked_and_reported() {
        let mut s = session();
        let wide = rect(-10.0, -10.0, 700.0, 800.0);
        let c = s
            .page_ops_mut()
            .set_page_boxes(&[PageBoxEdit::new(0, PageBox::Trim, CropBoxEdit::Set(wide))])
            .unwrap()[0];
        assert!(c.overhangs_media_box);
        assert_eq!(c.after, rect(0.0, 0.0, 612.0, 792.0));
        assert_eq!(c.entry, CropBoxEntry::ExplicitWritten);
    }

    #[test]
    fn refusals_commit_nothing() {
        let mut s = session();
        let ok = PageBoxEdit::new(0, PageBox::Art, CropBoxEdit::Set(rect(1.0, 1.0, 9.0, 9.0)));
        let off = PageBoxEdit::new(
            1,
            PageBox::Art,
            CropBoxEdit::Set(rect(900.0, 900.0, 950.0, 950.0)),
        );
        assert!(matches!(
            s.page_ops_mut().set_page_boxes(&[ok, off]),
            Err(EditError::PageBoxEmpty {
                page_index: 1,
                target: PageBox::Art
            })
        ));
        assert!(matches!(
            s.page_ops_mut().set_page_boxes(&[ok, ok]),
            Err(EditError::PageBoxRepeated {
                page_index: 0,
                target: PageBox::Art
            })
        ));
        let far = PageBoxEdit::new(PAGES, PageBox::Trim, CropBoxEdit::Reset);
        assert!(matches!(
            s.page_ops_mut().set_page_boxes(&[ok, far]),
            Err(EditError::PageOutOfRange { .. })
        ));
        assert!(!s.is_modified());
    }

    #[test]
    fn resetting_an_absent_print_box_writes_nothing() {
        let mut s = session();
        let c = s
            .page_ops_mut()
            .set_page_boxes(&[PageBoxEdit::new(0, PageBox::Trim, CropBoxEdit::Reset)])
            .unwrap();
        assert_eq!(c[0].entry, CropBoxEntry::Absent);
        assert!(!s.is_modified());
    }
}
