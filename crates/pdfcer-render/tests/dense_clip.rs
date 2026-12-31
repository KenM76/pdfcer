//! A clipping path dense enough for sample-counting coverage
//! (ISO 32000-2 §8.5.4) covers exactly the pixels the same path paints as
//! a fill (§8.5.3.3), so a clipped fill and a plain fill agree at the edge.

use pdfcer_model::document::Document;
use pdfcer_model::page_tree;

const SIDE: usize = 100;

/// A one-page PDF whose content is `content`.
fn pdf(content: &str) -> Vec<u8> {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {SIDE} {SIDE}] /Contents 4 0 R >>"),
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

/// A diamond centred on the page, each side split into `per_side` segments.
fn diamond(per_side: usize) -> String {
    let corners = [
        (50.0, 10.0),
        (90.0, 50.0),
        (50.0, 90.0),
        (10.0, 50.0),
        (50.0, 10.0),
    ];
    let mut s = String::from("50 10 m\n");
    for w in corners.windows(2) {
        let ((x0, y0), (x1, y1)) = (w[0], w[1]);
        for i in 1..=per_side {
            let t = i as f64 / per_side as f64;
            s.push_str(&format!(
                "{:.4} {:.4} l\n",
                x0 + (x1 - x0) * t,
                y0 + (y1 - y0) * t
            ));
        }
    }
    s
}

/// The green channel of the scale-1 render: 0 where red is fully painted.
fn green(content: &str) -> Vec<u8> {
    let doc = Document::from_bytes(pdf(content)).expect("synthetic file parses");
    let pages = page_tree::pages(&doc).expect("page tree");
    let page = pdfcer_render::render_page(&doc, &pages[0], 1.0).expect("renders");
    page.pixmap.pixels().iter().map(|p| p.green()).collect()
}

#[test]
fn a_dense_clip_covers_what_the_same_dense_fill_paints() {
    // 4 × 70 000 points: past the 2^18 dense-path threshold.
    let path = diamond(70_000);
    let filled = green(&format!("1 0 0 rg {path}h f"));
    let clipped = green(&format!("{path}h W n 1 0 0 rg 0 0 {SIDE} {SIDE} re f"));
    assert_eq!(filled.len(), SIDE * SIDE);
    let partial = filled.iter().filter(|&&g| g > 0 && g < 255).count();
    assert!(partial > 0, "the diamond's edge must be antialiased");
    let differing = filled.iter().zip(&clipped).filter(|(a, b)| a != b).count();
    assert_eq!(differing, 0, "{differing} pixels differ");
}
