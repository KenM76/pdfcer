//! A symbolic Type 1 (CFF) font whose `/Differences` names a glyph draws
//! THAT glyph, not the one its built-in encoding has at the code
//! (ISO 32000-1 §9.6.6.2). The built-in-code-first rule of §9.6.6.4 is
//! for TrueType programs only.
//!
//! The font is built here: glyph `Glow` inks the lower half of the em,
//! `Ghigh` the upper half; the program's own encoding puts `Glow` at code
//! 65 and the PDF's `/Differences` puts `Ghigh` there.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use pdfcer_model::document::Document;
use pdfcer_model::page_tree;
use pdfcer_render::{RenderOptions, RenderedPage, render_page_with};

/// A CFF INDEX with 4-byte offsets (TN5176 §5).
fn index(items: &[Vec<u8>]) -> Vec<u8> {
    if items.is_empty() {
        return vec![0, 0];
    }
    let mut out = u16::try_from(items.len()).unwrap().to_be_bytes().to_vec();
    out.push(4);
    let mut at = 1u32;
    out.extend_from_slice(&at.to_be_bytes());
    for item in items {
        at += u32::try_from(item.len()).unwrap();
        out.extend_from_slice(&at.to_be_bytes());
    }
    for item in items {
        out.extend_from_slice(item);
    }
    out
}

fn int5(v: usize) -> Vec<u8> {
    let mut out = vec![29];
    out.extend_from_slice(&i32::try_from(v).unwrap().to_be_bytes());
    out
}

/// A Type 2 charstring operand as a 16-bit integer (TN5177 §3.2).
fn num(v: i16) -> Vec<u8> {
    let mut out = vec![28];
    out.extend_from_slice(&v.to_be_bytes());
    out
}

/// A 500 × 300 box whose lower-left corner is at (100, `y`).
fn box_glyph(y: i16) -> Vec<u8> {
    let mut cs = Vec::new();
    cs.extend(num(100));
    cs.extend(num(y));
    cs.push(21); // rmoveto
    cs.extend(num(500));
    cs.push(6); // hlineto
    cs.extend(num(300));
    cs.push(7); // vlineto
    cs.extend(num(-500));
    cs.push(6); // hlineto
    cs.push(14); // endchar
    cs
}

/// `.notdef`, `Glow` (SID 391), `Ghigh` (SID 392); built-in encoding
/// code 65 → `Glow`, code 66 → `Ghigh`.
pub(crate) fn cff() -> Vec<u8> {
    let header = [1u8, 0, 4, 1];
    let name = index(&[b"Boxes".to_vec()]);
    let strings = index(&[b"Glow".to_vec(), b"Ghigh".to_vec()]);
    let gsubrs = index(&[]);
    let charset = [0u8, 0x01, 0x87, 0x01, 0x88]; // format 0: SIDs 391, 392
    let encoding = [0u8, 2, 65, 66]; // format 0: two codes, for GIDs 1 and 2
    let charstrings = index(&[vec![14], box_glyph(100), box_glyph(600)]);
    let mut private = int5(600);
    private.push(20); // defaultWidthX

    let top_len = 6 + 6 + 6 + 11;
    let top_index_len = 2 + 1 + 8 + top_len;
    let charset_at = header.len() + name.len() + top_index_len + strings.len() + gsubrs.len();
    let encoding_at = charset_at + charset.len();
    let cs_at = encoding_at + encoding.len();
    let private_at = cs_at + charstrings.len();

    let mut top = int5(charset_at);
    top.push(15);
    top.extend(int5(encoding_at));
    top.push(16);
    top.extend(int5(cs_at));
    top.push(17);
    top.extend(int5(private.len()));
    top.extend(int5(private_at));
    top.push(18);
    assert_eq!(top.len(), top_len);

    let mut out = header.to_vec();
    out.extend(name);
    out.extend(index(&[top]));
    out.extend(strings);
    out.extend(gsubrs);
    out.extend(charset);
    out.extend(encoding);
    out.extend(charstrings);
    out.extend(private);
    out
}

pub(crate) fn build(objects: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut buf = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = Vec::new();
    for (num, body) in objects {
        offsets.push(buf.len());
        buf.extend_from_slice(format!("{num} 0 obj\n").as_bytes());
        buf.extend_from_slice(body);
        buf.extend_from_slice(b"\nendobj\n");
    }
    let xref_at = buf.len();
    buf.extend_from_slice(format!("xref\n0 {}\n", objects.len() + 1).as_bytes());
    buf.extend_from_slice(b"0000000000 65535 f \n");
    for off in offsets {
        buf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    buf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    buf
}

pub(crate) fn stream(dict: &str, data: &[u8]) -> Vec<u8> {
    let mut out = format!("<< {dict} /Length {} >>\nstream\n", data.len()).into_bytes();
    out.extend_from_slice(data);
    out.extend_from_slice(b"\nendstream");
    out
}

/// One glyph, code 65, at 100 pt on a 100 × 100 page. `encoding` is the
/// font dictionary's `/Encoding` entry, or empty for none.
fn page(encoding: &str) -> Vec<u8> {
    let font = format!(
        "<< /Type /Font /Subtype /Type1 /BaseFont /Boxes /FirstChar 65 /LastChar 65 \
         /Widths [600] /FontDescriptor 6 0 R {encoding} >>"
    );
    build(&[
        (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
        (2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec()),
        (
            3,
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Contents 4 0 R \
              /Resources << /Font << /F1 5 0 R >> >> >>"
                .to_vec(),
        ),
        (4, stream("", b"BT /F1 100 Tf 0 0 Td (A) Tj ET")),
        (5, font.into_bytes()),
        (
            6,
            b"<< /Type /FontDescriptor /FontName /Boxes /Flags 4 /FontBBox [0 0 1000 1000] \
              /ItalicAngle 0 /Ascent 900 /Descent 0 /CapHeight 900 /StemV 80 /FontFile3 7 0 R >>"
                .to_vec(),
        ),
        (7, stream("/Subtype /Type1C", &cff())),
    ])
}

pub(crate) fn render(bytes: Vec<u8>) -> RenderedPage {
    let doc = Document::from_bytes(bytes).expect("fixture parses");
    let p = page_tree::pages(&doc).expect("page tree").remove(0);
    render_page_with(&doc, &p, 1.0, &RenderOptions::default()).expect("render")
}

/// Dark pixels in rows `rows` (device rows; row 0 is the top of the page).
pub(crate) fn ink(r: &RenderedPage, rows: std::ops::Range<u32>) -> usize {
    let pm = &r.pixmap;
    rows.flat_map(|y| (0..pm.width()).map(move |x| (x, y)))
        .filter(|&(x, y)| pm.pixel(x, y).is_some_and(|p| p.demultiply().red() < 128))
        .count()
}

#[test]
fn differences_names_the_glyph_of_a_symbolic_type1_font() {
    let r = render(page(
        "/Encoding << /Type /Encoding /Differences [65 /Ghigh] >>",
    ));
    assert!(ink(&r, 15..35) > 500, "Ghigh inks the upper half");
    assert_eq!(
        ink(&r, 65..85),
        0,
        "Glow (the built-in code 65) must not draw"
    );
}

#[test]
fn without_an_encoding_entry_the_builtin_encoding_answers() {
    let r = render(page(""));
    assert!(ink(&r, 65..85) > 500, "Glow is the program's own code 65");
    assert_eq!(ink(&r, 15..35), 0);
}
