//! `GlyphRaster::Fast` against `GlyphRaster::Exact`: the default, the drift
//! bound on real text, and every paint the mask cache must leave to the
//! exact route.

use pdfcer_model::document::Document;
use pdfcer_model::page_tree::{self, Page};
use pdfcer_render::{GlyphRaster, RenderOptions, RenderedPage, render_page_with_view};

/// A one-page document drawing `content` with `/F1` (Helvetica), `/P1` (an
/// axial shading pattern), `/SM` (a luminosity soft mask), `/BM` (Multiply)
/// and `/K` (a knockout form showing text) in its resources. `group` is
/// spliced into the page dictionary.
pub(crate) fn page(content: &str, group: &str) -> (Document, Page) {
    let knock = "BT /F1 12 Tf 10 10 Td (knockout) Tj ET";
    let bodies = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Contents 4 0 R \
             /Resources << /Font << /F1 5 0 R >> /Pattern << /P1 6 0 R >> \
             /ExtGState << /SM << /SMask << /S /Luminosity /G 7 0 R >> >> \
             /BM << /BM /Multiply >> >> /XObject << /K 8 0 R >> >> {group} >>"
        ),
        stream("", content),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        "<< /PatternType 2 /Shading << /ShadingType 2 /ColorSpace /DeviceRGB \
         /Coords [0 0 300 0] /Function << /FunctionType 2 /Domain [0 1] \
         /C0 [1 0 0] /C1 [0 0 1] /N 1 >> >> >>"
            .to_owned(),
        stream(
            "/Type /XObject /Subtype /Form /BBox [0 0 300 200] \
             /Group << /S /Transparency /CS /DeviceGray >>",
            "0.6 g 0 0 300 200 re f",
        ),
        stream(
            "/Type /XObject /Subtype /Form /BBox [0 0 300 200] \
             /Resources << /Font << /F1 5 0 R >> >> \
             /Group << /S /Transparency /K true >>",
            knock,
        ),
    ];
    let mut buf = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in bodies.iter().enumerate() {
        offsets.push(buf.len());
        buf.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref_at = buf.len();
    let n = bodies.len() + 1;
    buf.extend_from_slice(format!("xref\n0 {n}\n0000000000 65535 f\r\n").as_bytes());
    for off in &offsets {
        buf.extend_from_slice(format!("{off:010} 00000 n\r\n").as_bytes());
    }
    buf.extend_from_slice(
        format!("trailer\n<< /Size {n} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n").as_bytes(),
    );
    let doc = Document::from_bytes(buf).expect("parse");
    let page = page_tree::pages(&doc).expect("pages").remove(0);
    (doc, page)
}

fn stream(dict: &str, data: &str) -> String {
    format!(
        "<< {dict} /Length {} >>\nstream\n{data}\nendstream",
        data.len()
    )
}

fn render(doc: &Document, page: &Page, scale: f32, mode: GlyphRaster) -> RenderedPage {
    let options = RenderOptions::default().with_glyph_raster(mode);
    render_page_with_view(&doc.view(), page, scale, &options).expect("renders")
}

/// Pixels whose bytes differ, and the largest channel difference.
fn drift(a: &RenderedPage, b: &RenderedPage) -> (usize, u8) {
    let (a, b) = (a.pixmap.data(), b.pixmap.data());
    assert_eq!(a.len(), b.len());
    let mut changed = 0;
    let mut worst = 0;
    for (p, q) in a.chunks(4).zip(b.chunks(4)) {
        if p != q {
            changed += 1;
        }
        for (x, y) in p.iter().zip(q) {
            worst = worst.max(x.abs_diff(*y));
        }
    }
    (changed, worst)
}

/// `content` renders the same in both modes and takes no glyph from the
/// mask cache.
fn falls_back(content: &str, group: &str, scale: f32) {
    let (doc, page) = page(content, group);
    let fast = render(&doc, &page, scale, GlyphRaster::Fast);
    let exact = render(&doc, &page, scale, GlyphRaster::Exact);
    assert_eq!(fast.diagnostics.glyphs_from_mask_cache, 0, "{content}");
    assert!(
        fast.pixmap.data() == exact.pixmap.data(),
        "{content}: pixels differ"
    );
}

#[test]
fn the_default_is_area() {
    assert_eq!(RenderOptions::default().glyph_raster, GlyphRaster::Area);
    assert_eq!(GlyphRaster::default(), GlyphRaster::Area);
}

#[test]
fn plain_filled_text_is_stamped_and_stays_close_to_exact() {
    let text = "BT /F1 14 Tf 10 150 Td (Repeated glyphs, repeated glyphs.) Tj \
                0 -30 Td 0.2 0.4 0.8 rg (Coloured and clipped) Tj ET \
                q 0 0 150 200 re W n BT /F1 30 Tf 10 40 Td (Clip) Tj ET Q";
    let (doc, page) = page(text, "");
    for scale in [1.0, 1.37, 3.0] {
        let fast = render(&doc, &page, scale, GlyphRaster::Fast);
        let exact = render(&doc, &page, scale, GlyphRaster::Exact);
        assert!(
            fast.diagnostics.glyphs_from_mask_cache > 40,
            "scale {scale}"
        );
        assert_eq!(exact.diagnostics.glyphs_from_mask_cache, 0);
        let (changed, worst) = drift(&fast, &exact);
        let total = fast.pixmap.data().len() / 4;
        assert!(
            changed * 50 < total,
            "scale {scale}: {changed} of {total} changed"
        );
        assert!(worst <= 160, "scale {scale}: channel delta {worst}");
    }
}

#[test]
fn aliased_edges_are_stamped_too() {
    let (doc, page) = page("BT /F1 14 Tf 10 150 Td (Supersampled glyphs) Tj ET", "");
    let render = |mode| {
        let mut options = RenderOptions::default().with_glyph_raster(mode);
        options.edge_antialiasing = pdfcer_render::EdgeAntialiasing::Supersampled;
        render_page_with_view(&doc.view(), &page, 1.0, &options).expect("renders")
    };
    let (fast, exact) = (render(GlyphRaster::Fast), render(GlyphRaster::Exact));
    assert!(fast.diagnostics.glyphs_from_mask_cache > 10);
    let (changed, _) = drift(&fast, &exact);
    assert!(
        changed * 50 < fast.pixmap.data().len() / 4,
        "{changed} changed"
    );
}

#[test]
fn a_repeat_render_is_identical_whatever_the_cache_holds() {
    let (doc, page) = page("BT /F1 14 Tf 10 150 Td (abcabc) Tj ET", "");
    let first = render(&doc, &page, 1.5, GlyphRaster::Fast);
    let (warm, _) = self::page("BT /F1 14 Tf 10.3 150.1 Td (cab) Tj ET", "");
    let _ = render(&warm, &page_of(&warm), 1.5, GlyphRaster::Fast);
    let again = render(&doc, &page, 1.5, GlyphRaster::Fast);
    assert!(first.pixmap.data() == again.pixmap.data());
}

fn page_of(doc: &Document) -> Page {
    page_tree::pages(doc).expect("pages").remove(0)
}

#[test]
fn stroked_text_takes_the_exact_route() {
    falls_back("BT /F1 20 Tf 1 Tr 10 100 Td (Stroke) Tj ET", "", 1.0);
    falls_back(
        "BT /F1 20 Tf 2 Tr 10 100 Td (Fill and stroke) Tj ET",
        "",
        1.0,
    );
}

#[test]
fn clipping_text_takes_the_exact_route() {
    falls_back(
        "BT /F1 40 Tf 4 Tr 10 100 Td (Clip) Tj ET 0 0 1 rg 0 0 300 200 re f",
        "",
        1.0,
    );
}

#[test]
fn invisible_text_draws_nothing_in_either_mode() {
    falls_back("BT /F1 20 Tf 3 Tr 10 100 Td (Invisible) Tj ET", "", 1.0);
}

#[test]
fn pattern_filled_text_takes_the_exact_route() {
    falls_back(
        "/Pattern cs /P1 scn BT /F1 30 Tf 10 100 Td (Pattern) Tj ET",
        "",
        1.0,
    );
}

#[test]
fn soft_masked_text_takes_the_exact_route() {
    falls_back("/SM gs BT /F1 30 Tf 10 100 Td (Masked) Tj ET", "", 1.0);
}

#[test]
fn blended_text_takes_the_exact_route() {
    falls_back(
        "0.9 0.9 0 rg 0 0 300 200 re f /BM gs 0 0 1 rg BT /F1 30 Tf 10 100 Td (Multiply) Tj ET",
        "",
        1.0,
    );
}

#[test]
fn a_glyph_larger_than_a_mask_takes_the_exact_route() {
    falls_back("BT /F1 200 Tf 10 40 Td (W) Tj ET", "", 2.0);
}

#[test]
fn text_in_a_knockout_group_takes_the_exact_route() {
    falls_back("/K Do", "", 1.0);
}

#[test]
fn text_on_a_cmyk_blending_page_takes_the_exact_route() {
    falls_back(
        "BT /F1 20 Tf 10 100 Td (Ink) Tj ET",
        "/Group << /S /Transparency /CS /DeviceCMYK >>",
        1.0,
    );
}

/// A recording replays in the glyph mode it was recorded with.
#[test]
fn a_recorded_list_replays_in_its_recorded_mode() {
    let (doc, page) = page("BT /F1 14 Tf 10 150 Td (Recorded text) Tj ET", "");
    let whole = page_tree::Rect::from_corners(0.0, 0.0, 300.0, 200.0);
    for mode in [GlyphRaster::Fast, GlyphRaster::Exact] {
        let options = RenderOptions::default().with_glyph_raster(mode);
        let list =
            pdfcer_render::record_page(&doc.view(), &page, 1.0, 0, &options).expect("records");
        let replayed = list.replay_region(list.key(), whole).expect("replays");
        let direct = render(&doc, &page, 1.0, mode);
        assert!(replayed.pixmap.data() == direct.pixmap.data(), "{mode:?}");
    }
}
