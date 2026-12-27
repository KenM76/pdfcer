//! `TransformOptions::scale_stroke_width` (pdfcer-gui request G344): resize
//! content and keep its drawn line weight.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use pdfcer_core::edit::EditSession;
use pdfcer_core::vector::{
    Matrix, NoXObjects, TransformOptions, VectorObject, decompose, plan_transform_many,
};
use pdfcer_model::content::ContentStream;
use pdfcer_model::document::Document;
use pdfcer_model::writer::SaveOptions;

/// A one-page PDF drawing `content`, with a form XObject `/Fm1` that strokes
/// a square.
fn pdf(content: &str) -> Vec<u8> {
    let form = "0 0 10 10 re S";
    let bodies = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R \
         /Resources << /XObject << /Fm1 5 0 R >> >> >>"
            .to_owned(),
        format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len() + 1
        ),
        format!(
            "<< /Type /XObject /Subtype /Form /BBox [0 0 10 10] /Length {} >>\nstream\n{form}\nendstream",
            form.len() + 1
        ),
    ];
    let mut buf = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in bodies.iter().enumerate() {
        offsets.push(buf.len());
        buf.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref_at = buf.len();
    let size = bodies.len() + 1;
    buf.extend_from_slice(format!("xref\n0 {size}\n0000000000 65535 f \n").as_bytes());
    for off in &offsets {
        buf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    buf.extend_from_slice(
        format!("trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n")
            .as_bytes(),
    );
    buf
}

fn keep() -> TransformOptions {
    TransformOptions::default().with_scale_stroke_width(false)
}

fn plan(src: &str, m: Matrix, opts: TransformOptions) -> String {
    let cs = ContentStream::parse(src.as_bytes().to_vec()).unwrap();
    let model = decompose(&cs, Matrix::IDENTITY, &NoXObjects);
    let refs: Vec<_> = model.objects.iter().collect();
    String::from_utf8(plan_transform_many(&cs, &refs, m, opts).unwrap().content).unwrap()
}

fn path(src: &str) -> pdfcer_core::vector::PathObject {
    let cs = ContentStream::parse(src.as_bytes().to_vec()).unwrap();
    match decompose(&cs, Matrix::IDENTITY, &NoXObjects)
        .objects
        .remove(0)
    {
        VectorObject::Path(p) => p,
        other => panic!("not a path: {other:?}"),
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

#[test]
fn a_non_uniform_scale_keeps_the_stroke_width_and_dash() {
    let src = "5 w [3 2] 0 d 0 0 10 10 re S";
    let out = plan(src, Matrix::scale(3.0, 1.0), keep());
    assert!(!out.contains(" cm"), "no cm wrap: {out}");
    let p = path(&out);
    assert!(close(p.line_width, 5.0), "{out}");
    assert_eq!(p.dash.array, vec![3.0, 2.0], "{out}");
    assert!(close(p.page_bbox.max.x - p.page_bbox.min.x, 30.0), "{p:?}");
    assert!(close(p.page_bbox.max.y - p.page_bbox.min.y, 10.0), "{p:?}");
}

#[test]
fn a_rotated_rectangle_is_respelled_as_four_segments() {
    let src = "2 w 0 0 10 20 re S";
    let out = plan(
        src,
        Matrix::rotate(30f64.to_radians()).post_concat(Matrix::scale(2.0, 2.0)),
        keep(),
    );
    assert!(!out.contains(" cm") && !out.contains(" re"), "{out}");
    assert!(out.contains(" h"), "closed: {out}");
    assert!(close(path(&out).line_width, 2.0), "{out}");
}

#[test]
fn a_rewrite_under_a_producer_ctm_still_lands_in_page_space() {
    // `re` drawn under a doubled CTM covers page 0..20; a 2x page-space
    // scale about the origin must cover 0..40, with the weight still 1 user
    // unit (2 page units).
    let src = "q 2 0 0 2 0 0 cm 1 w 0 0 10 10 re S Q";
    let out = plan(src, Matrix::scale(2.0, 2.0), keep());
    assert!(
        out.matches(" cm").count() == 1,
        "only the producer's cm: {out}"
    );
    let p = path(&out);
    assert!(close(p.line_width, 1.0));
    assert!(close(p.page_bbox.max.x, 40.0), "{p:?}");
}

#[test]
fn the_default_still_scales_the_stroke() {
    let out = plan(
        "5 w 0 0 10 10 re S",
        Matrix::scale(3.0, 1.0),
        TransformOptions::default(),
    );
    assert!(out.contains(" cm"), "{out}");
    assert!(TransformOptions::default().scale_stroke_width);
}

#[test]
fn a_rotation_or_move_keeps_the_cm_wrap_because_no_length_changes() {
    let out = plan("5 w 0 0 10 10 re S", Matrix::rotate(1.0), keep());
    assert!(out.contains(" cm"), "{out}");
}

#[test]
fn the_session_verb_keeps_the_weight_through_save_and_reports_nothing() {
    let mut s = EditSession::new(Document::from_bytes(pdf("4 w 10 10 20 20 re S")).unwrap());
    let out = s
        .objects_mut()
        .transform_objects(0, &[0], Matrix::scale(2.0, 1.0), keep())
        .unwrap();
    assert!(out.stroke_width_changed.is_empty(), "{out:?}");
    let bytes = s.to_incremental_bytes(&SaveOptions::identity()).unwrap().0;
    let mut r = EditSession::new(Document::from_bytes(bytes).unwrap());
    match &r.objects_mut().page_objects(0).unwrap().objects[0] {
        VectorObject::Path(p) => {
            assert!(close(p.line_width, 4.0));
            assert_eq!(
                p.ctm,
                Matrix::IDENTITY,
                "no cm wrap scales the drawn weight"
            );
            assert!(close(p.page_bbox.max.x - p.page_bbox.min.x, 40.0), "{p:?}");
        }
        other => panic!("{other:?}"),
    }
    s.history_mut().undo().unwrap();
}

#[test]
fn a_form_xobject_cannot_keep_its_weight_and_is_reported() {
    let content = "1 w 0 0 5 5 re S\nq 1 0 0 1 100 100 cm /Fm1 Do Q";
    let mut s = EditSession::new(Document::from_bytes(pdf(content)).unwrap());
    let out = s
        .objects_mut()
        .transform_objects(0, &[0, 1], Matrix::scale(2.0, 3.0), keep())
        .unwrap();
    assert_eq!(out.stroke_width_changed, vec![1], "{out:?}");
    assert!(
        out.disclosures.iter().any(|d| d.contains("line weight")),
        "{out:?}"
    );

    // The same call with stroke scaling reports nothing.
    s.history_mut().undo().unwrap();
    let out = s
        .objects_mut()
        .transform_objects(
            0,
            &[0, 1],
            Matrix::scale(2.0, 3.0),
            TransformOptions::default(),
        )
        .unwrap();
    assert!(out.stroke_width_changed.is_empty());
}

#[test]
fn the_preview_reports_what_the_verb_would() {
    let content = "q 1 0 0 1 100 100 cm /Fm1 Do Q";
    let s = EditSession::new(Document::from_bytes(pdf(content)).unwrap());
    let out = s
        .objects()
        .transform_preview(0, &[0], Matrix::scale(2.0, 2.0), keep())
        .unwrap();
    assert_eq!(out.stroke_width_changed, vec![0]);
}
