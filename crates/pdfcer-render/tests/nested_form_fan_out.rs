//! A form XObject drawn thousands of times four forms deep is drawn every
//! time under the default limits, and a limit the operator sets that cuts
//! the fan-out short says so (ARCHITECTURE.md §10.1).
//!
//! The page runs form A once; A draws B `ROWS` times, B draws C `COLS`
//! times, and C draws D, a 1 x 1 black square, once per cell of its
//! `W` x `H` tile, so every pixel of the page is one copy of D.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use pdfcer_model::document::Document;
use pdfcer_model::page_tree;
use pdfcer_render::{RenderLimits, RenderOptions, RenderedPage, render_page_with};

const ROWS: u32 = 4;
const COLS: u32 = 6;
const H: u32 = 10;
const W: u32 = 15;

fn form(bbox: (u32, u32), next: u32, body: &str) -> String {
    format!(
        "<< /Type /XObject /Subtype /Form /BBox [0 0 {} {}] \
         /Resources << /XObject << /N {next} 0 R >> >> /Length {} >>\nstream\n{body}\nendstream",
        bbox.0,
        bbox.1,
        body.len()
    )
}

fn copies(offsets: impl Iterator<Item = (u32, u32)>) -> String {
    offsets
        .map(|(x, y)| format!("q 1 0 0 1 {x} {y} cm /N Do Q"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn fan_out() -> Vec<u8> {
    let (width, height) = (COLS * W, ROWS * H);
    let square = "0 g 0 0 1 1 re f";
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {width} {height}] /Contents 4 0 R \
             /Resources << /XObject << /N 5 0 R >> >> >>"
        ),
        "<< /Length 5 >>\nstream\n/N Do\nendstream".to_owned(),
        form((width, height), 6, &copies((0..ROWS).map(|r| (0, r * H)))),
        form((width, H), 7, &copies((0..COLS).map(|c| (c * W, 0)))),
        form(
            (W, H),
            8,
            &copies((0..H).flat_map(|y| (0..W).map(move |x| (x, y)))),
        ),
        format!(
            "<< /Type /XObject /Subtype /Form /BBox [0 0 1 1] /Length {} >>\nstream\n{square}\nendstream",
            square.len()
        ),
    ];
    let mut buf = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(buf.len());
        buf.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref_at = buf.len();
    let n = objects.len() + 1;
    buf.extend_from_slice(format!("xref\n0 {n}\n0000000000 65535 f \n").as_bytes());
    for off in offsets {
        buf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    buf.extend_from_slice(
        format!("trailer\n<< /Size {n} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n").as_bytes(),
    );
    buf
}

fn render(limits: RenderLimits) -> RenderedPage {
    let doc = Document::from_bytes(fan_out()).expect("fixture parses");
    let p = page_tree::pages(&doc).expect("page tree").remove(0);
    let opts = RenderOptions::default().with_render_limits(limits);
    render_page_with(&doc, &p, 1.0, &opts).expect("render")
}

fn unpainted(r: &RenderedPage) -> usize {
    r.pixmap
        .pixels()
        .iter()
        .filter(|px| px.demultiply().red() > 128)
        .count()
}

fn noted(r: &RenderedPage, needle: &str) -> bool {
    format!("{:?}", r.diagnostics).contains(needle)
}

#[test]
fn every_copy_is_drawn_under_the_default_limits() {
    let r = render(RenderLimits::default());
    assert_eq!(unpainted(&r), 0);
    assert_eq!(r.diagnostics.content_truncated, 0);
}

#[test]
fn a_count_the_operator_sets_cuts_the_fan_out_and_says_so() {
    let copies = u64::from(ROWS * COLS * H * W);
    let r = render(RenderLimits::default().with_max_nested_paints(Some(copies / 2)));
    assert!(unpainted(&r) > 0);
    assert!(r.diagnostics.content_truncated > 0);
    assert!(noted(&r, "nested paints past"), "{:?}", r.diagnostics);
}

#[test]
fn spent_nested_work_cuts_the_fan_out_and_says_so() {
    let r = render(RenderLimits::default().with_max_nested_work(Some(1 << 20)));
    assert!(unpainted(&r) > 0);
    assert!(r.diagnostics.content_truncated > 0);
    assert!(noted(&r, "nested work past"), "{:?}", r.diagnostics);
    assert!(r.diagnostics.limits_reached.contains("max_nested_work"));
}
