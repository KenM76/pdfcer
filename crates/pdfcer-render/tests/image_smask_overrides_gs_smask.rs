//! An image's own `/SMask` overrides the soft mask in the graphics state
//! (ISO 32000-1 §11.6.5.3, Table 89): the image shows where its own mask
//! says, even where the `gs` mask is zero. Other marks keep the `gs` mask.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use pdfcer_model::document::Document;
use pdfcer_model::page_tree;
use pdfcer_render::{PageBackdrop, RenderOptions, RenderedPage, render_page_with};

use crate::rgb_into_a_cmyk_group::build;

/// A `gs` luminosity mask whose group paints nothing (value 0 everywhere),
/// then a red 1x1 image over the left half and a blue fill over the right.
/// `smask` is the image dictionary's `/SMask` entry, or empty.
fn page(smask: &str) -> Vec<u8> {
    let content = "/S gs q 50 0 0 80 0 0 cm /Im Do Q 0 0 1 rg 50 0 50 80 re f\n";
    let pages = "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 100 80] /Resources << \
        /ExtGState << /S << /SMask << /S /Luminosity /G 5 0 R >> >> >> /XObject << /Im 6 0 R >> >> >>";
    let contents = format!(
        "<< /Length {} >>\nstream\n{content}endstream",
        content.len()
    );
    let group = "<< /Type /XObject /Subtype /Form /BBox [0 0 100 80] \
        /Group << /S /Transparency /CS /DeviceRGB >> /Length 4 >>\nstream\nq Q\nendstream";
    let image = format!(
        "<< /Type /XObject /Subtype /Image /Width 1 /Height 1 /BitsPerComponent 8 \
         /ColorSpace /DeviceRGB {smask} /Length 3 >>\nstream\n\u{7f}\0\0endstream"
    );
    let alpha = "<< /Type /XObject /Subtype /Image /Width 1 /Height 1 /BitsPerComponent 8 \
        /ColorSpace /DeviceGray /Length 1 >>\nstream\n\u{7f}endstream";
    build(&[
        (1, "<< /Type /Catalog /Pages 2 0 R >>"),
        (2, pages),
        (3, "<< /Type /Page /Parent 2 0 R /Contents 4 0 R >>"),
        (4, &contents),
        (5, group),
        (6, &image),
        (7, alpha),
    ])
}

fn render(bytes: Vec<u8>) -> RenderedPage {
    let doc = Document::from_bytes(bytes).unwrap();
    let p = page_tree::pages(&doc).unwrap().remove(0);
    let options = RenderOptions::default().with_backdrop(PageBackdrop::Transparent);
    render_page_with(&doc, &p, 1.0, &options).unwrap()
}

fn alphas(r: &RenderedPage) -> (u8, u8) {
    let image = r.pixmap.pixel(25, 40).unwrap().alpha();
    let fill = r.pixmap.pixel(75, 40).unwrap().alpha();
    (image, fill)
}

#[test]
fn an_image_with_its_own_soft_mask_ignores_the_graphics_state_mask() {
    let (image, fill) = alphas(&render(page("/SMask 7 0 R")));
    assert!((120..=135).contains(&image), "image alpha {image}");
    assert_eq!(fill, 0, "the fill stays under the gs mask");
}

#[test]
fn an_image_without_a_soft_mask_stays_under_the_graphics_state_mask() {
    assert_eq!(alphas(&render(page(""))), (0, 0));
}
