//! ISO 32000-1 §11.3.3 and §11.7.4.3: an overprinting paint that half
//! covers a pixel lands as much ink there as the same paint without
//! overprint.

use pdfcer_model::document::Document;
use pdfcer_model::page_tree;
use pdfcer_render::{RenderOptions, render_page_with};

use crate::rgb_into_a_cmyk_group::build;

/// Pixel (10, 40) of a black strip half a pixel wide under `gs`.
fn strip(gs: &str) -> (u8, u8, u8) {
    let content = "/G gs 0 0 0 1 k 10 10 0.5 60 re f\n";
    let page = format!(
        "<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /ExtGState << /G << {gs} >> >> >> >>"
    );
    let contents = format!(
        "<< /Length {} >>\nstream\n{content}endstream",
        content.len()
    );
    let objects: Vec<(u32, &str)> = vec![
        (1, "<< /Type /Catalog /Pages 2 0 R >>"),
        (
            2,
            "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 100 80] >>",
        ),
        (3, &page),
        (4, &contents),
    ];
    let doc = Document::from_bytes(build(&objects)).unwrap();
    let p = page_tree::pages(&doc).unwrap().remove(0);
    let r = render_page_with(&doc, &p, 1.0, &RenderOptions::default()).unwrap();
    let px = r.pixmap.pixel(10, 40).unwrap();
    (px.red(), px.green(), px.blue())
}

const ON: &str = "/OP true /op true /OPM 1";
const OFF: &str = "/OP false /op false";

#[test]
fn a_half_covered_overprint_over_paper_lands_half_its_ink() {
    let (on, off) = (strip(ON), strip(OFF));
    assert!(off.0 < 170, "the strip paints: {off:?}");
    let near = |a: u8, b: u8| a.abs_diff(b) <= 2;
    assert!(
        near(on.0, off.0) && near(on.1, off.1) && near(on.2, off.2),
        "{on:?} vs {off:?}"
    );
}
