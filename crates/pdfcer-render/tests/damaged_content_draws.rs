//! Damaged content draws what precedes the damage, and says so (Pass 970.0):
//! a truncated or unterminated Flate stream on a page or a form, a syntax
//! error part-way through, an operator keyword inside an array operand, and
//! text operators outside `BT`…`ET`. Every fixture is built here.

use std::io::Write as _;

use pdfcer_model::document::Document;
use pdfcer_model::filters::flate;
use pdfcer_model::page_tree;
use pdfcer_render::RenderedPage;

const SIDE: u32 = 300;

/// A one-page PDF: `/Contents` is object 4 (`page`), Helvetica is `/F1` and
/// `form`, when given, is `/X1`. Each stream is `(extra dict, bytes)`.
fn pdf(page: (&str, &[u8]), form: Option<(&str, &[u8])>) -> Vec<u8> {
    let mut objects: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {SIDE} {SIDE}] /Contents 4 0 R \
             /Resources << /Font << /F1 5 0 R >> /XObject << /X1 6 0 R >> >> >>"
        )
        .into_bytes(),
        stream(page.0, page.1),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
    ];
    if let Some((dict, data)) = form {
        let dict = format!("/Type /XObject /Subtype /Form /BBox [0 0 {SIDE} {SIDE}] {dict}");
        objects.push(stream(&dict, data));
    }
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    let n = objects.len() + 1;
    out.extend_from_slice(format!("xref\n0 {n}\n0000000000 65535 f \n").as_bytes());
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!("trailer\n<< /Size {n} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
    );
    out
}

fn stream(dict: &str, data: &[u8]) -> Vec<u8> {
    let mut s = format!("<< {dict} /Length {} >>\nstream\n", data.len()).into_bytes();
    s.extend_from_slice(data);
    s.extend_from_slice(b"\nendstream");
    s
}

const FLATE: &str = "/Filter /FlateDecode";

/// Red at the bottom left, then varied filler, then blue at the top right.
fn red_then_blue() -> Vec<u8> {
    let mut c = b"1 0 0 rg 0 0 100 100 re f\n".to_vec();
    for i in 0..4000u32 {
        c.extend_from_slice(format!("{} {} 1 1 re n\n", i % 97, i * 7 % 89).as_bytes());
    }
    c.extend_from_slice(b"0 0 1 rg 200 200 100 100 re f\n");
    c
}

fn render(bytes: Vec<u8>) -> RenderedPage {
    let doc = Document::from_bytes(bytes).expect("synthetic file parses");
    let pages = page_tree::pages(&doc).expect("page tree");
    pdfcer_render::render_page(&doc, &pages[0], 1.0).expect("renders")
}

fn rgb_at(p: &RenderedPage, x: u32, y_up: u32) -> (u8, u8, u8) {
    let px = p.pixmap.pixel(x, SIDE - 1 - y_up).expect("on the page");
    (px.red(), px.green(), px.blue())
}

fn noted(p: &RenderedPage, needle: &str) -> bool {
    p.diagnostics.sample_ops.iter().any(|n| n.contains(needle))
}

fn ink(p: &RenderedPage) -> usize {
    (0..SIDE)
        .flat_map(|y| (0..SIDE).map(move |x| (x, y)))
        .filter(|&(x, y)| p.pixmap.pixel(x, y).is_some_and(|px| px.red() < 128))
        .count()
}

#[test]
fn a_truncated_flate_page_draws_its_prefix_and_says_so() {
    let enc = flate::encode(&red_then_blue());
    let cut = &enc[..enc.len() * 3 / 4];
    let p = render(pdf((FLATE, cut), None));
    assert_eq!(rgb_at(&p, 50, 50), (255, 0, 0));
    assert_eq!(rgb_at(&p, 250, 250), (255, 255, 255));
    assert!(
        noted(&p, "ContentDamaged"),
        "{:?}",
        p.diagnostics.sample_ops
    );
}

#[test]
fn a_syntax_error_ends_the_page_after_what_came_before() {
    let c = b"1 0 0 rg 0 0 100 100 re f { 0 0 1 rg 200 200 100 100 re f";
    let p = render(pdf(("", c), None));
    assert_eq!(rgb_at(&p, 50, 50), (255, 0, 0));
    assert_eq!(rgb_at(&p, 250, 250), (255, 255, 255));
    assert!(
        noted(&p, "ContentDamaged"),
        "{:?}",
        p.diagnostics.sample_ops
    );
}

#[test]
fn an_operator_inside_an_array_is_skipped_and_the_page_draws_on() {
    let c = b"[3 0 Tc 3] 0 d 1 0 0 rg 0 0 100 100 re f";
    let p = render(pdf(("", c), None));
    assert_eq!(rgb_at(&p, 50, 50), (255, 0, 0));
    assert!(
        noted(&p, "ArrayOperand(1 "),
        "{:?}",
        p.diagnostics.sample_ops
    );
}

#[test]
fn a_form_whose_flate_stream_never_ends_still_draws() {
    // Sync-flushed but never finished: the content is all there and the
    // zlib stream has no end. Real annotation appearances ship this shape.
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    z.write_all(b"0 1 0 rg 0 0 100 100 re f\n").unwrap();
    z.flush().unwrap();
    let unfinished = z.get_ref().clone();
    let p = render(pdf(("", b"/X1 Do"), Some((FLATE, &unfinished))));
    assert_eq!(rgb_at(&p, 50, 50), (0, 255, 0));
    assert!(
        noted(&p, "ContentDamaged"),
        "{:?}",
        p.diagnostics.sample_ops
    );
    assert!(!noted(&p, "undecodable"), "{:?}", p.diagnostics.sample_ops);
}

#[test]
fn text_outside_bt_draws_as_if_bt_preceded_it() {
    let within = render(pdf(("", b"BT /F1 40 Tf 20 120 Td (Hello) Tj ET"), None));
    let outside = render(pdf(("", b"/F1 40 Tf 20 120 Td (Hello) Tj"), None));
    assert!(ink(&within) > 0);
    assert_eq!(ink(&within), ink(&outside));
    assert!(
        noted(&outside, "text operator outside BT"),
        "{:?}",
        outside.diagnostics.sample_ops
    );
    assert!(!noted(&within, "outside BT"));
}

#[test]
fn a_bare_tj_array_with_a_matrix_draws() {
    let c = b"/F1 1 Tf 30 0 0 30 20 120 Tm [(He) -100 (llo)] TJ";
    let p = render(pdf(("", c), None));
    assert!(ink(&p) > 0, "{:?}", p.diagnostics.sample_ops);
}

#[test]
fn a_page_undecodable_from_its_first_byte_draws_blank_and_says_so() {
    // §7.4.4.1: the bytes are not a zlib stream at all (an encrypted
    // stream whose key cannot be derived reads this way). Other readers
    // draw an empty page; an error would show nothing either.
    let p = render(pdf((FLATE, b"\xb1Y\xfd_\xe5\x01\x10\x85 not zlib"), None));
    assert_eq!(ink(&p), 0);
    assert!(
        noted(&p, "ContentDamaged(nothing drawn"),
        "{:?}",
        p.diagnostics.sample_ops
    );
    assert!(p.diagnostics.tolerated > 0);
    // Nothing was left out by a work limit.
    assert_eq!(p.diagnostics.content_truncated, 0);
}
