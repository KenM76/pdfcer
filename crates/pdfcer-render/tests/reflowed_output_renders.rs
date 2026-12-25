//! The R59 render-fidelity gate on reflowed output: `pdfcer-core`'s
//! within-block reflow re-emits a paragraph at new per-line origins and
//! breaks (justified lines via `TJ` slack), and the result must render with
//! valid operators, real glyphs, and a justified full line's ink reaching
//! the wrap box's right margin. The renderer reads the same §9.4.4 advance
//! model the reflow emitted against, so agreement here checks the emitted
//! `Tm`/`TJ`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use pdfcer_core::text_edit::{BlockAlignment, ReflowRequest, apply_reflow};
use pdfcer_model::document::Document;
use pdfcer_model::page_tree;
use pdfcer_render::{Diagnostics, render_page};
use tiny_skia::Pixmap;

/// A one-page 100x100 document whose `/F1` is a non-embedded Helvetica.
fn helvetica_page(content: &str) -> Document {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 100 100] >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /Contents 4 0 R \
          /Resources << /Font << /F1 5 0 R >> >> >>"
            .to_owned(),
        format!(
            "<< /Length {} >>\nstream\n{content}endstream",
            content.len()
        ),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
    ];
    let mut pdf = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref = pdf.len();
    pdf.extend_from_slice(b"xref\n0 6\n0000000000 65535 f \n");
    for o in offsets {
        pdf.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!("trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
    );
    Document::from_bytes(pdf).unwrap()
}

/// Bounding box `(min_x, min_y, max_x, max_y)` of every non-white pixel.
fn ink_bbox(pm: &Pixmap) -> Option<(u32, u32, u32, u32)> {
    let mut bbox: Option<(u32, u32, u32, u32)> = None;
    for y in 0..pm.height() {
        for x in 0..pm.width() {
            let p = pm.pixel(x, y).unwrap();
            if (p.red(), p.green(), p.blue()) != (255, 255, 255) {
                bbox = Some(match bbox {
                    None => (x, y, x, y),
                    Some((x0, y0, x1, y1)) => (x0.min(x), y0.min(y), x1.max(x), y1.max(y)),
                });
            }
        }
    }
    bbox
}

/// Reflow `content` (one Helvetica block) at `width`/`align`, then render
/// the output at scale 1 (device x = user x) and return its ink bbox.
fn reflow_then_render(
    content: &str,
    width: f64,
    align: Option<BlockAlignment>,
) -> ((u32, u32, u32, u32), Diagnostics) {
    let doc = helvetica_page(content);
    let req = ReflowRequest::new()
        .with_wrap_width(width)
        .with_alignment_opt(align);
    let out = apply_reflow(&doc, 0, 0, &req).expect("reflow applies");
    let doc2 = Document::from_bytes(out.bytes).expect("reflowed output loads");
    let pages = page_tree::pages(&doc2).expect("pages");
    let rendered = render_page(&doc2, &pages[0], 1.0).expect("reflowed page renders");
    let bbox = ink_bbox(&rendered.pixmap).expect("reflowed page is not blank");
    (bbox, rendered.diagnostics)
}

#[test]
fn reflowed_page_renders_faithfully_no_unknown_ops() {
    let ((x0, _, x1, _), diag) = reflow_then_render(
        "BT /F1 10 Tf 5 80 Td (aa bb) Tj ET\n\
         BT /F1 10 Tf 5 70 Td (cc dd) Tj ET\n\
         BT /F1 10 Tf 5 60 Td (ee) Tj ET\n",
        90.0,
        None,
    );
    assert_eq!(diag.unknown_ops, 0, "every emitted operator is valid");
    assert!(
        diag.glyphs_substituted >= 1,
        "real glyphs painted (R20 counts)"
    );
    assert!(x1 > x0, "ink has horizontal extent");
}

#[test]
fn justified_reflow_ink_reaches_the_box_right_margin() {
    // "aa bb cc dd" (~51.7 pt) fills a 60 pt first line; "end" overflows to
    // a short second line. Justified, the first line's ink reaches the box's
    // right margin: llx 5 + width 60 = device x 65, less the face's right
    // sidebearing.
    let ((_, _, x1, _), diag) = reflow_then_render(
        "BT /F1 10 Tf 5 80 Td (aa bb) Tj ET\n\
         BT /F1 10 Tf 5 70 Td (cc dd end) Tj ET\n",
        60.0,
        Some(BlockAlignment::Justified),
    );
    assert_eq!(diag.unknown_ops, 0);
    assert!(
        (61..=67).contains(&x1),
        "justified ink right edge {x1} should reach the ~65px box margin"
    );
}
