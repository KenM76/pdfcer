//! ISO 32000-1 §9.3.6: "only a value of 3 for text rendering mode shall have
//! any effect on text displayed in a Type 3 font". Every other mode paints
//! the glyph procedure as mode 0 does, and none adds to the clip.

use pdfcer_model::document::Document;
use pdfcer_model::page_tree;
use pdfcer_render::{RenderOptions, RenderedPage, render_page_with};

use crate::rgb_into_a_cmyk_group::build;

/// A page showing one Type 3 glyph (a filled 40 × 40 square at 10, 10) in
/// mode `tr`, then a green band across the whole page after `ET`.
fn page(tr: u8) -> RenderedPage {
    let content =
        format!("0 0 1 rg BT /T3 1 Tf {tr} Tr 10 10 Td (a) Tj ET 0 1 0 rg 0 80 100 10 re f");
    let contents = format!(
        "<< /Length {} >>\nstream\n{content}\nendstream",
        content.len() + 1
    );
    let glyph = "100 0 0 0 40 40 d1 0 0 40 40 re f";
    let proc_stream = format!(
        "<< /Length {} >>\nstream\n{glyph}\nendstream",
        glyph.len() + 1
    );
    let objects: Vec<(u32, &str)> = vec![
        (1, "<< /Type /Catalog /Pages 2 0 R >>"),
        (
            2,
            "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 100 100] >>",
        ),
        (
            3,
            "<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /T3 5 0 R >> >> >>",
        ),
        (4, &contents),
        (
            5,
            "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 40 40] /FontMatrix [1 0 0 1 0 0] \
             /CharProcs << /a 6 0 R >> /Encoding << /Type /Encoding /Differences [97 /a] >> \
             /FirstChar 97 /LastChar 97 /Widths [100] >>",
        ),
        (6, &proc_stream),
    ];
    let doc = Document::from_bytes(build(&objects)).unwrap();
    let p = page_tree::pages(&doc).unwrap().remove(0);
    render_page_with(&doc, &p, 1.0, &RenderOptions::default()).unwrap()
}

/// `(glyph pixel, band pixel)`: inside the square, and on the band far from it.
fn sample(r: &RenderedPage) -> ((u8, u8, u8), (u8, u8, u8)) {
    let px = |x, y| {
        let p = r.pixmap.pixel(x, y).unwrap();
        (p.red(), p.green(), p.blue())
    };
    (px(30, 70), px(90, 15))
}

#[test]
fn every_mode_but_3_paints_a_type3_glyph_and_none_clips() {
    let blue = (0, 0, 255);
    let green = (0, 255, 0);
    for tr in [0, 1, 2, 4, 5, 6, 7] {
        assert_eq!(sample(&page(tr)), (blue, green), "Tr {tr}");
    }
    assert_eq!(sample(&page(3)), ((255, 255, 255), green), "Tr 3");
}
