//! The `PageOpsMut` doc examples, run against `EditSession` here because
//! `pdfcer-pageops` cannot depend on `pdfcer-core`.

mod set_media_box {
    use pdfcer_core::edit::EditSession;
    use pdfcer_model::document::Document;
    use pdfcer_model::paper::{Orientation, PaperSize};
    use pdfcer_pageops::page_change::MediaBoxEntry;
    #[test]
    fn set_media_box_example() -> Result<(), Box<dyn std::error::Error>> {
        let bytes: Vec<u8> = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/synthetic/hello.pdf"
        ))
        .to_vec();
        let mut session = EditSession::new(Document::from_bytes(bytes)?);
        let was = session.pages()?[0].media_box;

        // A1 landscape — a drawing sheet.
        let sheet = PaperSize::A1.rect_with(Orientation::Landscape);
        let change = session.page_ops_mut().set_media_box(0, sheet)?;

        assert_eq!(change.entry, MediaBoxEntry::ExplicitWritten);
        assert_eq!(session.pages()?[0].media_box, sheet);
        // Growing the sheet loses nothing, and there is no /CropBox to
        // strand, so there is nothing to disclose.
        assert!(!change.lost_area);
        assert_eq!(change.crop_box_outside, None);

        // Back to the original size writes nothing at all: §11.1's
        // net-zero rule, reached without undo.
        session.page_ops_mut().set_media_box(0, was)?;
        assert!(!session.history().is_modified());
        Ok(())
    }
}

mod set_crop_boxes {
    use pdfcer_core::edit::EditSession;
    use pdfcer_model::document::Document;
    use pdfcer_model::page_tree::Rect;
    use pdfcer_pageops::page_change::{CropBoxEdit, CropBoxEntry};
    #[test]
    fn set_crop_boxes_example() -> Result<(), Box<dyn std::error::Error>> {
        let bytes: Vec<u8> = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/synthetic/hello.pdf"
        ))
        .to_vec();
        let mut session = EditSession::new(Document::from_bytes(bytes)?);
        let window = Rect::from_corners(10.0, 10.0, 100.0, 100.0);
        let changes = session
            .page_ops_mut()
            .set_crop_boxes(&[0], CropBoxEdit::Set(window))?;
        assert_eq!(changes[0].after, window);
        assert_eq!(changes[0].entry, CropBoxEntry::ExplicitWritten);
        assert_eq!(session.pages()?[0].crop_box, window);
        session
            .page_ops_mut()
            .set_crop_boxes(&[0], CropBoxEdit::Reset)?;
        assert!(
            !session.history().is_modified(),
            "set then reset is net zero"
        );
        Ok(())
    }
}

mod insert_pages_with_options {
    use pdfcer_core::edit::EditSession;
    use pdfcer_model::document::Document;
    use pdfcer_pageops::{InsertOptions, InsertPosition, InsertedOutline};
    // Compile-only: it opens files the fixtures do not ship.
    #[allow(dead_code)]
    fn insert_pages_with_options_example() -> Result<(), Box<dyn std::error::Error>> {
        let src = Document::load(std::path::Path::new("appendix.pdf"))?;
        let mut session = EditSession::new(Document::load(std::path::Path::new("report.pdf"))?);
        let opts = InsertOptions::default()
            .with_outline(InsertedOutline::UnderParent("Appendix".into()))
            .with_named_destinations(true);
        let out = session.page_ops_mut().insert_pages_with_options(
            &src.view(),
            &[0, 1],
            InsertPosition::End,
            &opts,
        )?;
        println!(
            "{} bookmarks, {} destinations",
            out.outline_items_carried, out.dests_carried
        );
        Ok(())
    }
}

mod set_page_boxes {
    use pdfcer_core::edit::EditSession;
    use pdfcer_model::document::Document;
    use pdfcer_model::page_tree::Rect;
    use pdfcer_pageops::page_box::{PageBox, PageBoxEdit};
    use pdfcer_pageops::page_change::CropBoxEdit;
    #[test]
    fn set_page_boxes_example() -> Result<(), Box<dyn std::error::Error>> {
        let bytes: Vec<u8> = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/synthetic/hello.pdf"
        ))
        .to_vec();
        let mut session = EditSession::new(Document::from_bytes(bytes)?);
        let trim = Rect::from_corners(18.0, 18.0, 100.0, 100.0);
        let changes = session.page_ops_mut().set_page_boxes(&[PageBoxEdit::new(
            0,
            PageBox::Trim,
            CropBoxEdit::Set(trim),
        )])?;
        assert_eq!(changes[0].after, trim);
        session.page_ops_mut().set_page_boxes(&[PageBoxEdit::new(
            0,
            PageBox::Trim,
            CropBoxEdit::Reset,
        )])?;
        assert!(
            !session.history().is_modified(),
            "set then reset is net zero"
        );
        Ok(())
    }
}

mod scale_pages {
    use pdfcer_core::edit::EditSession;
    use pdfcer_model::document::Document;
    use pdfcer_pageops::ScaleRequest;
    #[test]
    fn scale_pages_example() -> Result<(), Box<dyn std::error::Error>> {
        let bytes: Vec<u8> = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/synthetic/hello.pdf"
        ))
        .to_vec();
        let mut session = EditSession::new(Document::from_bytes(bytes)?);
        let was = session.pages()?[0].media_box;

        let half = ScaleRequest::new(was.width() / 2.0, was.height() / 2.0);
        let report = session.page_ops_mut().scale_pages(&[0], &half)?;

        assert_eq!(report.pages[0].placement.scale, 0.5);
        assert_eq!(session.pages()?[0].media_box.width(), was.width() / 2.0);
        session.history_mut().undo();
        assert!(!session.history().is_modified());
        Ok(())
    }
}

mod set_page_labels {
    use pdfcer_core::edit::EditSession;
    use pdfcer_pagemarks::page_labels::{LabelFormat, LabelStyle};
    #[test]
    fn set_page_labels_example() -> Result<(), Box<dyn std::error::Error>> {
        fn run(session: &mut EditSession) -> Result<(), pdfcer_core::edit::EditError> {
            // Front matter i–iv, then the body from 1.
            session.page_ops_mut().set_page_labels(
                0,
                3,
                &LabelFormat::new(LabelStyle::LowerRoman),
            )?;
            session
                .page_ops_mut()
                .set_page_labels(4, 4, &LabelFormat::new(LabelStyle::Decimal))?;
            Ok(())
        }
        let _ = run; // compile-only: the example needs a labelled document
        Ok(())
    }
}
