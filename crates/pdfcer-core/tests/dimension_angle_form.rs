//! The polyline angle form (`/PolyLine` + `/PCMeasureKind /Angle`): read with
//! no sidecar, and written by pdfcer's own angular ce dimensions.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use pdfcer_core::dimension::{DEFAULT_GROUP_ID, DimensionKind};
use pdfcer_core::document::Document;
use pdfcer_core::edit::EditSession;
use pdfcer_core::object::{Name, Object};
use pdfcer_core::vector::Point;
use pdfcer_core::writer::SaveOptions;

fn pdf_with(annot: &str) -> Vec<u8> {
    let bodies = [
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 400] /Resources << >> /Annots [4 0 R] >>",
        annot,
    ];
    let mut buf = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in bodies.iter().enumerate() {
        offsets.push(buf.len());
        buf.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref_at = buf.len();
    buf.extend_from_slice(b"xref\n0 5\n0000000000 65535 f \n");
    for off in &offsets {
        buf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    buf.extend_from_slice(
        format!("trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n").as_bytes(),
    );
    buf
}

fn session(annot: &str) -> EditSession {
    EditSession::new(Document::from_bytes(pdf_with(annot)).unwrap())
}

/// Another writer's right angle, no sidecar: one angular ce dimension
/// reading 90 degrees, wired to the annotation.
#[test]
fn a_foreign_angle_reads_as_an_angular_ce_dimension() {
    let s = session(
        "<< /Type /Annot /Subtype /PolyLine /Rect [90 90 130 130] /PCMeasureKind /Angle \
         /Vertices [110 100 100 100 100 120 100 130] >>",
    );
    let model = s.dimension_model();
    let dims = model.dimensions();
    assert_eq!(dims.len(), 1);
    let DimensionKind::Angular { apex, radius, .. } = dims[0].kind else {
        panic!("not angular: {:?}", dims[0].kind)
    };
    assert_eq!(apex, Point::new(100.0, 100.0));
    assert!((radius - 30.0).abs() < 1e-9);
    assert_eq!(dims[0].annot.map(|id| id.num), Some(4));
    let shown = model.display(dims[0].id).unwrap().text;
    assert!(shown.contains("90"), "{shown}");
}

/// A plain polyline, or an angle form with two vertex pairs, is no dimension.
#[test]
fn a_plain_or_degenerate_polyline_reads_no_dimension() {
    for annot in [
        "<< /Type /Annot /Subtype /PolyLine /Rect [0 0 9 9] /Vertices [0 0 5 5 9 0] >>",
        "<< /Type /Annot /Subtype /PolyLine /Rect [0 0 9 9] /PCMeasureKind /Angle \
         /Vertices [0 0 5 5] >>",
    ] {
        assert_eq!(session(annot).dimension_model().dimensions().len(), 0);
    }
}

/// pdfcer's own angle saves in the angle form, without `/IT`, `/L` or
/// `/Measure`, and reopens as the one record it was.
#[test]
fn an_authored_angle_saves_in_the_angle_form() {
    let mut s = EditSession::new(
        Document::from_bytes(pdf_with(
            "<< /Type /Annot /Subtype /Square /Rect [0 0 1 1] >>",
        ))
        .unwrap(),
    );
    let kind = DimensionKind::Angular {
        apex: Point::new(200.0, 200.0),
        dir_a: Point::new(1.0, 0.0),
        dir_b: Point::new(0.0, 1.0),
        radius: 40.0,
        text_along: 0.0,
    };
    let (annot, id) = s.add_dimension(0, DEFAULT_GROUP_ID, kind).unwrap();
    let bytes = s.to_incremental_bytes(&SaveOptions::identity()).unwrap().0;
    let doc = Document::from_bytes(bytes.clone()).unwrap();
    let Object::Dict(d) = &doc.get(annot).unwrap().value else {
        panic!("not a dictionary")
    };
    assert_eq!(
        d.get(b"Subtype"),
        Some(&Object::Name(Name::from(b"PolyLine")))
    );
    assert_eq!(
        d.get(b"PCMeasureKind"),
        Some(&Object::Name(Name::from(b"Angle")))
    );
    for key in [&b"IT"[..], b"L", b"Measure"] {
        assert!(d.get(key).is_none(), "{}", String::from_utf8_lossy(key));
    }
    let reopened = EditSession::new(Document::from_bytes(bytes).unwrap());
    let model = reopened.dimension_model();
    assert_eq!(model.dimensions().len(), 1);
    assert!(model.dimension(id).unwrap().kind.is_angular());
}
