//! `recycle_page_image` hands a finished page's memory to the next render.
//! The reused storage holds the previous page's pixels, so a render that
//! failed to clear it would show them through every unpainted area.

use pdfcer_model::document::Document;
use pdfcer_model::page_tree;
use pdfcer_model::view::DocumentView;
use pdfcer_render::{RenderOptions, recycle_page_image, render_page_with_view};

const FIXTURES: [&str; 2] = [
    "../../fixtures/synthetic/vector/edit.pdf",
    "../../fixtures/synthetic/text/composite-editable.pdf",
];

/// Every fixture's first page at each scale, in a fixed order.
fn render_all(recycle: bool) -> Vec<(u32, u32, Vec<u8>)> {
    let mut out = Vec::new();
    for path in FIXTURES {
        let doc = Document::from_bytes(std::fs::read(path).expect("fixture readable"))
            .expect("fixture parses");
        let view = DocumentView::new(&doc, doc.bytes(), doc.version());
        let pages = page_tree::pages(&doc).expect("page tree walks");
        // Smaller, larger, then smaller again: storage is reused both at
        // its own size and for an image that fills only part of it.
        for scale in [1.0, 2.0, 0.5, 1.0] {
            let page = render_page_with_view(&view, &pages[0], scale, &RenderOptions::default())
                .expect("page renders");
            out.push((
                page.pixmap.width(),
                page.pixmap.height(),
                page.pixmap.data().to_vec(),
            ));
            if recycle {
                recycle_page_image(page.pixmap);
            }
        }
    }
    out
}

#[test]
fn renders_into_recycled_storage_match_renders_into_new_storage() {
    // Each test runs on its own thread, so the first pass leaves no spare.
    let fresh = render_all(false);
    let reused = render_all(true);
    assert_eq!(fresh.len(), reused.len());
    for (i, (a, b)) in fresh.iter().zip(&reused).enumerate() {
        assert!(a == b, "render {i} differs when its storage is recycled");
    }
}
