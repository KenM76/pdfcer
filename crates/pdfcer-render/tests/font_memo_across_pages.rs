//! Embedded fonts kept across pages and documents on one thread: a warm
//! render must match a cold one, and a changed font program must never be
//! served from an earlier load.

use pdfcer_model::document::Document;
use pdfcer_model::page_tree;
use pdfcer_render::{GlyphRaster, RenderOptions, render_page_with_view};

const SANS: &[u8] = include_bytes!("../assets/fonts/FoxitSans.cff");
const SERIF: &[u8] = include_bytes!("../assets/fonts/FoxitSerif.cff");

/// Two pages showing text in one embedded bare-CFF font (`/FontFile3
/// /Subtype /Type1C`, ISO 32000-2 §9.9 Table 124) whose program is `cff`.
fn two_pages(cff: &[u8]) -> Vec<u8> {
    let text = |s: &str| format!("BT /F1 18 Tf 10 60 Td ({s}) Tj ET");
    let (one, two) = (text("Page one text"), text("Second page, same font"));
    let mut objects: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /MediaBox [0 0 240 100] \
          /Resources << /Font << /F1 7 0 R >> >> >>"
            .to_vec(),
        b"<< /Type /Page /Parent 2 0 R /Contents 5 0 R >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /Contents 6 0 R >>".to_vec(),
        stream(b"", one.as_bytes()),
        stream(b"", two.as_bytes()),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /ABCDEF+Embedded /FontDescriptor 8 0 R >>"
            .to_vec(),
        b"<< /Type /FontDescriptor /FontName /ABCDEF+Embedded /Flags 32 \
          /FontBBox [0 -200 1000 900] /ItalicAngle 0 /Ascent 900 /Descent -200 \
          /CapHeight 700 /StemV 80 /FontFile3 9 0 R >>"
            .to_vec(),
        stream(b"/Subtype /Type1C", cff),
    ];
    let mut buf = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter_mut().enumerate() {
        offsets.push(buf.len());
        buf.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        buf.append(body);
        buf.extend_from_slice(b"\nendobj\n");
    }
    let xref_at = buf.len();
    let n = offsets.len() + 1;
    buf.extend_from_slice(format!("xref\n0 {n}\n0000000000 65535 f\r\n").as_bytes());
    for off in &offsets {
        buf.extend_from_slice(format!("{off:010} 00000 n\r\n").as_bytes());
    }
    buf.extend_from_slice(
        format!("trailer\n<< /Size {n} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n").as_bytes(),
    );
    buf
}

fn stream(dict: &[u8], data: &[u8]) -> Vec<u8> {
    let mut s = b"<< ".to_vec();
    s.extend_from_slice(dict);
    s.extend_from_slice(format!(" /Length {} >>\nstream\n", data.len()).as_bytes());
    s.extend_from_slice(data);
    s.extend_from_slice(b"\nendstream");
    s
}

/// Page `index`'s pixels and the count of substituted glyphs.
fn render(pdf: &[u8], index: usize, mode: GlyphRaster) -> (Vec<u8>, usize) {
    let doc = Document::from_bytes(pdf.to_vec()).expect("parse");
    let page = page_tree::pages(&doc).expect("pages").remove(index);
    let options = RenderOptions::default().with_glyph_raster(mode);
    let out = render_page_with_view(&doc.view(), &page, 2.0, &options).expect("renders");
    (
        out.pixmap.data().to_vec(),
        out.diagnostics.glyphs_substituted,
    )
}

/// [`render`] on a fresh thread, whose caches are empty.
fn cold(pdf: &[u8], index: usize, mode: GlyphRaster) -> (Vec<u8>, usize) {
    let pdf = pdf.to_vec();
    std::thread::spawn(move || render(&pdf, index, mode))
        .join()
        .expect("cold render")
}

#[test]
fn a_page_after_its_neighbour_matches_a_cold_render() {
    let pdf = two_pages(SANS);
    for mode in [GlyphRaster::Exact, GlyphRaster::Fast] {
        let first = render(&pdf, 0, mode);
        assert_eq!(first.1, 0, "the embedded program draws the glyphs");
        let warm = render(&pdf, 1, mode);
        assert!(
            warm == cold(&pdf, 1, mode),
            "{mode:?}: warm page two differs"
        );
    }
}

#[test]
fn a_changed_font_program_is_never_served_from_the_earlier_load() {
    // Padded to one length so only the program bytes differ, as in an edit
    // that rewrites the stream in place.
    let pad = |cff: &[u8]| {
        let mut v = cff.to_vec();
        v.resize(SANS.len().max(SERIF.len()), 0);
        v
    };
    let (sans, serif) = (two_pages(&pad(SANS)), two_pages(&pad(SERIF)));
    for mode in [GlyphRaster::Exact, GlyphRaster::Fast] {
        let before = render(&sans, 1, mode);
        let after = render(&serif, 1, mode);
        assert!(
            before.0 != after.0,
            "the fixtures must differ to test anything"
        );
        assert!(
            after == cold(&serif, 1, mode),
            "{mode:?}: the old program leaked"
        );
        assert!(
            render(&sans, 1, mode) == before,
            "{mode:?}: the first font came back wrong"
        );
    }
}
