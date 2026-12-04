//! Annotation forms that read as ce dimensions with no sidecar: the polyline
//! angle form (`/PolyLine` + `/PCMeasureKind /Angle`) and the circular `/Line`
//! (`/Subj (Radius)` / `(Diameter)`), plus centre lines and marks tagged
//! `/PCMeasureKind`, each also written by pdfcer.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use pdfcer_core::dimension::{DEFAULT_GROUP_ID, DimensionKind, FitCircle};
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
    let model = s.dimensions().dimension_model();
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
        assert_eq!(
            session(annot)
                .dimensions()
                .dimension_model()
                .dimensions()
                .len(),
            0
        );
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
    let (annot, id) = s
        .dimensions_mut()
        .add_dimension(0, DEFAULT_GROUP_ID, kind)
        .unwrap();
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
    let model = reopened.dimensions().dimension_model();
    assert_eq!(model.dimensions().len(), 1);
    assert!(model.dimension(id).unwrap().kind.is_angular());
}

/// Another writer's radius with rim picks and no sidecar: one circular ce
/// dimension of the refitted circle, captioned with the `R` prefix.
#[test]
fn a_foreign_radius_reads_as_a_circular_ce_dimension() {
    let s = session(
        "<< /Type /Annot /Subtype /Line /IT /LineDimension /Subj (Radius) \
         /Rect [150 290 250 350] /L [200 300 240 300] \
         /PCMeasurePoints [240 300 200 340 160 300 228.2843 328.2843] >>",
    );
    let model = s.dimensions().dimension_model();
    let dims = model.dimensions();
    assert_eq!(dims.len(), 1);
    let DimensionKind::Circular {
        ref fit,
        show_diameter,
        ..
    } = dims[0].kind
    else {
        panic!("not circular: {:?}", dims[0].kind)
    };
    assert!(!show_diameter);
    assert!((fit.radius - 40.0).abs() < 1e-3, "{fit:?}");
    assert_eq!(dims[0].annot.map(|id| id.num), Some(4));
    let shown = model.display(dims[0].id).unwrap().text;
    assert!(shown.starts_with("40.00"), "{shown}");
    assert_eq!(dims[0].kind.caption_prefix(), "R ");
}

/// A `/Line` dimension with another subject, or a radius whose picks fit no
/// circle, is not adopted as circular.
#[test]
fn a_plain_or_collinear_line_dimension_reads_no_circle() {
    for annot in [
        "<< /Type /Annot /Subtype /Line /IT /LineDimension /Subj (Length) \
         /Rect [0 0 50 50] /L [0 0 30 40] >>",
        "<< /Type /Annot /Subtype /Line /IT /LineDimension /Subj (Radius) \
         /Rect [0 0 50 50] /L [0 0 30 40] /PCMeasurePoints [0 0 1 0 2 0] >>",
    ] {
        let model = session(annot).dimensions().dimension_model();
        assert!(
            model
                .dimensions()
                .iter()
                .all(|d| !matches!(d.kind, DimensionKind::Circular { .. }))
        );
    }
}

/// pdfcer's own diameter saves `/Subj (Diameter)` and an `Ø` caption, and its
/// `/L` alone recovers the circle.
#[test]
fn an_authored_diameter_names_itself_in_subj() {
    let mut s = EditSession::new(
        Document::from_bytes(pdf_with(
            "<< /Type /Annot /Subtype /Square /Rect [0 0 1 1] >>",
        ))
        .unwrap(),
    );
    let kind = DimensionKind::Circular {
        fit: FitCircle {
            center: Point::new(200.0, 200.0),
            radius: 30.0,
            residual: 0.0,
        },
        show_diameter: true,
        show_circle: true,
        leader_angle: 45.0,
        text_distance: None,
        centre_mark: None,
    };
    let (annot, _) = s
        .dimensions_mut()
        .add_dimension(0, DEFAULT_GROUP_ID, kind)
        .unwrap();
    let bytes = s.to_incremental_bytes(&SaveOptions::identity()).unwrap().0;
    let doc = Document::from_bytes(bytes).unwrap();
    let Object::Dict(d) = &doc.get(annot).unwrap().value else {
        panic!("not a dictionary")
    };
    assert_eq!(d.get(b"Subj"), Some(&Object::String(b"Diameter".to_vec())));
    let contents = match d.get(b"Contents") {
        Some(Object::String(b)) => b.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(contents.first(), Some(&0xD8), "{contents:?}");
    let back = pdfcer_core::dimension::annot_form::circular_form_kind(d, Clone::clone).unwrap();
    let DimensionKind::Circular { fit, .. } = back else {
        panic!("not circular")
    };
    assert!(
        fit.center.distance(Point::new(200.0, 200.0)) < 1e-6,
        "{fit:?}"
    );
    assert!((fit.radius - 30.0).abs() < 1e-6, "{fit:?}");
}

/// Another writer's tagged centre line and centre mark, no sidecar: each
/// adopted as centre geometry, wired to its annotation and a ce dimension.
#[test]
fn foreign_centre_lines_and_marks_read_as_centre_geometry() {
    let s = session(
        "<< /Type /Annot /Subtype /Line /Rect [90 110 310 130] /PCMeasureKind /CentreLine          /L [100 120 300 120] >>",
    );
    let dims = s.dimensions().dimension_model().dimensions().to_vec();
    assert_eq!(dims.len(), 1);
    assert_eq!(
        dims[0].kind,
        DimensionKind::CentreLine {
            a: Point::new(100.0, 120.0),
            b: Point::new(300.0, 120.0)
        }
    );
    assert!(is_ce(&s, dims[0].annot.unwrap()));

    let s = session(
        "<< /Type /Annot /Subtype /Ink /Rect [190 190 210 210] /PCMeasureKind /CentreMark          /InkList [[205 200 195 200] [200 205 200 195]] >>",
    );
    let dims = s.dimensions().dimension_model().dimensions().to_vec();
    assert_eq!(dims.len(), 1);
    let DimensionKind::CentreMark { fit, mark } = &dims[0].kind else {
        panic!("not a centre mark: {:?}", dims[0].kind)
    };
    assert_eq!(fit.center, Point::new(200.0, 200.0));
    assert!(!mark.extension_lines);
    assert!(is_ce(&s, dims[0].annot.unwrap()));

    let plain = session("<< /Type /Annot /Subtype /Ink /Rect [0 0 9 9] /InkList [[0 0 9 9]] >>");
    assert!(plain.dimensions().dimension_model().dimensions().is_empty());
}

fn is_ce(s: &EditSession, annot: pdfcer_core::object::ObjId) -> bool {
    use pdfcer_core::graph::ObjectGraph;
    let dict = s
        .resolve(&Object::Reference(annot))
        .as_dict()
        .unwrap()
        .clone();
    pdfcer_core::xcut::classify_annot(s, &dict) == pdfcer_core::xcut::ObjectKind::CeDimension
}
