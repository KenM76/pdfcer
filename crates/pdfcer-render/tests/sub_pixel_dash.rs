//! A dash pattern under half a device pixel is stroked by its ink
//! coverage rather than dashed segment by segment: thousands of thick
//! strokes with a 0.001-unit dash finish at once, at the grey the pattern
//! averages to.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::{Duration, Instant};

use pdfcer_model::document::Document;
use pdfcer_model::page_tree;
use pdfcer_render::{RenderOptions, RenderedPage, render_page_with};

use crate::rgb_into_a_cmyk_group::build;

fn page(content: &str) -> RenderedPage {
    page_with(content, "")
}

fn page_with(content: &str, resources: &str) -> RenderedPage {
    let page =
        format!("<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << {resources} >> >>");
    let contents = format!(
        "<< /Length {} >>\nstream\n{content}endstream",
        content.len()
    );
    let objects: Vec<(u32, &str)> = vec![
        (1, "<< /Type /Catalog /Pages 2 0 R >>"),
        (
            2,
            "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 100 80] >>",
        ),
        (3, &page),
        (4, &contents),
    ];
    let doc = Document::from_bytes(build(&objects)).unwrap();
    let p = page_tree::pages(&doc).unwrap().remove(0);
    render_page_with(&doc, &p, 1.0, &RenderOptions::default()).unwrap()
}

#[test]
fn many_thick_strokes_with_a_sub_pixel_dash_finish_quickly() {
    let mut content = String::from("0 g 200 w [0.001 0.003] 0 d\n");
    for _ in 0..2000 {
        content.push_str("0 40 m 100 40 l S\n");
    }
    let start = Instant::now();
    let r = page(&content);
    assert!(
        start.elapsed() < Duration::from_secs(30),
        "{:?}",
        start.elapsed()
    );
    let averaged = |n: &String| n.contains("stroked at its ink coverage");
    assert!(r.diagnostics.sample_ops.iter().any(averaged));
    assert_eq!(r.diagnostics.content_truncated, 0);
}

#[test]
fn one_sub_pixel_dash_paints_the_grey_it_averages_to() {
    let r = page("0 g 200 w [0.001 0.003] 0 d 0 40 m 100 40 l S\n");
    // A quarter ink: white 255 at 25% black is about 191.
    let px = r.pixmap.pixel(50, 40).unwrap();
    assert!((185..=197).contains(&px.red()), "{px:?}");
}

#[test]
fn a_resolvable_dash_is_still_dashed() {
    let r = page("0 g 20 w [10 10] 0 d 0 40 m 100 40 l S\n");
    assert!(
        !r.diagnostics
            .sample_ops
            .iter()
            .any(|n| n.contains("ink coverage"))
    );
    assert_eq!(r.pixmap.pixel(5, 40).unwrap().red(), 0);
    assert_eq!(r.pixmap.pixel(15, 40).unwrap().red(), 255);
}

/// §11.7.4.4: `B` paints fill and stroke as one knockout group, and an
/// averaged dash is an element of shape 1/2 and opacity `/CA`, so half the
/// fill shows through untouched.
#[test]
fn an_averaged_dash_over_its_own_fill_knocks_out_by_its_coverage() {
    let r = page_with(
        "/A gs 1 0 0 rg 0 0 1 RG 200 w [0.001 0.001] 0 d 10 10 80 60 re B\n",
        "/ExtGState << /A << /CA .5 >> >>",
    );
    // Half red, half (half blue over white): about (191, 64, 128).
    let px = r.pixmap.pixel(50, 40).unwrap();
    let near = |v: u8, want: i32| (i32::from(v) - want).abs() <= 6;
    assert!(
        near(px.red(), 191) && near(px.green(), 64) && near(px.blue(), 128),
        "{px:?}"
    );
}

/// §9.3.6: stroked text takes the graphics state's dash like a path, so an
/// unresolvable one is averaged rather than dashed into nothing.
#[test]
fn stroked_text_with_a_sub_pixel_dash_paints_its_coverage() {
    let r = page_with(
        "0 G 1 Tr 30 w [0.001 0.001] 0 d BT /F1 80 Tf 20 10 Td (I) Tj ET\n",
        "/Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >> >>",
    );
    let averaged = |n: &String| n.contains("stroked at its ink coverage");
    assert!(r.diagnostics.sample_ops.iter().any(averaged));
    let darkest = r.pixmap.pixels().iter().map(|p| p.red()).min().unwrap();
    assert!((110..=145).contains(&darkest), "{darkest}");
}

/// §8.4.3.6: a line far longer than the page under a fine dash is dashed
/// where it shows, its phase counted from the subpath's start off the page.
#[test]
fn a_dash_too_long_to_dash_whole_keeps_its_phase_on_the_page() {
    // 10^7 units of [4 4] is 1.25 million dashes. At x = 0 the line is
    // 4999998 = 6 (mod 8) units along: 2 more off, then on from x = 2 to 6.
    let r = page("0 g 20 w [4 4] 0 d -4999998 40 m 5000000 40 l S\n");
    let red = |x: u32| r.pixmap.pixel(x, 40).unwrap().red();
    assert_eq!(
        [red(0), red(3), red(4), red(7), red(11)],
        [255, 0, 0, 255, 0]
    );
}

/// A dash too long to dash whole paints nothing where the stroke lies
/// wholly off the page.
#[test]
fn a_dash_too_long_to_dash_whole_paints_nothing_off_the_page() {
    let r = page("0 g 20 w [4 4] 0 d -4999998 400 m 5000000 400 l S\n");
    assert!(r.pixmap.pixels().iter().all(|p| p.red() == 255));
}
