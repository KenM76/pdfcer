//! `Diagnostics::images_reduced` and `largest_reduction` (Pass 991.0): every
//! draw of an image from a reduced decode is counted, on every route that
//! returns diagnostics, and a refusal is never counted as a reduction.

use pdfcer_image_codec::peak::DecodeLimits;
use pdfcer_model::document::Document;
use pdfcer_model::page_tree::{self, Rect};
use pdfcer_render::display_list::{record_page, record_page_for_export};
use pdfcer_render::image::ReducedDecode;
use pdfcer_render::svg::{SvgOptions, export_svg_view};
use pdfcer_render::{Diagnostics, RenderOptions, render_page_region, render_page_with_view};

/// Over for a 200 x 200 grey image's full decode, inside for 100 x 100.
const BUDGET: u64 = 100_000;

fn stream(entries: &str, data: &[u8]) -> Vec<u8> {
    let mut out = format!("<< {entries} /Length {} >>\nstream\n", data.len()).into_bytes();
    out.extend_from_slice(data);
    out.extend_from_slice(b"\nendstream");
    out
}

/// A `side` x `side` DeviceGray image XObject.
fn image(side: u32) -> Vec<u8> {
    let entries = format!(
        "/Type /XObject /Subtype /Image /Width {side} /Height {side} \
         /ColorSpace /DeviceGray /BitsPerComponent 8"
    );
    stream(&entries, &vec![0x80; (side * side) as usize])
}

/// A 200 x 100 pt page with `resources` and `content`; `extra` are objects
/// 5 onward.
fn pdf(resources: &str, content: &[u8], extra: &[Vec<u8>]) -> Vec<u8> {
    let mut objects = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 4 0 R \
             /Resources << {resources} >> >>"
        )
        .into_bytes(),
        stream("", content),
    ];
    objects.extend_from_slice(extra);
    let mut buf = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(buf.len());
        buf.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        buf.extend_from_slice(body);
        buf.extend_from_slice(b"\nendobj\n");
    }
    let (xref_at, n) = (buf.len(), objects.len() + 1);
    buf.extend_from_slice(format!("xref\n0 {n}\n0000000000 65535 f\r\n").as_bytes());
    for off in offsets {
        buf.extend_from_slice(format!("{off:010} 00000 n\r\n").as_bytes());
    }
    buf.extend_from_slice(
        format!("trailer\n<< /Size {n} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n").as_bytes(),
    );
    buf
}

const LEFT: &str = "q 100 0 0 100 0 0 cm /Im0 Do Q ";
const RIGHT: &str = "q 100 0 0 100 100 0 cm /Im1 Do Q ";
const TWO: &str = "/XObject << /Im0 5 0 R /Im1 6 0 R >>";

/// A page drawing a `left`-sided image and, when given, a `right`-sided one.
fn images_page(left: u32, right: Option<u32>) -> Vec<u8> {
    match right {
        Some(right) => pdf(
            TWO,
            format!("{LEFT}{RIGHT}").as_bytes(),
            &[image(left), image(right)],
        ),
        None => pdf("/XObject << /Im0 5 0 R >>", LEFT.as_bytes(), &[image(left)]),
    }
}

fn options(limits: DecodeLimits) -> RenderOptions {
    RenderOptions::default().with_decode_limits(limits)
}

fn render_with(bytes: Vec<u8>, limits: DecodeLimits) -> Diagnostics {
    let doc = Document::from_bytes(bytes).expect("fixture parses");
    let page = page_tree::pages(&doc).expect("page tree").remove(0);
    render_page_with_view(&doc.view(), &page, 1.0, &options(limits))
        .expect("renders")
        .diagnostics
}

fn render(bytes: Vec<u8>) -> Diagnostics {
    render_with(bytes, DecodeLimits::new(BUDGET))
}

#[test]
fn an_ordinary_page_counts_no_reduction() {
    let d = render(images_page(64, Some(64)));
    assert_eq!((d.images_rendered, d.images_reduced), (2, 0));
    assert_eq!(d.largest_reduction, None);
    let d = render_with(images_page(400, Some(200)), DecodeLimits::default());
    assert_eq!((d.images_rendered, d.images_reduced), (2, 0));
}

#[test]
fn one_and_two_reduced_images_are_counted_and_the_largest_kept() {
    let one = render(images_page(400, Some(64)));
    assert_eq!((one.images_rendered, one.images_reduced), (2, 1));
    let kept = one.largest_reduction.expect("one reduction");
    assert_eq!(kept.declared, (400, 400));
    assert!(kept.decoded.0 < 400 && kept.decoded.1 < 400, "{kept:?}");

    for (left, right) in [(400, 200), (200, 400)] {
        let two = render(images_page(left, Some(right)));
        assert_eq!((two.images_rendered, two.images_reduced), (2, 2));
        assert_eq!(two.images_over_limit, 0, "{:?}", two.image_notes);
        let kept = two.largest_reduction.expect("a reduction");
        assert_eq!(kept.declared, (400, 400), "drawn {left} then {right}");
    }
}

#[test]
fn a_refusal_is_not_a_reduction_and_a_reduction_is_not_a_refusal() {
    // No size fits a one-byte budget: left out.
    let refused = render_with(images_page(400, None), DecodeLimits::new(1));
    assert_eq!((refused.images_over_limit, refused.images_reduced), (1, 0));
    assert_eq!(refused.largest_reduction, None);
    // The pixel cap has no reduced decode.
    let capped = DecodeLimits::default().with_max_pixels(Some(10));
    let refused = render_with(images_page(400, None), capped);
    assert_eq!((refused.images_over_limit, refused.images_reduced), (1, 0));

    let reduced = render(images_page(400, None));
    assert_eq!((reduced.images_over_limit, reduced.images_reduced), (0, 1));
    assert!(reduced.largest_over_limit.is_empty());
    assert_eq!(reduced.images_unsupported, 0);
}

/// Counted per draw: the second draw is served from the render's image
/// memo and counts again.
#[test]
fn an_image_drawn_twice_counts_twice_though_decoded_once() {
    let content = format!("{LEFT}{LEFT}");
    let d = render(pdf(
        "/XObject << /Im0 5 0 R >>",
        content.as_bytes(),
        &[image(400)],
    ));
    assert_eq!((d.images_rendered, d.images_reduced), (2, 2));
    assert_eq!(d.images_reused, 1, "the second draw reused the first");
}

#[test]
fn an_image_inside_a_form_is_counted() {
    let form = stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 200 100] \
         /Resources << /XObject << /Im0 6 0 R >> >>",
        LEFT.as_bytes(),
    );
    let d = render(pdf(
        "/XObject << /Fm0 5 0 R >>",
        b"/Fm0 Do",
        &[form, image(400)],
    ));
    assert_eq!((d.forms_rendered, d.images_reduced), (1, 1));
}

#[test]
fn an_image_inside_a_tiling_pattern_is_counted() {
    let cell = stream(
        "/PatternType 1 /PaintType 1 /TilingType 1 /BBox [0 0 100 100] /XStep 100 \
         /YStep 100 /Resources << /XObject << /Im0 6 0 R >> >>",
        LEFT.as_bytes(),
    );
    let d = render(pdf(
        "/Pattern << /P0 5 0 R >>",
        b"/Pattern cs /P0 scn 0 0 200 100 re f",
        &[cell, image(400)],
    ));
    assert!(d.images_reduced >= 1, "{d:?}");
    assert_eq!(
        d.largest_reduction.map(|r| r.declared),
        Some((400, 400)),
        "{:?}",
        d.image_notes
    );
}

#[test]
fn an_image_inside_a_soft_mask_group_is_counted() {
    let group = stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 200 100] \
         /Group << /S /Transparency /CS /DeviceGray >> \
         /Resources << /XObject << /Im0 6 0 R >> >>",
        LEFT.as_bytes(),
    );
    let d = render(pdf(
        "/ExtGState << /GS0 << /SMask << /S /Luminosity /G 5 0 R >> >> >>",
        b"/GS0 gs 0 0 200 100 re f",
        &[group, image(400)],
    ));
    assert!(d.soft_masks_applied >= 1, "{d:?}");
    assert!(d.images_reduced >= 1, "{:?}", d.image_notes);
    assert_eq!(d.largest_reduction.map(|r| r.declared), Some((400, 400)));
}

#[test]
fn an_inline_image_is_counted() {
    let mut content = b"q 100 0 0 100 0 0 cm BI /W 200 /H 200 /CS /G /BPC 8 ID ".to_vec();
    content.extend_from_slice(&vec![0x80; 200 * 200]);
    content.extend_from_slice(b"\nEI Q");
    let d = render(pdf("", &content, &[]));
    assert_eq!((d.images_rendered, d.images_reduced), (1, 1));
    assert_eq!(d.largest_reduction.map(|r| r.declared), Some((200, 200)));
}

/// The routes that are not `render_page_with_view`: a region, a small
/// (thumbnail) scale, both recorders and the SVG export built on one.
#[test]
fn every_route_that_returns_diagnostics_counts() {
    // Drawn small, so the reduced texels fit a display list's share of
    // the budget.
    let content = b"q 20 0 0 20 0 0 cm /Im0 Do Q q 20 0 0 20 100 0 cm /Im1 Do Q";
    let bytes = pdf(TWO, content, &[image(400), image(200)]);
    let doc = Document::from_bytes(bytes).expect("fixture parses");
    let view = doc.view();
    let page = page_tree::pages(&doc).expect("page tree").remove(0);
    let o = options(DecodeLimits::new(BUDGET));
    let largest = |d: &Diagnostics| d.largest_reduction.map(|r| r.declared);

    // Every image the region render draws is a reduced one.
    let left = Rect::from_corners(0.0, 0.0, 100.0, 100.0);
    let region = render_page_region(&view, &page, 1.0, left, &o).expect("renders");
    let d = &region.diagnostics;
    assert!(d.images_reduced >= 1, "region");
    assert_eq!(d.images_reduced, d.images_rendered, "region");
    assert_eq!(largest(d), Some((400, 400)));

    let thumb = render_page_with_view(&view, &page, 0.25, &o).expect("renders");
    assert_eq!(thumb.diagnostics.images_reduced, 2, "thumbnail scale");

    let list = record_page(&view, &page, 1.0, 0, &o).expect("recorded");
    assert_eq!(list.diagnostics().images_reduced, 2, "display list");
    assert_eq!(largest(list.diagnostics()), Some((400, 400)));

    let export = record_page_for_export(&view, &page, 1.0, &o, false).expect("recorded");
    assert_eq!(export.diagnostics.images_reduced, 2, "export recording");

    let svg = export_svg_view(
        &view,
        &page,
        &o,
        &SvgOptions::default().with_raster_dpi(72.0),
    )
    .expect("exported");
    assert_eq!(svg.outcome.diagnostics.images_reduced, 2, "svg");
    assert_eq!(largest(&svg.outcome.diagnostics), Some((400, 400)));
}

/// Pages rendered on several cores carry the counts a serial render does.
#[test]
fn pages_rendered_in_parallel_carry_the_serial_counts() {
    let doc = Document::from_bytes(images_page(400, Some(200))).expect("fixture parses");
    let view = doc.view();
    let page = page_tree::pages(&doc).expect("page tree").remove(0);
    let pages = vec![page.clone(), page.clone(), page.clone(), page];
    let o = options(DecodeLimits::new(BUDGET));
    let counts = |threads: usize| -> Vec<(usize, Option<ReducedDecode>)> {
        pdfcer_render::parallel::render_pages(&view, &pages, 1.0, &o, threads)
            .into_iter()
            .map(|r| r.expect("renders").diagnostics)
            .map(|d| (d.images_reduced, d.largest_reduction))
            .collect()
    };
    let serial = counts(1);
    assert!(serial.iter().all(|(n, _)| *n == 2), "{serial:?}");
    assert_eq!(counts(4), serial);
}
