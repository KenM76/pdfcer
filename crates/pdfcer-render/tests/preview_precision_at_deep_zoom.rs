//! The precise preview verbs hold an edge within 0.1 device pixel at 2,000
//! and 20,000 px per point near the far edge of a 2,384 pt page, where the
//! `f32` forms do not: `paint_dimension_preview64` (the preview of a ce
//! dimension), `paint_text_annotation_preview64` and
//! `preview_outlines_at_origin`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

use pdfcer_core::edit::EditSession;
use pdfcer_core::text_edit::{EditOptions, EditRequest};
use pdfcer_dimension::{DEFAULT_GROUP_ID, DimensionKind};
use pdfcer_fonts::fontdata::Std14;
use pdfcer_fonts::vartext::{Quadding, TextColor};
use pdfcer_forms::annot_author::{Color as AnnotColor, TextAnnotSpec, free_text_preview};
use pdfcer_model::document::Document;
use pdfcer_model::page_tree::{Page, Rect};
use pdfcer_model::writer::SaveOptions;
use pdfcer_render::edit_preview::{
    OutlineSpace, paint_dimension_preview, paint_dimension_preview64,
    paint_text_annotation_preview, paint_text_annotation_preview64, preview_outlines,
    preview_outlines_at_origin,
};
use pdfcer_render::font::FontEnvironment;
use pdfcer_render::gstate::Mat64;
use pdfcer_render::tiny_skia::{Color, Pixmap, Transform};
use pdfcer_render::{RenderOptions, region_base_geometry, render_page_region};
use pdfcer_vector::{AxisConstraint, Point};

/// Device pixels per point at 200,000 % and 2,000,000 %.
const ZOOMS: [f32; 2] = [2_000.0, 20_000.0];
const BOUND_PX: f64 = 0.1;
/// A viewport scrolled a quarter pixel off the pixel grid, as a shell's is.
const SCROLL_PX: f64 = 0.25;

fn blank_page_doc() -> Document {
    let mut buf = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let bodies = [
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 2384 1684] /Resources << >> >>",
    ];
    let mut offsets = Vec::new();
    for (i, body) in bodies.iter().enumerate() {
        offsets.push(buf.len());
        buf.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref_at = buf.len();
    buf.extend_from_slice(b"xref\n0 4\n0000000000 65535 f \n");
    for off in &offsets {
        buf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    buf.extend_from_slice(
        format!("trailer\n<< /Size 4 /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n").as_bytes(),
    );
    Document::from_bytes(buf).unwrap()
}

fn committed(s: &EditSession) -> (Document, Page) {
    let saved = s.to_incremental_bytes(&SaveOptions::identity()).unwrap().0;
    let doc = Document::from_bytes(saved).unwrap();
    let page = pdfcer_model::page_tree::pages(&doc).unwrap().remove(0);
    (doc, page)
}

/// A patch `2 * half_px` device pixels wide and four high around `(x, y)`.
fn patch(x: f64, y: f64, zoom: f32, half_px: f64) -> Rect {
    let z = f64::from(zoom);
    Rect {
        llx: x - half_px / z,
        lly: y - 2.0 / z,
        urx: x + half_px / z,
        ury: y + 2.0 / z,
    }
}

/// How dark each pixel of the middle row is, 0 to 255.
fn row(pixmap: &Pixmap) -> Vec<u8> {
    let w = pixmap.width() as usize;
    let start = (pixmap.height() as usize / 2) * w * 4;
    pixmap.data()[start..start + w * 4]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|px| 255 - px[0].min(px[1]).min(px[2]))
        .collect()
}

/// Pixels of ink in the middle row, fractional at the edge.
fn ink(pixmap: &Pixmap) -> f64 {
    let row = row(pixmap);
    let full = f64::from(*row.iter().max().unwrap());
    assert!(full > 0.0, "no ink in the patch");
    row.iter().map(|&d| f64::from(d)).sum::<f64>() / full
}

/// The page x of the first vertical edge right of `x - 2 pt` on row `y` of
/// the committed page, refined to a fraction of a device pixel at 8,000
/// px per point.
fn left_edge(doc: &Document, page: &Page, x: f64, y: f64) -> f64 {
    let mut guess = x;
    for zoom in [20.0_f32, 400.0, 8_000.0] {
        let region = patch(guess, y, zoom, 40.0);
        let g = region_base_geometry(page, zoom, region).unwrap();
        let out =
            render_page_region(&doc.view(), page, zoom, region, &RenderOptions::default()).unwrap();
        let row = row(&out.pixmap);
        let full = *row.iter().max().unwrap();
        assert!(full > 0, "no edge near {guess} at {zoom} px/pt");
        let col = row.iter().position(|&d| d > full / 2).unwrap();
        #[allow(clippy::cast_precision_loss)]
        let device_x = col as f64;
        guess = (device_x - g.ctm64.tx) / g.ctm64.sx;
    }
    guess
}

/// Over the deep zooms, the edge error in device pixels of the `f64` and
/// the `f32` painter against the committed render, each painting into a
/// viewport scrolled [`SCROLL_PX`] off the grid.
fn edge_errors(
    doc: &Document,
    page: &Page,
    edge: (f64, f64),
    paint64: &dyn Fn(Mat64, &mut Pixmap),
    paint32: &dyn Fn(Transform, &mut Pixmap),
) -> Vec<(f32, f64, f64, f64)> {
    ZOOMS
        .iter()
        .map(|&zoom| {
            let region = patch(edge.0, edge.1, zoom, 24.0);
            let g = region_base_geometry(page, zoom, region).unwrap();
            let reference = ink(&render_page_region(
                &doc.view(),
                page,
                zoom,
                region,
                &RenderOptions::default(),
            )
            .unwrap()
            .pixmap);
            let blank = || {
                let mut p = Pixmap::new(g.width, g.height).unwrap();
                p.fill(Color::WHITE);
                p
            };
            // Ink lies right of the edge, so scrolling the page left by a
            // quarter pixel uncovers a quarter pixel more of it.
            let scrolled = g
                .ctm64
                .post_concat(Mat64::from_row(1.0, 0.0, 0.0, 1.0, -SCROLL_PX, 0.0));
            let (mut aligned, mut precise, mut narrow) = (blank(), blank(), blank());
            paint64(g.ctm64, &mut aligned);
            paint64(scrolled, &mut precise);
            paint32(scrolled.to_f32(), &mut narrow);
            (
                zoom,
                (ink(&aligned) - reference).abs(),
                (ink(&precise) - reference - SCROLL_PX).abs(),
                (ink(&narrow) - reference - SCROLL_PX).abs(),
            )
        })
        .collect()
}

fn assert_edge_errors(what: &str, errors: &[(f32, f64, f64, f64)]) {
    for &(zoom, aligned, precise, narrow) in errors {
        println!(
            "{what} at {zoom} px/pt: f64 aligned {aligned:.4} px, \
             f64 scrolled {precise:.4} px, f32 scrolled {narrow:.4} px"
        );
        assert!(aligned <= BOUND_PX, "{what} {zoom}: aligned {aligned} px");
        assert!(precise <= BOUND_PX, "{what} {zoom}: f64 {precise} px");
        assert!(narrow > BOUND_PX, "{what} {zoom}: f32 {narrow} px");
    }
}

fn linear(offset: f64) -> DimensionKind {
    DimensionKind::Linear {
        a: Point::new(2200.0, 800.0),
        b: Point::new(2380.3, 800.0),
        constraint: AxisConstraint::Horizontal,
        offset,
        text_along: 0.0,
        extension_gap: [None; 2],
    }
}

#[test]
fn a_ce_dimension_preview_holds_a_tenth_of_a_pixel_where_the_f32_form_does_not() {
    let mut s = EditSession::new(blank_page_doc());
    let (_, id) = s
        .dimensions_mut()
        .add_dimension(0, DEFAULT_GROUP_ID, linear(0.0))
        .unwrap();
    let preview = s.dimensions().dimension_preview(id, &linear(25.0)).unwrap();
    let options = RenderOptions::default();
    let view = s.view();
    let paint64 = |m: Mat64, p: &mut Pixmap| {
        let _ = paint_dimension_preview64(&view, &preview, &options, m, p);
    };
    let paint32 = |t: Transform, p: &mut Pixmap| {
        let _ = paint_dimension_preview(&view, &preview, &options, t, p);
    };

    let mut after = EditSession::new(blank_page_doc());
    let (_, id) = after
        .dimensions_mut()
        .add_dimension(0, DEFAULT_GROUP_ID, linear(0.0))
        .unwrap();
    after
        .dimensions_mut()
        .place_dimension(id, 25.0, 0.0)
        .unwrap();
    let (doc, page) = committed(&after);
    // The extension line at `b`, halfway out to the ce dimension line.
    let y = 812.0;
    let edge = left_edge(&doc, &page, 2380.3, y);
    let errors = edge_errors(&doc, &page, (edge, y), &paint64, &paint32);
    assert_edge_errors("ce dimension preview", &errors);
}

fn free_text() -> TextAnnotSpec {
    TextAnnotSpec::FreeText {
        rect: Rect {
            llx: 2300.3,
            lly: 1500.0,
            urx: 2380.0,
            ury: 1560.0,
        },
        text: "far edge".to_owned(),
        font: Std14::Helvetica,
        font_size: 12.0,
        color: TextColor::Gray(0.0),
        quadding: Quadding::Right,
        multiline: true,
        border: Some(AnnotColor::Rgb(1.0, 0.0, 0.0)),
        border_width: 1.5,
        frame: Default::default(),
    }
}

#[test]
fn a_text_box_preview_holds_a_tenth_of_a_pixel_where_the_f32_form_does_not() {
    let mut s = EditSession::new(blank_page_doc());
    let spec = free_text();
    let preview = free_text_preview(&spec).unwrap().unwrap();
    let options = RenderOptions::default();
    let before = EditSession::new(blank_page_doc());
    let view = before.view();
    let paint64 = |m: Mat64, p: &mut Pixmap| {
        let _ = paint_text_annotation_preview64(&view, &preview.authored, &options, m, p);
    };
    let paint32 = |t: Transform, p: &mut Pixmap| {
        let _ = paint_text_annotation_preview(&view, &preview.authored, &options, t, p);
    };

    s.annotations_mut().add_text_annotation(0, &spec).unwrap();
    let (doc, page) = committed(&s);
    // The box's left border, below its text.
    let y = 1505.0;
    let edge = left_edge(&doc, &page, 2300.3, y);
    let errors = edge_errors(&doc, &page, (edge, y), &paint64, &paint32);
    assert_edge_errors("text box preview", &errors);
}

/// The largest distance in points between path points and `reference`.
fn worst(points: &[(f64, f64)], reference: &[(f64, f64)]) -> f64 {
    assert_eq!(points.len(), reference.len());
    points
        .iter()
        .zip(reference)
        .map(|(p, r)| (p.0 - r.0).abs().max((p.1 - r.1).abs()))
        .fold(0.0, f64::max)
}

#[test]
fn origin_relative_outlines_hold_a_tenth_of_a_pixel_where_page_space_ones_do_not() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/synthetic/textedit/embedded_full.pdf");
    let s = EditSession::new(Document::load(&fixture).unwrap());
    let mut preview = s
        .text()
        .edit_text_preview(
            &EditRequest::find_replace(0, "teh", "the"),
            &EditOptions::default(),
        )
        .unwrap();
    let env = FontEnvironment::bundled();
    let size = 12.0;
    let points = |o: &pdfcer_render::edit_preview::PreviewOutlines| -> Vec<Vec<(f64, f64)>> {
        assert!(o.skipped.is_none(), "{:?}", o.skipped);
        o.glyphs
            .iter()
            .map(|p| {
                p.as_ref()
                    .unwrap()
                    .points()
                    .iter()
                    .map(|p| (f64::from(p.x), f64::from(p.y)))
                    .collect()
            })
            .collect()
    };

    // The em-square outline, small enough that `f32` holds it to 1e-7 em.
    for g in &mut preview.glyphs {
        g.matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    }
    let em = points(&preview_outlines(&s.view(), &preview, &env));

    // The same glyphs at 12 pt near the far corner of a 2,384 pt page.
    let mut origins = Vec::new();
    for (i, g) in preview.glyphs.iter_mut().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let origin = (2383.1234 - 7.3 * i as f64, 1600.4321);
        g.matrix = [size, 0.0, 0.0, size, origin.0, origin.1];
        origins.push(origin);
    }
    let page_space = preview_outlines(&s.view(), &preview, &env);
    let at_origin = preview_outlines_at_origin(&s.view(), &preview, &env);
    assert_eq!(page_space.space, OutlineSpace::Page);
    assert_eq!(at_origin.space, OutlineSpace::GlyphOrigin);
    assert_eq!(at_origin.source, page_space.source);

    let (mut precise, mut narrow) = (0.0_f64, 0.0_f64);
    let glyphs = points(&page_space).into_iter().zip(points(&at_origin));
    for (((absolute, relative), em), origin) in glyphs.zip(&em).zip(&origins) {
        let reference: Vec<_> = em
            .iter()
            .map(|p| (size * p.0 + origin.0, size * p.1 + origin.1))
            .collect();
        let placed: Vec<_> = relative
            .iter()
            .map(|p| (p.0 + origin.0, p.1 + origin.1))
            .collect();
        precise = precise.max(worst(&placed, &reference));
        narrow = narrow.max(worst(&absolute, &reference));
    }
    for zoom in ZOOMS {
        let z = f64::from(zoom);
        println!(
            "outlines at {zoom} px/pt: origin-relative {:.5} px, page space {:.5} px",
            precise * z,
            narrow * z
        );
        assert!(
            precise * z <= BOUND_PX,
            "origin-relative {} px",
            precise * z
        );
        assert!(narrow * z > BOUND_PX, "page space {} px", narrow * z);
    }
}
