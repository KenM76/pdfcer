//! One filled path whose hundreds of thousands of edges all cross one
//! another is drawn in time proportional to its crossings, and exactly:
//! strips that share an edge come out solid, and a contour written twice
//! counts once (non-zero winding rule, ISO 32000-2 §8.5.3.3).

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use pdfcer_model::document::Document;
use pdfcer_model::page_tree;

/// Far above what the fill takes; far below what sorting the crossing
/// edges on every scanline takes.
const BOUND: Duration = Duration::from_secs(60);

/// Needles from the left edge to the right, each a sliver 0.00001 pt
/// thick, all crossing at the centre of a 64 pt page.
const NEEDLES: usize = 90_000;

fn page(content: &str) -> Vec<u8> {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 64 64] /Contents 4 0 R >>".to_string(),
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

/// The needles, then sixteen touching 1 pt strips over x = 8..24,
/// y = 4..12 (device rows 52..60), the first of them written twice.
fn tangle() -> String {
    let mut s = String::from("0 0 1 rg\n");
    for i in 0..NEEDLES {
        #[allow(clippy::cast_precision_loss)] // a small count
        let y = 64.0 * (i as f64 + 0.5) / NEEDLES as f64;
        let _ = writeln!(
            s,
            "0 {y:.5} m 64 {:.5} l 64 {:.5} l h",
            64.0 - y,
            64.00001 - y
        );
    }
    for x in 8..24 {
        let _ = writeln!(s, "{x} 4 1 8 re");
    }
    s.push_str("8 4 1 8 re\nf\n");
    s
}

#[test]
fn the_tangle_is_filled_whole_within_the_bound() {
    let doc = Document::from_bytes(page(&tangle())).expect("synthetic file parses");
    let pages = page_tree::pages(&doc).expect("page tree");
    let start = Instant::now();
    let p = pdfcer_render::render_page(&doc, &pages[0], 1.0).expect("renders");
    let took = start.elapsed();
    assert!(took < BOUND, "took {took:?}");
    for y in 53..59 {
        for x in 8..24 {
            let px = p.pixmap.pixel(x, y).expect("on the page");
            assert_eq!(
                (px.red(), px.green(), px.blue()),
                (0, 0, 255),
                "strips that touch are solid at ({x}, {y})"
            );
        }
    }
    let px = p.pixmap.pixel(40, 6).expect("on the page");
    assert!(
        px.red() > 128 && px.blue() == 255,
        "slivers far thinner than a pixel leave it mostly paper: {px:?}"
    );
}
