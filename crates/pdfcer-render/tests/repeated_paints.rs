//! Consecutive identical paints are skipped once the canvas stops changing
//! (Pass 966.0), with pixels identical to painting every one of them.
//!
//! The reference separates each repeat with `q Q`, which changes nothing on
//! the page but makes every paint run in full.

use pdfcer_model::document::Document;
use pdfcer_model::page_tree;
use pdfcer_render::RenderedPage;
use pdfcer_render::page_budget::MIN_COVERAGE;

fn pdf(side: u32, content: &str) -> Vec<u8> {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {side} {side}] \
             /Resources << /ExtGState << /G0 << /ca 0.3 /CA 0.2 >> >> >> \
             /Contents 4 0 R >>"
        ),
        format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ),
    ];
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(b"xref\n0 5\n0000000000 65535 f \n");
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!("trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
    );
    out
}

fn render(side: u32, content: &str) -> RenderedPage {
    let doc = Document::from_bytes(pdf(side, content)).expect("synthetic file parses");
    let pages = page_tree::pages(&doc).expect("page tree");
    pdfcer_render::render_page(&doc, &pages[0], 1.0).expect("renders")
}

/// `prefix`, then `paint` `count` times joined by `sep`, then a red square.
fn content(prefix: &str, paint: &str, count: usize, sep: &str) -> String {
    let body = vec![paint; count].join(sep);
    format!("{prefix}\n{body}\n1 0 0 rg 10 10 20 20 re f\n")
}

/// Every repeat run in full and the skipping run give the same pixels.
fn assert_same_as_painting_every_repeat(prefix: &str, paint: &str, count: usize) {
    let skipped = render(200, &content(prefix, paint, count, "\n"));
    let full = render(200, &content(prefix, paint, count, "\nq Q\n"));
    assert_eq!(skipped.diagnostics.content_truncated, 0);
    assert!(
        skipped.pixmap.data() == full.pixmap.data(),
        "{prefix} / {paint}: skipping repeats changed the pixels"
    );
}

#[test]
fn translucent_antialiased_strokes_match_painting_every_one() {
    assert_same_as_painting_every_repeat(
        "/G0 gs 0 0 1 RG 0.7 w",
        "13.3 7.1 m 187.9 151.4 l S",
        300,
    );
}

#[test]
fn opaque_curves_with_fill_and_stroke_match_painting_every_one() {
    assert_same_as_painting_every_repeat(
        "0 0.5 0 rg 1 0 1 RG 3 w 1 j",
        "20.5 20.5 m 180 40 60 190 150.2 150.7 c h B",
        200,
    );
}

#[test]
fn translucent_fills_under_a_clip_match_painting_every_one() {
    assert_same_as_painting_every_repeat(
        "40.3 40.3 100.4 90.1 re W n /G0 gs 0.2 0.4 0.6 rg",
        "10.5 30.25 160.5 30.5 re f*",
        300,
    );
}

#[test]
fn repeated_clips_still_clip() {
    // Each paint also clips, so none of them is skipped.
    assert_same_as_painting_every_repeat(
        "/G0 gs 0 0 0 rg",
        "20 20 150 150 re W f 30 30 m 190 190 l S",
        50,
    );
}

#[test]
fn identical_repeats_past_the_coverage_ceiling_still_draw_the_page() {
    // Full-page fills, more than the ceiling allows when each is charged.
    let side = 1000u32;
    let canvas = u64::from(side) * u64::from(side);
    let count = usize::try_from(MIN_COVERAGE.div_ceil(canvas) + 50).expect("fits");
    let p = render(
        side,
        &content("0.5 g", &format!("0 0 {side} {side} re f"), count, "\n"),
    );
    assert_eq!(p.diagnostics.content_truncated, 0);
    let px = p.pixmap.pixel(20, side - 20).expect("on the page");
    assert_eq!((px.red(), px.green(), px.blue()), (255, 0, 0));
}

#[test]
fn a_clip_inside_a_run_of_repeats_is_honoured() {
    let paint = "10.5 10.5 m 190.5 120.25 l S";
    let run = vec![paint; 200].join("\n");
    let body = format!("{run}\n60.5 60.5 80 80 re W {paint}\n{run}");
    let skipped = render(200, &format!("/G0 gs 0.6 w\n{body}\n"));
    let full = render(
        200,
        &format!("/G0 gs 0.6 w\n{}\n", body.replace('\n', "\nq Q\n")),
    );
    assert!(skipped.pixmap.data() == full.pixmap.data());
}
