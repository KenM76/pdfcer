//! Text knockout (ISO 32000-2 §9.3.8): with `/TK true`, the initial value,
//! overlapping translucent glyphs of one text object do not darken each
//! other; with `/TK false` each glyph composites over the one before.
//!
//! The glyph is a Type 3 square 30 units wide that advances 20, so two of
//! them overlap in x 30..40 (page units, scale 1).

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

/// Red channel at the overlap (x 35) and at a single glyph (x 25), on a
/// white page, for `content` run with `/G1` = `g1` and `/G2` = `g2`.
fn overlap_and_single(content: &str, g1: &str, g2: &str) -> (u8, u8) {
    let glyph = stream("30 0 0 0 30 30 d1 0 0 30 30 re f");
    let bytes = build(&[
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        &format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 80 50] /Contents 4 0 R \
             /Resources << /Font << /F1 5 0 R >> /ExtGState << /G1 {g1} /G2 {g2} >> >> >>"
        ),
        &stream(content),
        "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 30 30] \
         /FontMatrix [0.001 0 0 0.001 0 0] /CharProcs << /sq 6 0 R >> \
         /Encoding << /Type /Encoding /Differences [65 /sq] >> \
         /FirstChar 65 /LastChar 65 /Widths [20] >>",
        &glyph,
    ]);
    let doc = Document::from_bytes(bytes).expect("fixture parses");
    let p = page_tree::pages(&doc).expect("page tree").remove(0);
    let r = render_page_with(&doc, &p, 1.0, &RenderOptions::default()).expect("render");
    let red = |x| r.pixmap.pixel(x, 30).expect("in page").demultiply().red();
    (red(35), red(25))
}

const TWO_GLYPHS: &str = "/G1 gs 0 g BT /F1 1000 Tf 10 10 Td (AA) Tj ET";

#[test]
fn overlapping_translucent_glyphs_knock_out_by_default() {
    let (overlap, single) = overlap_and_single(TWO_GLYPHS, "<< /ca 0.5 >>", "<< >>");
    assert!((120..=135).contains(&single), "single glyph {single}");
    assert_eq!(
        overlap, single,
        "the later glyph must replace the earlier one"
    );
}

#[test]
fn tk_false_lets_overlapping_glyphs_darken_each_other() {
    let (overlap, single) = overlap_and_single(TWO_GLYPHS, "<< /ca 0.5 /TK false >>", "<< >>");
    assert!((120..=135).contains(&single), "single glyph {single}");
    assert!((58..=70).contains(&overlap), "overlap {overlap}");
}

/// The text object starts opaque and sets its alpha with a `gs` inside it;
/// the state persists into the object (§9.3.8), and so does the knockout.
#[test]
fn alpha_set_inside_the_text_object_still_knocks_out() {
    let content = "0 g BT /G2 gs /F1 1000 Tf 10 10 Td (AA) Tj ET";
    let (overlap, single) = overlap_and_single(content, "<< >>", "<< /ca 0.5 >>");
    assert!((120..=135).contains(&single), "single glyph {single}");
    assert_eq!(overlap, single);
}

/// Dark pixels of a Helvetica "1" drawn by `content` with `/G1` = `g1`.
fn helvetica_ink(content: &str, g1: &str) -> usize {
    helvetica_ink_on(content, g1, "")
}

/// [`helvetica_ink`] on a page whose dictionary also carries `page_extra`.
fn helvetica_ink_on(content: &str, g1: &str, page_extra: &str) -> usize {
    let bytes = build(&[
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        &format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 80 120] /Contents 4 0 R {page_extra} \
             /Resources << /Font << /F1 5 0 R >> /ExtGState << /G1 {g1} >> >> >>"
        ),
        &stream(content),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
    ]);
    let doc = Document::from_bytes(bytes).expect("fixture parses");
    let p = page_tree::pages(&doc).expect("page tree").remove(0);
    let r = render_page_with(&doc, &p, 1.0, &RenderOptions::default()).expect("render");
    r.pixmap
        .pixels()
        .iter()
        .filter(|px| px.demultiply().red() < 230)
        .count()
}

/// An overprinted glyph (ISO 32000-2 §11.7.4.3) reads its backdrop back, so
/// it cannot be given knockout semantics; set inside the text object, it
/// still lands, exactly as when the same state is set before `BT`.
#[test]
fn an_overprint_set_inside_the_text_object_still_paints() {
    let op = "<< /OPM 1 /op true >>";
    let inside = helvetica_ink("0 0 0 0.4 k BT /G1 gs /F1 100 Tf 10 20 Td (1) Tj ET", op);
    let before = helvetica_ink("0 0 0 0.4 k /G1 gs BT /F1 100 Tf 10 20 Td (1) Tj ET", op);
    assert!(before > 500, "control drew {before} px");
    assert_eq!(inside, before, "the overprinted glyph must still land");
}

/// The same on a page composited in `DeviceCMYK`, where the overprinted
/// glyph is written per colorant (Table 149): it is as much a part of the
/// text object's group as any other paint.
#[test]
fn an_overprint_inside_the_text_object_paints_on_a_cmyk_page() {
    let group = "/Group << /S /Transparency /CS /DeviceCMYK >>";
    for op in ["<< /OPM 1 /op true /OP true >>", "<< /op true >>"] {
        let ink = |content| helvetica_ink_on(content, op, group);
        let inside = ink("0 0 0 1 k BT /G1 gs /F1 100 Tf 10 20 Td (1) Tj ET");
        let before = ink("0 0 0 1 k /G1 gs BT /F1 100 Tf 10 20 Td (1) Tj ET");
        assert!(before > 500, "control drew {before} px under {op}");
        assert_eq!(inside, before, "the overprinted glyph must land under {op}");
    }
}
