//! Optional-content entries read the same whether a value is written in
//! place or behind an indirect reference (ISO 32000-1 §7.3.10; §8.11.2.2
//! Table 99 for the membership dictionary's `/Type`, `/OCGs`, `/P` and
//! `/VE`).
//!
//! Group 6 is OFF in the default configuration; every case below names it,
//! so the black square is hidden and the page stays white.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use pdfcer_model::document::Document;
use pdfcer_model::page_tree;
use pdfcer_render::{RenderOptions, render_page_with};

fn build(objects: &[(u32, String)]) -> Vec<u8> {
    let mut buf = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (num, body) in objects {
        offsets.push((*num, buf.len()));
        buf.extend_from_slice(format!("{num} 0 obj\n{body}\nendobj\n").as_bytes());
    }
    let xref_at = buf.len();
    let max = objects.iter().map(|(n, _)| *n).max().unwrap_or(0);
    buf.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", max + 1).as_bytes());
    for num in 1..=max {
        match offsets.iter().find(|(n, _)| *n == num) {
            Some((_, off)) => buf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes()),
            None => buf.extend_from_slice(b"0000000000 65535 f \n"),
        }
    }
    buf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n",
            max + 1
        )
        .as_bytes(),
    );
    buf
}

/// Whether the centre pixel is still white after `content` runs with
/// `/Properties << /M {membership} >>` and a form `/X` whose `/OC` is
/// `form_oc`; `extra` becomes objects 9 onward.
fn hidden(content: &str, membership: &str, form_oc: &str, extra: &[&str]) -> bool {
    let form = "0 g 0 0 100 100 re f";
    let mut objects = vec![
        (
            1,
            "<< /Type /Catalog /Pages 2 0 R /OCProperties << /OCGs [6 0 R] \
             /D << /OFF [6 0 R] >> >> >>"
                .to_owned(),
        ),
        (2, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned()),
        (
            3,
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Contents 4 0 R \
                 /Resources << /Properties << /M {membership} >> /XObject << /X 5 0 R >> >> >>"
            ),
        ),
        (
            4,
            format!(
                "<< /Length {} >>\nstream\n{content}\nendstream",
                content.len()
            ),
        ),
        (
            5,
            format!(
                "<< /Type /XObject /Subtype /Form /BBox [0 0 100 100] {form_oc} \
                 /Length {} >>\nstream\n{form}\nendstream",
                form.len()
            ),
        ),
        (6, "<< /Type /OCG /Name (Off) >>".to_owned()),
    ];
    for (i, body) in extra.iter().enumerate() {
        objects.push((9 + i as u32, (*body).to_owned()));
    }
    let doc = Document::from_bytes(build(&objects)).expect("fixture parses");
    let page = page_tree::pages(&doc).expect("page tree").remove(0);
    let r = render_page_with(&doc, &page, 1.0, &RenderOptions::default()).expect("render");
    r.pixmap.pixel(50, 50).expect("in page").demultiply().red() == 255
}

const MARKED: &str = "/OC /M BDC 0 g 0 0 100 100 re f EMC";

#[test]
fn the_control_shows_a_visible_membership() {
    assert!(!hidden(
        MARKED,
        "<< /Type /OCMD /OCGs [6 0 R] /P /AnyOff >>",
        "",
        &[]
    ));
    assert!(hidden(MARKED, "<< /Type /OCMD /OCGs [6 0 R] >>", "", &[]));
}

#[test]
fn a_membership_in_place_with_an_indirect_type_hides() {
    assert!(hidden(
        MARKED,
        "<< /Type 9 0 R /OCGs [6 0 R] >>",
        "",
        &["/OCMD"]
    ));
}

#[test]
fn a_referenced_membership_with_an_indirect_type_hides() {
    let ocmd = "<< /Type 10 0 R /OCGs [6 0 R] >>";
    assert!(hidden(MARKED, "9 0 R", "", &[ocmd, "/OCMD"]));
}

#[test]
fn indirect_membership_entries_are_read() {
    for (membership, extra) in [
        ("<< /Type /OCMD /OCGs 9 0 R >>", "[6 0 R]"),
        ("<< /Type /OCMD /OCGs [6 0 R] /P 9 0 R >>", "/AllOn"),
        ("<< /Type /OCMD /VE 9 0 R >>", "[/And 6 0 R]"),
    ] {
        assert!(hidden(MARKED, membership, "", &[extra]), "{membership}");
    }
}

#[test]
fn a_form_membership_with_an_indirect_type_hides() {
    let oc = "/OC << /Type 9 0 R /OCGs [6 0 R] >>";
    assert!(!hidden("/X Do", "<< >>", "", &[]));
    assert!(hidden("/X Do", "<< >>", oc, &["/OCMD"]));
}
