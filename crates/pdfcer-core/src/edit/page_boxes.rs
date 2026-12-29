//! Tests of `PageOpsMut::set_page_boxes` over `EditSession`; the verb lives in
//! `pdfcer_pageops::verbs::page_handle`.

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)] // Tests fail loudly.
mod tests {
    use super::super::{CommandKind, EditSession};
    use super::super::{EditError, PageBoxEdit};
    use pdfcer_model::document::Document;
    use pdfcer_model::page_tree::Rect;
    use pdfcer_pageops::page_box::PageBox;
    use pdfcer_pageops::page_change::{CropBoxEdit, CropBoxEntry};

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
        assert_eq!(
            s.revision().undo_kind(),
            Some(CommandKind::SetPageBoxes { count: 2 })
        );
        assert_eq!(
            s.pages().unwrap()[0].crop_box,
            rect(36.0, 36.0, 576.0, 756.0)
        );
        s.history_mut().undo().unwrap();
        assert!(!s.history().is_modified());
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
        assert!(!s.history().is_modified());
    }

    #[test]
    fn resetting_an_absent_print_box_writes_nothing() {
        let mut s = session();
        let c = s
            .page_ops_mut()
            .set_page_boxes(&[PageBoxEdit::new(0, PageBox::Trim, CropBoxEdit::Reset)])
            .unwrap();
        assert_eq!(c[0].entry, CropBoxEntry::Absent);
        assert!(!s.history().is_modified());
    }
}
