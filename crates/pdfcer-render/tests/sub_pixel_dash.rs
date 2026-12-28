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
        (3, "<< /Type /Page /Parent 2 0 R /Contents 4 0 R >>"),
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
