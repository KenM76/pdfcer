//! `GlyphRaster::Area` against `GlyphRaster::Fast`: the same stamping with
//! masks from `pdfcer-coverage`, text as heavy as `Fast` draws it, and the
//! two modes' masks never mixed in the shared cache.

use pdfcer_model::document::Document;
use pdfcer_model::page_tree::{Page, Rect};
use pdfcer_render::{
    EdgeAntialiasing, GlyphRaster, RenderOptions, RenderedPage, record_page, render_page_with_view,
};

use super::glyph_raster_modes::page;

/// Black text on white at several sizes, upright and rotated.
const TEXT: &str = "BT /F1 6.1 Tf 5.3 185.2 Td (The quick brown fox jumps over the lazy dog 0123456789) Tj \
    /F1 9.7 Tf 0 -14.13 Td (abcdefghijklmnopqrstuvwxyz ABCDEFGHIJKLMNOPQRSTUVWXYZ) Tj \
    /F1 14 Tf 0 -20.4 Td (Sphinx of black quartz, judge my vow) Tj \
    /F1 30 Tf 0 -40 Td (Ragged 8 & 9 @ %) Tj ET \
    BT /F1 13 Tf 0.866 0.5 -0.5 0.866 40.25 20.4 Tm (Rotated, repeated, rotated) Tj ET";

fn render(doc: &Document, page: &Page, scale: f32, mode: GlyphRaster) -> RenderedPage {
    let options = RenderOptions::default().with_glyph_raster(mode);
    render_page_with_view(&doc.view(), page, scale, &options).expect("renders")
}

/// Total darkness of a black-on-white raster, in whole-pixel units.
fn ink(r: &RenderedPage) -> f64 {
    let sum: u64 = r
        .pixmap
        .data()
        .chunks(4)
        .map(|p| u64::from(255 - p[0]))
        .sum();
    #[allow(clippy::cast_precision_loss)] // far below 2^53
    let ink = sum as f64 / 255.0;
    ink
}

/// The largest channel difference between two rasters.
fn worst(a: &RenderedPage, b: &RenderedPage) -> u8 {
    let pairs = a.pixmap.data().iter().zip(b.pixmap.data());
    pairs.map(|(x, y)| x.abs_diff(*y)).max().unwrap_or(0)
}

#[test]
fn area_text_carries_the_same_ink_as_fast_text() {
    let (doc, page) = page(TEXT, "");
    for scale in [1.0, 1.37, 2.0, 3.0] {
        let fast = render(&doc, &page, scale, GlyphRaster::Fast);
        let area = render(&doc, &page, scale, GlyphRaster::Area);
        assert!(fast.diagnostics.glyphs_from_mask_cache > 150);
        assert_eq!(
            area.diagnostics.glyphs_from_mask_cache, fast.diagnostics.glyphs_from_mask_cache,
            "scale {scale}: the same glyphs are stamped"
        );
        assert!(
            area.pixmap.data() != fast.pixmap.data(),
            "scale {scale}: Area drew Fast's masks"
        );
        let (a, f) = (ink(&area), ink(&fast));
        assert!(
            (a / f - 1.0).abs() < 0.01,
            "scale {scale}: area ink {a:.1} vs fast {f:.1}"
        );
        // The two differ by an anti-aliasing method, never by a shape.
        let worst = worst(&area, &fast);
        assert!(worst <= 112, "scale {scale}: a pixel differs by {worst}");
    }
}

#[test]
fn the_two_rasterisers_never_share_a_mask() {
    let (doc, page) = page(TEXT, "");
    let fast = render(&doc, &page, 1.5, GlyphRaster::Fast);
    let area = render(&doc, &page, 1.5, GlyphRaster::Area);
    let fast_again = render(&doc, &page, 1.5, GlyphRaster::Fast);
    let area_again = render(&doc, &page, 1.5, GlyphRaster::Area);
    assert!(fast.pixmap.data() == fast_again.pixmap.data());
    assert!(area.pixmap.data() == area_again.pixmap.data());
    assert!(fast.pixmap.data() != area.pixmap.data());
}

#[test]
fn hard_edged_text_is_the_same_in_both_modes() {
    let (doc, page) = page(TEXT, "");
    let render = |mode| {
        let mut options = RenderOptions::default().with_glyph_raster(mode);
        options.edge_antialiasing = EdgeAntialiasing::Off;
        render_page_with_view(&doc.view(), &page, 1.5, &options).expect("renders")
    };
    let (fast, area) = (render(GlyphRaster::Fast), render(GlyphRaster::Area));
    assert!(area.diagnostics.glyphs_from_mask_cache > 150);
    assert!(fast.pixmap.data() == area.pixmap.data());
}

#[test]
fn paints_a_mask_cannot_reproduce_are_filled_exactly() {
    for content in [
        "BT /F1 20 Tf 1 Tr 10 100 Td (Stroked) Tj ET",
        "/SM gs BT /F1 20 Tf 10 100 Td (Soft masked) Tj ET",
        "BT /F1 400 Tf 10 20 Td (M) Tj ET",
    ] {
        let (doc, page) = page(content, "");
        let area = render(&doc, &page, 2.0, GlyphRaster::Area);
        let exact = render(&doc, &page, 2.0, GlyphRaster::Exact);
        assert_eq!(area.diagnostics.glyphs_from_mask_cache, 0, "{content}");
        assert!(area.pixmap.data() == exact.pixmap.data(), "{content}");
    }
}

#[test]
fn a_recording_replays_area_glyphs_from_area_masks() {
    let (doc, page) = page(TEXT, "");
    let options = RenderOptions::default().with_glyph_raster(GlyphRaster::Area);
    let whole = render(&doc, &page, 2.0, GlyphRaster::Area);
    let list = record_page(&doc.view(), &page, 2.0, 3, &options).expect("records");
    let cb = page.crop_box;
    let region = Rect::from_corners(cb.llx, cb.lly, cb.urx, cb.ury);
    let replay = list.replay_region(list.key(), region).expect("replays");
    assert_eq!(replay.pixmap.width(), whole.pixmap.width());
    assert!(replay.pixmap.data() == whole.pixmap.data());
}
