//! A recorded page replayed under `GlyphRaster::Fast` stamps the same glyph
//! masks a direct render does: tiles and bands of a replay are the whole
//! direct render, pixel for pixel, with no seam at a tile edge.

use pdfcer_model::document::Document;
use pdfcer_model::page_tree::{Page, Rect};
use pdfcer_render::{
    GlyphRaster, RenderOptions, RenderedPage, record_page, region_base_geometry,
    render_page_with_view,
};

/// Text at fractional positions and sizes, rotated, coloured and clipped,
/// so the quarter-pixel phase and the clip mask both vary across tiles.
const TEXT: &str = "BT /F1 9.7 Tf 3.37 181.61 Td (Repeated glyphs at a fractional origin.) Tj \
    0 -11.13 Td (abcdefghijklmnopqrstuvwxyz ABCDEFGHIJKLMNOPQRSTUVWXYZ 0123456789) Tj ET \
    0.8 0.1 0.2 rg BT /F1 13 Tf 0.866 0.5 -0.5 0.866 40.25 20.4 Tm (Rotated, repeated, rotated) Tj ET \
    q 30.5 60.25 170.3 50.1 re W n 0 0.3 0.6 rg \
    BT /F1 28.3 Tf 12.1 70.7 Td (Clipped text here) Tj ET Q \
    BT /F1 6.1 Tf 150.9 130.33 Td (small small small small) Tj ET";

fn options(mode: GlyphRaster) -> RenderOptions {
    RenderOptions::default().with_glyph_raster(mode)
}

fn direct(doc: &Document, page: &Page, scale: f32, mode: GlyphRaster) -> RenderedPage {
    render_page_with_view(&doc.view(), page, scale, &options(mode)).expect("renders")
}

/// Bytes of `tile` that differ from `whole` at the tile's device origin,
/// and the rows (tile-local) they are on.
fn tile_diff(whole: &RenderedPage, tile: &RenderedPage, at: (u32, u32)) -> (usize, Vec<u32>) {
    let (ww, wh) = (whole.pixmap.width(), whole.pixmap.height());
    let tw = tile.pixmap.width();
    let (mut bytes, mut rows) = (0, Vec::new());
    for ty in 0..tile.pixmap.height() {
        let y = at.1 + ty;
        if y >= wh {
            break;
        }
        let n = tw.min(ww.saturating_sub(at.0)) as usize * 4;
        let w0 = (y * ww + at.0) as usize * 4;
        let t0 = (ty * tw) as usize * 4;
        let want = &whole.pixmap.data()[w0..w0 + n];
        let got = &tile.pixmap.data()[t0..t0 + n];
        let d = want.iter().zip(got).filter(|(a, b)| a != b).count();
        if d > 0 {
            bytes += d;
            rows.push(ty);
        }
    }
    (bytes, rows)
}

/// Replays `page` as a `cols` x `rows` grid of regions whose edges fall at
/// fractional page coordinates, and asserts every tile is the whole-page
/// direct render at its origin.
fn assert_tiles_are_the_page(
    doc: &Document,
    page: &Page,
    scale: f32,
    grid: (u32, u32),
    mode: GlyphRaster,
) {
    let whole = direct(doc, page, scale, mode);
    let list = record_page(&doc.view(), page, scale, 3, &options(mode)).expect("records");
    let cb = page.crop_box;
    let (w, h) = (cb.urx - cb.llx, cb.ury - cb.lly);
    for c in 0..grid.0 {
        for r in 0..grid.1 {
            let f = |i: u32, n: u32, len: f64| len * f64::from(i) / f64::from(n) + 0.37;
            let region = Rect::from_corners(
                cb.llx + f(c, grid.0, w),
                cb.lly + f(r, grid.1, h),
                (cb.llx + f(c + 1, grid.0, w)).min(cb.urx),
                (cb.lly + f(r + 1, grid.1, h)).min(cb.ury),
            );
            let g = region_base_geometry(page, scale, region).expect("region maps");
            let tile = list.replay_region(list.key(), region).expect("replays");
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            // floored, on the page
            let at = (g.x0 as u32, g.y0 as u32);
            let (bytes, rows) = tile_diff(&whole, &tile, at);
            assert_eq!(
                bytes, 0,
                "{mode:?} @{scale} tile c{c} r{r}: {bytes} bytes differ from the whole \
                 direct render on tile rows {rows:?}; rows at 0 or the last row are a seam"
            );
        }
    }
}

/// The page exercises the mask path at all: Fast and Exact differ on it.
fn assert_fast_is_stamped(doc: &Document, page: &Page, scale: f32) {
    let fast = direct(doc, page, scale, GlyphRaster::Fast);
    let exact = direct(doc, page, scale, GlyphRaster::Exact);
    assert!(
        fast.diagnostics.glyphs_from_mask_cache > 0,
        "no glyph was stamped"
    );
    assert_ne!(
        fast.pixmap.data(),
        exact.pixmap.data(),
        "Fast and Exact agree here, so a replay that drew exact glyphs would pass"
    );
}

#[test]
fn fast_replay_tiles_are_the_whole_fast_render_without_seams() {
    let (doc, page) = crate::glyph_raster_modes::page(TEXT, "");
    for (scale, grid) in [(1.0_f32, (3, 2)), (2.37, (4, 3)), (300.0 / 72.0, (5, 4))] {
        assert_fast_is_stamped(&doc, &page, scale);
        assert_tiles_are_the_page(&doc, &page, scale, grid, GlyphRaster::Fast);
    }
}

#[test]
fn fast_replay_bands_are_the_whole_fast_render() {
    let (doc, page) = crate::glyph_raster_modes::page(TEXT, "");
    for scale in [1.0_f32, 2.37, 300.0 / 72.0] {
        let whole = direct(&doc, &page, scale, GlyphRaster::Fast);
        let list = record_page(&doc.view(), &page, scale, 3, &options(GlyphRaster::Fast))
            .expect("records");
        assert!(list.band_exact().is_ok(), "a text page bands exactly");
        let h = whole.pixmap.height();
        let lat = pdfcer_render::BAND_ROW_LATTICE;
        let mut r0 = 0;
        while r0 < h {
            let r1 = (r0 + 3 * lat).min(h);
            let band = list.replay_rows(list.key(), r0..r1).expect("band replays");
            let (bytes, rows) = tile_diff(&whole, &band, (0, r0));
            assert_eq!(bytes, 0, "@{scale} band {r0}..{r1}: rows {rows:?} differ");
            r0 = r1;
        }
    }
}

/// Replaying one recording again and again, warm or cold, gives the same
/// pixels: a mask is a function of its key, not of what was drawn first.
#[test]
fn repeated_fast_replays_are_identical() {
    let (doc, page) = crate::glyph_raster_modes::page(TEXT, "");
    let list =
        record_page(&doc.view(), &page, 2.37, 3, &options(GlyphRaster::Fast)).expect("records");
    let first = list
        .replay_region(list.key(), page.crop_box)
        .expect("replays");
    for _ in 0..3 {
        let again = list
            .replay_region(list.key(), page.crop_box)
            .expect("replays");
        assert_eq!(again.pixmap.data(), first.pixmap.data());
    }
}
