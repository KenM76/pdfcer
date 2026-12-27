//! `scale_pages` and `/Redact` marks (ISO 32000-2 §12.5.6.23): a mark moves
//! and scales with the content whatever its `/F`, and one whose area cannot
//! be mapped in full refuses the whole scale.

use pdfcer_core::edit::{EditError, EditSession};
use pdfcer_core::pageops::{ScaleRefusal, ScaleRequest};
use pdfcer_model::document::Document;
use pdfcer_model::graph::ObjectGraph as _;
use pdfcer_model::object::Object;

const GOOD_QUADS: &str = "[100 200 200 200 100 100 200 100]";

fn build_pdf(bodies: &[String]) -> Vec<u8> {
    let mut buf = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in bodies.iter().enumerate() {
        offsets.push(buf.len());
        buf.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref_at = buf.len();
    let size = bodies.len() + 1;
    buf.extend_from_slice(format!("xref\n0 {size}\n0000000000 65535 f\r\n").as_bytes());
    for off in &offsets {
        buf.extend_from_slice(format!("{off:010} 00000 n\r\n").as_bytes());
    }
    buf.extend_from_slice(
        format!("trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n")
            .as_bytes(),
    );
    buf
}

/// A Letter page with one annotation dictionary body.
fn page_with(annot: &str) -> EditSession {
    EditSession::new(
        Document::from_bytes(build_pdf(&[
            "<< /Type /Catalog /Pages 2 0 R >>".into(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Annots [4 0 R] >>".into(),
            annot.into(),
        ]))
        .unwrap(),
    )
}

fn redact(extra: &str) -> String {
    format!("<< /Type /Annot /Subtype /Redact {extra} >>")
}

fn numbers(s: &EditSession, key: &[u8]) -> Vec<f64> {
    let g = s.graph();
    let page = g.resolved(pdfcer_model::object::ObjId::new(3, 0));
    let annots = page.as_dict().unwrap().get(b"Annots").unwrap();
    let first = g.resolve(annots).as_array().unwrap()[0].clone();
    let annot = g.resolve(&first);
    match g.resolve(annot.as_dict().unwrap().get(key).unwrap()) {
        Object::Array(items) => items
            .iter()
            .map(|o| g.resolve(o).as_number().unwrap())
            .collect(),
        other => panic!("not an array: {other:?}"),
    }
}

#[test]
fn a_redaction_whose_area_cannot_move_in_full_refuses_the_whole_scale() {
    for quads in [
        "(not numbers)",
        "[100 200 200 200 100 100 200]",
        "[100 200 200 200 100 100 200000000000000000000000000000000000000.0 100]",
    ] {
        let mut s = page_with(&redact(&format!(
            "/Rect [100 100 200 200] /QuadPoints {quads}"
        )));
        let err = s
            .page_ops_mut()
            .scale_pages(&[0], &ScaleRequest::new(1224.0, 1584.0))
            .unwrap_err();
        assert!(
            matches!(
                err,
                EditError::ScaleRefused(ScaleRefusal::Redaction { page_index: 0 })
            ),
            "{quads}: {err:?}"
        );
        assert!(err.to_string().contains("page 1 has a redaction mark"));
        assert!(!s.history().is_modified(), "{quads}: nothing was written");
        assert_eq!(s.pages().unwrap()[0].media_box.width(), 612.0);
    }
}

#[test]
fn a_redaction_whose_rect_overflows_refuses() {
    let mut s = page_with(&redact(
        "/Rect [100 100 200000000000000000000000000000000000000.0 200]",
    ));
    let err = s
        .page_ops_mut()
        .scale_pages(&[0], &ScaleRequest::new(1224.0, 1584.0))
        .unwrap_err();
    assert!(
        matches!(err, EditError::ScaleRefused(ScaleRefusal::Redaction { .. })),
        "{err:?}"
    );
    assert!(!s.history().is_modified());
}

#[test]
fn a_redaction_with_good_numbers_scales_and_its_quads_follow_the_content() {
    let mut s = page_with(&redact(&format!(
        "/Rect [100 100 200 200] /QuadPoints {GOOD_QUADS}"
    )));
    s.page_ops_mut()
        .scale_pages(&[0], &ScaleRequest::new(1224.0, 1584.0))
        .unwrap();
    assert_eq!(numbers(&s, b"Rect"), [200.0, 200.0, 400.0, 400.0]);
    assert_eq!(
        numbers(&s, b"QuadPoints"),
        [200.0, 400.0, 400.0, 400.0, 200.0, 200.0, 400.0, 200.0]
    );
}

#[test]
fn a_no_zoom_redaction_scales_with_the_content() {
    let mut s = page_with(&redact(&format!(
        "/F 8 /Rect [100 100 200 200] /QuadPoints {GOOD_QUADS}"
    )));
    s.page_ops_mut()
        .scale_pages(&[0], &ScaleRequest::new(1224.0, 1584.0))
        .unwrap();
    assert_eq!(numbers(&s, b"Rect"), [200.0, 200.0, 400.0, 400.0]);
    assert_eq!(
        numbers(&s, b"QuadPoints"),
        [200.0, 400.0, 400.0, 400.0, 200.0, 200.0, 400.0, 200.0]
    );
}

#[test]
fn another_no_zoom_annotation_keeps_its_size() {
    let mut s = page_with("<< /Type /Annot /Subtype /Square /F 8 /Rect [100 100 200 200] >>");
    s.page_ops_mut()
        .scale_pages(&[0], &ScaleRequest::new(1224.0, 1584.0))
        .unwrap();
    let r = numbers(&s, b"Rect");
    assert_eq!(r[2] - r[0], 100.0);
    assert_eq!(r[3] - r[1], 100.0);
}
