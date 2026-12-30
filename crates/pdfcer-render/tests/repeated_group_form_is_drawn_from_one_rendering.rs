//! A transparency-group form drawn many times with identical inputs is
//! rendered once and reused, so a deep self-similar page is drawn whole
//! instead of being cut by the nested-paint budget, and the reuse is
//! disclosed.

use pdfcer_model::document::Document;
use pdfcer_model::page_tree;
use pdfcer_render::RenderedPage;

const NOTE: &str =
    "ContentApproximated(repeated transparency group drawn from one rendering of it)";

fn pdf(objects: &[String]) -> Vec<u8> {
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
    );
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    out
}

fn stream(dict: &str, data: &str) -> String {
    format!(
        "<< {dict} /Length {} >>\nstream\n{data}\nendstream",
        data.len()
    )
}

/// `levels` isolated-group forms on a 64 pt page: each draws the next one
/// twice, the second time 1 pt to the right, and the last fills a 10 pt
/// wide bar at x = 2. The 2^(levels-1) leaf paints together cover
/// x = 2 .. 11 + levels.
fn shifting_groups(levels: usize) -> Vec<u8> {
    const HEAD: &str = "/Type /XObject /Subtype /Form /BBox [0 0 64 64] \
                        /Group << /S /Transparency /I true /CS /DeviceRGB >>";
    let first = 4;
    let mut objs = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 64 64] \
             /Resources << /XObject << /Fm {first} 0 R >> >> /Contents {} 0 R >>",
            first + levels
        ),
    ];
    for i in 0..levels {
        objs.push(if i + 1 == levels {
            stream(HEAD, "0 0 1 rg 2 16 10 32 re f")
        } else {
            stream(
                &format!(
                    "{HEAD} /Resources << /XObject << /Fm {} 0 R >> >>",
                    first + i + 1
                ),
                "/Fm Do q 1 0 0 1 1 0 cm /Fm Do Q",
            )
        });
    }
    objs.push(stream("", "/Fm Do"));
    pdf(&objs)
}

fn render(bytes: Vec<u8>) -> RenderedPage {
    let doc = Document::from_bytes(bytes).expect("synthetic file parses");
    let pages = page_tree::pages(&doc).expect("page tree");
    pdfcer_render::render_page(&doc, &pages[0], 1.0).expect("renders")
}

fn blue(p: &RenderedPage, x: u32) -> bool {
    let px = p.pixmap.pixel(x, 32).expect("on the page");
    (px.red(), px.green(), px.blue()) == (0, 0, 255)
}

#[test]
fn a_deep_repeating_page_is_drawn_whole_and_says_how() {
    // 2^23 leaf paints: the nested-paint budget would stop after the
    // deepest few levels' shifts, leaving the right of the bar unpainted.
    let p = render(shifting_groups(24));
    assert_eq!(p.diagnostics.content_truncated, 0, "nothing may be cut");
    assert!(
        (2..35).all(|x| blue(&p, x)),
        "the whole bar must be painted"
    );
    assert!(!blue(&p, 36) && !blue(&p, 1));
    assert!(p.diagnostics.content_approximated > 0);
    assert!(
        p.diagnostics.sample_ops.iter().any(|n| n == NOTE),
        "the reuse must be disclosed: {:?}",
        p.diagnostics.sample_ops
    );
}

#[test]
fn a_small_page_is_drawn_directly() {
    let p = render(shifting_groups(5));
    assert_eq!(p.diagnostics.content_approximated, 0);
    assert!(!p.diagnostics.sample_ops.iter().any(|n| n == NOTE));
    assert!((2..16).all(|x| blue(&p, x)) && !blue(&p, 17));
}
