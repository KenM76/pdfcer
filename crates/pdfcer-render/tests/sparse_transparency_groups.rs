//! Transparency groups whose `/BBox` spans the page but which paint a few
//! pixels (ISO 32000-2 §11.4.4–§11.4.5): each is composited over its own
//! ink only, and its buffer, reused by the next group, carries none of it.

use pdfcer_model::document::Document;
use pdfcer_model::page_tree;

/// Page 100×100 under `/ca .5`; forms 5 and 6 are page-sized groups
/// painting red at 10..20 and blue at 70..80, form 7 one painting nothing.
fn pdf(content: &str) -> Vec<u8> {
    let form = |body: &str| {
        format!(
            "<< /Type /XObject /Subtype /Form /BBox [0 0 100 100] \
             /Group << /S /Transparency >> /Length {} >>\nstream\n{body}\nendstream",
            body.len()
        )
    };
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Resources << \
         /ExtGState << /H << /ca .5 /CA .5 >> >> \
         /XObject << /A 5 0 R /B 6 0 R /E 7 0 R >> >> /Contents 4 0 R >>"
            .to_string(),
        format!(
            "<< /Length {} >>\nstream\n/H gs {content}\nendstream",
            content.len() + 6
        ),
        form("1 0 0 rg 10 10 10 10 re f"),
        form("0 0 1 rg 70 70 10 10 re f"),
        form(""),
    ];
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(b"xref\n0 8\n0000000000 65535 f \n");
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!("trailer\n<< /Size 8 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
    );
    out
}

/// The RGBA of the scale-1 render at PDF points (15, 15) and (75, 75).
fn probe(content: &str) -> [[u8; 4]; 2] {
    let doc = Document::from_bytes(pdf(content)).expect("synthetic file parses");
    let pages = page_tree::pages(&doc).expect("page tree");
    let p = pdfcer_render::render_page(&doc, &pages[0], 1.0).expect("renders");
    [(15, 15), (75, 75)].map(|(x, y)| {
        let px = p.pixmap.pixel(x, 100 - y).expect("on the page");
        [px.red(), px.green(), px.blue(), px.alpha()]
    })
}

#[test]
fn a_reused_group_buffer_carries_no_ink_from_the_group_before() {
    let alone = probe("/A Do");
    let followed = probe("/A Do /B Do /B Do /B Do");
    assert_eq!(followed[0], alone[0], "red composited once, not again by B");
    let blue = probe("/B Do");
    assert_ne!(followed[1], blue[1], "B's ink accumulates over itself");
    assert!(followed[1][2] > followed[1][0], "B paints blue");
}

#[test]
fn a_group_that_paints_nothing_leaves_the_page_as_it_was() {
    assert_eq!(probe("/A Do /E Do /E Do"), probe("/A Do"));
}
