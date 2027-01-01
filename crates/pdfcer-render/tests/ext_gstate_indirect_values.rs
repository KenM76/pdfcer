//! Every ExtGState entry reads the same whether its VALUE is written in
//! place or behind an indirect reference (ISO 32000-1 §7.3.10: "any object
//! value may be a direct or an indirect reference; the semantics are
//! equivalent"; Table 58 / ISO 32000-2 §8.4.5 for the keys).
//!
//! Each case renders one page three ways: without the entry, with it
//! inline, and with its value as `9 0 R`. Inline must differ from absent
//! (the entry does something here) and indirect must equal inline.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use pdfcer_model::document::Document;
use pdfcer_model::page_tree;
use pdfcer_render::{RenderOptions, RenderedPage, render_page_with};

fn build(objects: &[(u32, String)]) -> Vec<u8> {
    let mut buf = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (num, body) in objects {
        offsets.push((*num, buf.len()));
        buf.extend_from_slice(format!("{num} 0 obj\n{body}\nendobj\n").as_bytes());
    }
    let xref_at = buf.len();
    let max = objects.iter().map(|(n, _)| *n).max().unwrap_or(0);
    buf.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", max + 1).as_bytes());
    for num in 1..=max {
        match offsets.iter().find(|(n, _)| *n == num) {
            Some((_, off)) => buf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes()),
            None => buf.extend_from_slice(b"0000000000 65535 f \n"),
        }
    }
    buf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n",
            max + 1
        )
        .as_bytes(),
    );
    buf
}

/// Strokes a dashable, joinable, cappable polyline, fills two overlapping
/// rectangles and shows one glyph, all after `/G gs` with `gs` = `entries`.
/// `extra` is added as object 9.
fn render(entries: &str, extra: Option<&str>) -> RenderedPage {
    let content = "6 w 0 0 1 RG /G gs 1 0 0 rg 10 10 50 50 re f 0 1 0 rg 35 35 50 50 re f \
                   15 90 m 50 110 l 85 90 l S 0 g BT 90 10 Td (A) Tj ET";
    let mut objects = vec![
        (1, "<< /Type /Catalog /Pages 2 0 R >>".to_owned()),
        (2, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned()),
        (
            3,
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 130 130] /Contents 4 0 R \
                 /Resources << /ExtGState << /G << {entries} >> >> >> >>"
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
    if let Some(body) = extra {
        objects.push((9, body.to_owned()));
    }
    let doc = Document::from_bytes(build(&objects)).expect("fixture parses");
    let page = page_tree::pages(&doc).expect("page tree").remove(0);
    render_page_with(&doc, &page, 1.0, &RenderOptions::default()).expect("render")
}

/// What a case is compared on: the pixels, and the counters of the entries
/// that change no pixel on an RGB page.
fn look(r: &RenderedPage) -> (Vec<u8>, [usize; 3]) {
    let d = &r.diagnostics;
    let counts = [
        d.overprint_requested,
        d.overprint_mode1_requested,
        d.rendering_intents_set,
    ];
    (r.pixmap.data().to_vec(), counts)
}

/// `base` is written in place in all three renders.
fn assert_equivalent(base: &str, key: &str, value: &str) {
    let absent = look(&render(base, None));
    let inline = look(&render(&format!("{base} /{key} {value}"), None));
    let indirect = look(&render(&format!("{base} /{key} 9 0 R"), Some(value)));
    assert_ne!(
        inline, absent,
        "/{key} {value} changes nothing on this page"
    );
    assert!(
        inline == indirect,
        "/{key} behind a reference renders differently from /{key} {value}"
    );
}

#[test]
fn every_graphics_state_value_may_be_indirect() {
    for (base, key, value) in [
        ("", "LW", "12"),
        ("", "LC", "2"),
        ("", "LJ", "1"),
        ("", "ML", "1"),
        ("", "D", "[[4 4] 0]"),
        ("", "ca", "0.5"),
        ("", "CA", "0.5"),
        ("", "BM", "/Multiply"),
        ("", "BM", "[/Multiply /Normal]"),
        ("", "Font", "[5 0 R 30]"),
        ("", "OP", "true"),
        ("", "op", "true"),
        ("/OP true", "OPM", "1"),
        ("", "RI", "/Saturation"),
    ] {
        assert_equivalent(base, key, value);
    }
}

/// A dash array's inner array and phase may be indirect too.
#[test]
fn a_dash_pattern_with_indirect_parts_is_applied() {
    let inline = look(&render("/D [[4 4] 0]", None));
    let indirect = look(&render("/D [9 0 R 0]", Some("[4 4]")));
    assert!(inline == indirect, "an indirect dash array is not applied");
}
