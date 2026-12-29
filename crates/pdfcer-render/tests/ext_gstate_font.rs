//! # `gs` with an ExtGState `/Font` entry selects the font, like `Tf`
//!
//! ISO 32000-2 §8.4.5, Table 57: `/Font` is `[font size]`, where `font` is
//! an indirect reference to a font dictionary and `size` is in text space
//! units; the pair has the same meaning as the operands of `Tf`. A page
//! that sets its font only that way must draw exactly what the same page
//! drawn with `Tf` draws.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use pdfcer_model::document::Document;
use pdfcer_model::page_tree;
use pdfcer_render::{RenderOptions, RenderedPage, render_page_with};

/// An offset-consistent classic PDF from `(number, body)` pairs.
fn build_pdf(objects: &[(u32, String)]) -> Vec<u8> {
    let mut buf = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (num, body) in objects {
        offsets.push((*num, buf.len()));
        buf.extend_from_slice(format!("{num} 0 obj\n{body}\nendobj\n").as_bytes());
    }
    let xref_at = buf.len();
    let size = objects.iter().map(|(n, _)| *n).max().unwrap_or(0) + 1;
    buf.extend_from_slice(format!("xref\n0 {size}\n0000000000 65535 f \n").as_bytes());
    for num in 1..size {
        let entry = match offsets.iter().find(|(n, _)| *n == num) {
            Some((_, off)) => format!("{off:010} 00000 n \n"),
            None => "0000000000 65535 f \n".to_owned(),
        };
        buf.extend_from_slice(entry.as_bytes());
    }
    buf.extend_from_slice(
        format!("trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n")
            .as_bytes(),
    );
    buf
}

/// One page drawing `content`, with Helvetica as object 5 (resource `/F1`)
/// and `gs_body` as the ExtGState `/GS0`.
fn render(content: &str, gs_body: &str) -> RenderedPage {
    let objects = vec![
        (1, "<< /Type /Catalog /Pages 2 0 R >>".to_owned()),
        (
            2,
            "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 100 100] >>".to_owned(),
        ),
        (
            3,
            format!(
                "<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources \
                 << /Font << /F1 5 0 R >> /ExtGState << /GS0 {gs_body} >> >> >>"
            ),
        ),
        (
            4,
            format!(
                "<< /Length {} >>\nstream\n{content}\nendstream",
                content.len()
            ),
        ),
        (
            5,
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        ),
    ];
    let doc = Document::from_bytes(build_pdf(&objects)).expect("fixture parses");
    let page = page_tree::pages(&doc).expect("page tree").remove(0);
    render_page_with(&doc, &page, 1.0, &RenderOptions::default()).expect("render")
}

fn ink(page: &RenderedPage) -> usize {
    let p = &page.pixmap;
    (0..p.height())
        .flat_map(|y| (0..p.width()).map(move |x| (x, y)))
        .filter(|&(x, y)| p.pixel(x, y).is_some_and(|px| px.demultiply().red() < 128))
        .count()
}

#[test]
fn a_gs_font_draws_exactly_what_the_same_tf_draws() {
    let via_gs = render("/GS0 gs BT 10 40 Td (H) Tj ET", "<< /Font [5 0 R 40] >>");
    let via_tf = render("BT /F1 40 Tf 10 40 Td (H) Tj ET", "<< >>");
    assert!(ink(&via_tf) > 100, "control: Tf draws a 40-unit H");
    assert_eq!(ink(&via_gs), ink(&via_tf), "gs /Font must equal Tf");
}

#[test]
fn the_size_in_the_gs_font_entry_is_honoured() {
    let small = render("/GS0 gs BT 10 40 Td (H) Tj ET", "<< /Font [5 0 R 10] >>");
    let large = render("/GS0 gs BT 10 40 Td (H) Tj ET", "<< /Font [5 0 R 40] >>");
    assert!(ink(&small) > 0, "a 10-unit H still draws");
    assert!(ink(&large) > ink(&small) * 4, "size 40 must be far larger");
}

#[test]
fn a_malformed_gs_font_is_tolerated_and_noted() {
    let page = render("/GS0 gs BT 10 40 Td (H) Tj ET", "<< /Font [/F1 40] >>");
    assert_eq!(ink(&page), 0, "no font was selected, so nothing draws");
    assert!(
        page.diagnostics
            .sample_ops
            .iter()
            .any(|s| s.contains("gs(malformed /Font)")),
        "{:?}",
        page.diagnostics.sample_ops
    );
}
