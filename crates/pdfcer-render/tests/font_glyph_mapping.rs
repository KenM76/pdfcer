//! Fonts whose codes reach their glyphs only by a less-travelled route.
//!
//! Each fixture under `fixtures/synthetic/fontmap/` (generator:
//! `tools/gen-font-mapping-fixtures.py`) holds a LOW glyph (a box in the
//! bottom of the em) and a HIGH glyph (a box in the top), and shows the code
//! that must reach LOW. Ink in the LOW band and none in the HIGH band is the
//! pass; a blank page is the defect each test guards.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

use pdfcer_model::document::Document;
use pdfcer_model::page_tree;
use pdfcer_render::{RenderOptions, RenderedPage, render_page_with};

/// 200 x 100 page; text at 80pt on a baseline at y = 10, so LOW (0..300
/// font units) lands at y 10..34 and HIGH (500..800) at y 50..74.
const PAGE_HEIGHT: f32 = 100.0;
const LOW: (f32, f32) = (8.0, 36.0);
const HIGH: (f32, f32) = (48.0, 76.0);

fn render(name: &str) -> RenderedPage {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/synthetic/fontmap")
        .join(name);
    let doc = Document::load(&path).expect("fixture parses");
    let p = page_tree::pages(&doc).expect("page tree").remove(0);
    render_page_with(&doc, &p, 2.0, &RenderOptions::default()).expect("render")
}

/// Dark pixels whose PDF-space `y` lies in `band` (the pixmap is y-down).
fn ink(r: &RenderedPage, band: (f32, f32)) -> u32 {
    let pm = &r.pixmap;
    let h = pm.height() as f32;
    let top = ((1.0 - band.1 / PAGE_HEIGHT) * h).floor().max(0.0) as u32;
    let bottom = ((1.0 - band.0 / PAGE_HEIGHT) * h).ceil().min(h) as u32;
    let mut n = 0;
    for y in top..bottom {
        for x in 0..pm.width() {
            if pm.pixel(x, y).is_some_and(|p| p.demultiply().red() < 128) {
                n += 1;
            }
        }
    }
    n
}

fn assert_low_only(name: &str) {
    let r = render(name);
    let (low, high) = (ink(&r, LOW), ink(&r, HIGH));
    assert!(
        low > 500,
        "{name}: the LOW glyph did not paint (low={low}, high={high})"
    );
    assert_eq!(
        high, 0,
        "{name}: the HIGH glyph painted (low={low}, high={high})"
    );
}

/// `/Differences` names from the full Adobe Glyph List (`afii10017` is
/// U+0410) reach a non-symbolic TrueType through its `(3,1)` cmap
/// (ISO 32000-1 §9.6.6.4 Branch A), with no `post` names to fall back on.
#[test]
fn an_afii_glyph_name_reaches_a_truetype_through_its_unicode_cmap() {
    assert_low_only("afii-names.pdf");
}

/// The ligature names `ffi` and `ffl`, outside the standard Latin set, reach
/// a TrueType through U+FB03 / U+FB04 in its `(3,1)` cmap.
#[test]
fn a_ligature_glyph_name_reaches_a_truetype_through_its_unicode_cmap() {
    assert_low_only("ligature-names.pdf");
}

/// A CIDFontType0 whose `/FontFile3 /OpenType` holds a CID-keyed `CFF `
/// table maps CIDs through that table's charset (ISO 32000-1 §9.7.4.2),
/// exactly as a bare `/CIDFontType0C` does; CID 300 is glyph 1 here.
#[test]
fn an_opentype_wrapped_cid_cff_maps_cids_through_its_charset() {
    assert_low_only("otf-cid-charset.pdf");
}

/// A Type 2 glyph that computes its coordinates with `sub`, `div`, `mul`,
/// `abs`, `neg`, `sqrt`, `put`/`get`, `ifelse`, `roll`, `index` and the
/// logic operators (Adobe TN5177 §4.4–4.6) draws, rather than nothing.
#[test]
fn a_cff_glyph_built_with_arithmetic_operators_draws() {
    assert_low_only("cff-arith.pdf");
}

/// A symbolic TrueType whose only cmap is `(3, 1)`, keyed by the raw
/// codes, maps its codes through that table (§9.6.6.4's closing "MAY
/// supply a mapping") instead of drawing nothing.
#[test]
fn a_symbolic_truetype_with_only_a_unicode_cmap_maps_its_raw_codes() {
    assert_low_only("symbolic-3-1-cmap.pdf");
}
