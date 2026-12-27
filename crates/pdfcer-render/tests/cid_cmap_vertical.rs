//! Composite-font encodings and vertical writing, each pinned by where a
//! glyph's ink lands on a synthetic page.
//!
//! - An embedded CMap's codespace and `cidrange` map a code to its CID
//!   (ISO 32000-1 §9.7.6.2).
//! - `Identity-V` paints each glyph at origin 0 = current point − `v`, with
//!   the default `DW2 [880 −1000]` giving `v = (w0/2, 880)` (§9.2.4,
//!   §9.7.4.3), and advances down by `w1`.
//! - `/W2` overrides `DW2` per CID (§9.7.4.3).
//! - A `TJ` number moves the vertical coordinate in vertical writing (§9.4.3).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use pdfcer_model::document::Document;
use pdfcer_model::page_tree;

/// A synthetic TrueType whose glyphs are rectangles (`PROVENANCE.md`).
const DONOR: &[u8] = include_bytes!("../../../fixtures/synthetic/text/fallback-donor.ttf");
/// The donor's `Q`: a rectangle, so its ink box is the glyph's box.
const BOX_GID: u16 = 2;

fn build(objects: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut buf = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = Vec::new();
    for (num, body) in objects {
        offsets.push((*num, buf.len()));
        buf.extend_from_slice(format!("{num} 0 obj\n").as_bytes());
        buf.extend_from_slice(body);
        buf.extend_from_slice(b"\nendobj\n");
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

fn stream(dict: &str, data: &[u8]) -> Vec<u8> {
    let mut out = format!("<< {dict} /Length {} >>\nstream\n", data.len()).into_bytes();
    out.extend_from_slice(data);
    out.extend_from_slice(b"\nendstream");
    out
}

/// Render a 400 x 400 pt page showing `content` with `/F1` a Type 0 font
/// over the donor, `encoding` its `/Encoding` value and `cidfont_extra`
/// added to the descendant. Returns the ink box `(x0, y0, x1, y1)` in PDF
/// user space (y up), or `None` for a blank page.
fn ink(
    encoding: &str,
    cidfont_extra: &str,
    extra: Vec<(u32, Vec<u8>)>,
    content: &str,
) -> Option<(u32, u32, u32, u32)> {
    let mut objects = vec![
        (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
        (2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 400 400] >>".to_vec()),
        (3, b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_vec()),
        (4, stream("", content.as_bytes())),
        (5, format!("<< /Type /Font /Subtype /Type0 /BaseFont /Box /Encoding {encoding} /DescendantFonts [6 0 R] >>").into_bytes()),
        (6, format!("<< /Type /Font /Subtype /CIDFontType2 /BaseFont /Box /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor 7 0 R /DW 1000 /CIDToGIDMap 9 0 R {cidfont_extra} >>").into_bytes()),
        (7, b"<< /Type /FontDescriptor /FontName /Box /Flags 4 /FontBBox [0 0 1000 1000] /ItalicAngle 0 /Ascent 1000 /Descent 0 /CapHeight 1000 /StemV 80 /FontFile2 8 0 R >>".to_vec()),
        (8, stream("", DONOR)),
        // CID 1 -> the box glyph; everything else -> GID 0.
        (9, stream("", &[0, 0, (BOX_GID >> 8) as u8, BOX_GID as u8])),
    ];
    objects.extend(extra);
    let doc = Document::from_bytes(build(&objects)).expect("parses");
    let pages = page_tree::pages(&doc).expect("page tree");
    let page = pdfcer_render::render_page(&doc, &pages[0], 1.0).expect("renders");
    assert_eq!(
        page.diagnostics.fonts_unsupported, 0,
        "{:?}",
        page.diagnostics.fonts_unsupported_by_reason
    );
    let (w, h) = (page.pixmap.width(), page.pixmap.height());
    let mut bbox: Option<(u32, u32, u32, u32)> = None;
    for y in 0..h {
        for x in 0..w {
            let px = page.pixmap.pixel(x, y).expect("pixel");
            if px.red() < 128 {
                let (ux, uy) = (x, h - 1 - y);
                bbox = Some(bbox.map_or((ux, uy, ux, uy), |(a, b, c, d)| {
                    (a.min(ux), b.min(uy), c.max(ux), d.max(uy))
                }));
            }
        }
    }
    bbox
}

const CMAP: &[u8] = b"/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n\
/CMapName /Mixed def\n2 begincodespacerange\n<00> <7F>\n<8000> <FFFF>\nendcodespacerange\n\
1 begincidrange\n<8123> <8123> 1\nendcidrange\nendcmap\nend\nend\n";

fn shifted(b: (u32, u32, u32, u32), dx: i64, dy: i64) -> (u32, u32, u32, u32) {
    let m = |v: u32, d: i64| u32::try_from(i64::from(v) + d).unwrap();
    (m(b.0, dx), m(b.1, dy), m(b.2, dx), m(b.3, dy))
}

fn one_glyph(encoding: &str, extra: &str) -> (u32, u32, u32, u32) {
    ink(
        encoding,
        extra,
        vec![],
        "BT /F1 100 Tf 100 200 Td <0001> Tj ET",
    )
    .expect("ink")
}

#[test]
fn identity_v_paints_at_origin_zero_under_default_dw2() {
    let h = one_glyph("/Identity-H", "");
    // v = (w0/2, 880) = (500, 880) glyph units at 100 pt.
    assert_eq!(one_glyph("/Identity-V", ""), shifted(h, -50, -88));
}

#[test]
fn identity_v_advances_down_by_w1() {
    let one = one_glyph("/Identity-V", "");
    let two = ink(
        "/Identity-V",
        "",
        vec![],
        "BT /F1 100 Tf 100 200 Td <00010001> Tj ET",
    )
    .unwrap();
    assert_eq!(two, (one.0, one.1 - 100, one.2, one.3));
}

#[test]
fn w2_overrides_dw2_per_cid() {
    let h = one_glyph("/Identity-H", "");
    let w2 = "/W2 [1 [-500 0 600]]";
    assert_eq!(one_glyph("/Identity-V", w2), shifted(h, 0, -60));
    let two = ink(
        "/Identity-V",
        w2,
        vec![],
        "BT /F1 100 Tf 100 200 Td <00010001> Tj ET",
    )
    .unwrap();
    let one = one_glyph("/Identity-V", w2);
    assert_eq!(two, (one.0, one.1 - 50, one.2, one.3));
}

#[test]
fn a_tj_number_moves_the_vertical_coordinate() {
    let one = one_glyph("/Identity-V", "");
    // After the first glyph y is 200 − 100; −3000 is subtracted: up 300.
    let up = ink(
        "/Identity-V",
        "",
        vec![],
        "BT /F1 100 Tf 100 200 Td [<0001> -3000 <0001>] TJ ET",
    )
    .unwrap();
    assert_eq!(up, (one.0, one.1, one.2, one.3 + 200));
    // And a TJ number never moves a vertical line sideways.
    let down = ink(
        "/Identity-V",
        "",
        vec![],
        "BT /F1 100 Tf 100 300 Td [<0001> 1000 <0001>] TJ ET",
    )
    .unwrap();
    assert_eq!((down.0, down.2), (one.0, one.2));
}

#[test]
fn an_embedded_cmap_maps_mixed_width_codes() {
    let h = one_glyph("/Identity-H", "");
    let cmap = || vec![(10, stream("/Type /CMap /CMapName /Mixed", CMAP))];
    let got = ink(
        "10 0 R",
        "",
        cmap(),
        "BT /F1 100 Tf 100 200 Td <8123> Tj ET",
    )
    .unwrap();
    assert_eq!(got, h);
    // 0x41 is a 1-byte code (no mapping: CID 0, advance DW) and the box
    // follows it; byte-pair or Identity-H readings would differ.
    let after = ink(
        "10 0 R",
        "",
        cmap(),
        "BT /F1 100 Tf 100 200 Td <418123> Tj ET",
    )
    .unwrap();
    assert_eq!(after.2, h.2 + 100);
}

#[test]
fn an_embedded_cmap_selects_vertical_writing() {
    let h = one_glyph("/Identity-H", "");
    let mut file = CMAP.to_vec();
    file.splice(0..0, b"/WMode 1 def\n".iter().copied());
    let own = vec![(10, stream("/Type /CMap /CMapName /Mixed", &file))];
    let v = ink("10 0 R", "", own, "BT /F1 100 Tf 100 200 Td <8123> Tj ET").unwrap();
    assert_eq!(v, shifted(h, -50, -88));
    // Table 120: the stream dictionary's WMode wins over the file's.
    let dict = vec![(10, stream("/Type /CMap /CMapName /Mixed /WMode 0", &file))];
    assert_eq!(
        ink("10 0 R", "", dict, "BT /F1 100 Tf 100 200 Td <8123> Tj ET").unwrap(),
        h
    );
}

#[test]
fn a_usecmap_base_supplies_the_unstated_mappings() {
    let h = one_glyph("/Identity-H", "");
    let derived = b"/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n\
/Identity-H usecmap\n1 begincidchar\n<0005> 1\nendcidchar\nendcmap\nend\nend\n";
    let own = || vec![(10, stream("/Type /CMap /UseCMap /Identity-H", derived))];
    assert_eq!(
        ink("10 0 R", "", own(), "BT /F1 100 Tf 100 200 Td <0005> Tj ET").unwrap(),
        h
    );
    assert_eq!(
        ink("10 0 R", "", own(), "BT /F1 100 Tf 100 200 Td <0001> Tj ET").unwrap(),
        h
    );
}
