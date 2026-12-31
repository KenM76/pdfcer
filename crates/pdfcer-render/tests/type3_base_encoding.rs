//! A Type 3 `/Encoding` dictionary's explicit `/BaseEncoding` seeds the
//! code table before `/Differences` applies (ISO 32000-2 §9.6.6.1,
//! Table 114), so a font with an empty `/Differences` still reaches its
//! `CharProcs` by the base encoding's glyph names.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use pdfcer_model::document::Document;
use pdfcer_model::page_tree;
use pdfcer_render::{RenderOptions, render_page_with};

fn build(objects: &[&str]) -> Vec<u8> {
    let mut buf = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(buf.len());
        buf.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref_at = buf.len();
    let n = objects.len() + 1;
    buf.extend_from_slice(format!("xref\n0 {n}\n0000000000 65535 f \n").as_bytes());
    for off in offsets {
        buf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    buf.extend_from_slice(
        format!("trailer\n<< /Size {n} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n").as_bytes(),
    );
    buf
}

fn stream(content: &str) -> String {
    format!(
        "<< /Length {} >>\nstream\n{content}\nendstream",
        content.len()
    )
}

/// Dark pixels on a 50 x 50 page showing code 65 (`A` in WinAnsi) with a
/// Type 3 font whose only glyph procedure is `/A`, a filled square.
fn ink(encoding: &str) -> usize {
    let bytes = build(&[
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 50 50] /Contents 4 0 R \
         /Resources << /Font << /F1 5 0 R >> >> >>",
        &stream("BT /F1 1000 Tf 10 10 Td (A) Tj ET"),
        &format!(
            "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 30 30] \
             /FontMatrix [0.001 0 0 0.001 0 0] /CharProcs << /A 6 0 R >> \
             /Encoding {encoding} /FirstChar 65 /LastChar 65 /Widths [30] >>"
        ),
        &stream("30 0 0 0 30 30 d1 0 0 30 30 re f"),
    ]);
    let doc = Document::from_bytes(bytes).expect("fixture parses");
    let p = page_tree::pages(&doc).expect("page tree").remove(0);
    let r = render_page_with(&doc, &p, 1.0, &RenderOptions::default()).expect("render");
    r.pixmap
        .pixels()
        .iter()
        .filter(|px| px.demultiply().red() < 128)
        .count()
}

#[test]
fn an_explicit_base_encoding_names_the_glyph_procedures() {
    let n = ink("<< /Type /Encoding /BaseEncoding /WinAnsiEncoding /Differences [] >>");
    assert!(n > 800, "the /A square inks ({n} dark pixels)");
}

#[test]
fn differences_still_override_the_base_encoding() {
    let n = ink("<< /Type /Encoding /BaseEncoding /WinAnsiEncoding /Differences [65 /B] >>");
    assert_eq!(n, 0, "code 65 names /B, which has no procedure");
}
