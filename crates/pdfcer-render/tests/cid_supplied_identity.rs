//! A `CIDFontType2` the file does not embed, with no `ToUnicode` and the
//! `Adobe-Identity` ordering, draws its CIDs as glyph indices of a face
//! the shell supplied under its `/BaseFont` (ISO 32000-2 §9.7.4.2).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use pdfcer_model::document::Document;
use pdfcer_model::page_tree;
use pdfcer_render::{FontData, RenderOptions, render_page_with};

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

/// Dark pixels on a 100 x 100 page showing CID 1 (the face's `A`) at
/// 80 pt with a non-embedded Identity-H font named `Synth`.
fn ink(options: &RenderOptions, cid_to_gid: &str) -> usize {
    let bytes = build(&[
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Contents 4 0 R \
         /Resources << /Font << /F1 5 0 R >> >> >>",
        &stream("BT /F1 80 Tf 10 10 Td <0001> Tj ET"),
        "<< /Type /Font /Subtype /Type0 /BaseFont /Synth /Encoding /Identity-H \
         /DescendantFonts [6 0 R] >>",
        &format!(
            "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /Synth \
             /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> \
             /FontDescriptor 7 0 R /DW 1000 {cid_to_gid} >>"
        ),
        "<< /Type /FontDescriptor /FontName /Synth /Flags 32 /FontBBox [0 0 1000 1000] \
         /ItalicAngle 0 /Ascent 1000 /Descent 0 /CapHeight 700 /StemV 80 >>",
    ]);
    let doc = Document::from_bytes(bytes).expect("fixture parses");
    let p = page_tree::pages(&doc).expect("page tree").remove(0);
    let r = render_page_with(&doc, &p, 1.0, options).expect("render");
    r.pixmap
        .pixels()
        .iter()
        .filter(|px| px.demultiply().red() < 128)
        .count()
}

fn supplied() -> RenderOptions {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/synthetic/text/augment/face.ttf"
    );
    let mut options = RenderOptions::default();
    options
        .fonts
        .insert_named("Synth", FontData::new(std::fs::read(path).expect("face")));
    options
}

#[test]
fn a_supplied_face_draws_identity_cids_as_glyph_indices() {
    assert!(ink(&supplied(), "") > 200);
    assert!(ink(&supplied(), "/CIDToGIDMap /Identity") > 200);
}

#[test]
fn without_a_supplied_face_nothing_is_guessed() {
    assert_eq!(ink(&RenderOptions::default(), ""), 0);
}
