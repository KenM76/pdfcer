//! A ce dimension sidecar written by another tool in the same layout
//! (`Pass 799.0`): read from `/PieceInfo /PCft_Measure`, text-string group
//! names, and geometry that lags its annotation.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use pdfcer_core::dimension::{DEFAULT_GROUP_ID, DimensionId, DimensionKind};
use pdfcer_core::document::Document;
use pdfcer_core::edit::EditSession;
use pdfcer_core::object::Object;
use pdfcer_core::writer::SaveOptions;

const GROUP_PLAN: &str =
    "<< /Id 0 /Name (Plan) /Unit (mm) /Scale /never /Frac /decimal /Places 2 >>";
const GROUP_EBAUCHE: &str = "<< /Id 0 /Name <FEFF00C900620061007500630068006500> /Unit (mm) /Scale /never /Frac /decimal /Places 2 >>";
const LINEAR: &str = "<< /Id 1 /Group 0 /Kind /linear /A [10 10] /B [10 100] /Constraint /aligned /Annot 4 0 R /Ap 5 0 R >>";
const PERIMETER: &str = "<< /Id 2 /Group 0 /Kind /perimeter /Points [10 10 50 10 50 50] /Closed false /Annot 6 0 R /Ap 7 0 R >>";

/// A one-page PDF whose catalog carries `piece` (the `/PieceInfo` body) and
/// whose page holds a `/Line` with `/L` = `l` and a `/PolyLine` with
/// `/Vertices` = `v`.
fn pdf(piece: &str, l: &str, v: &str) -> Vec<u8> {
    let catalog = format!("<< /Type /Catalog /Pages 2 0 R /PieceInfo {piece} >>");
    let line = format!(
        "<< /Type /Annot /Subtype /Line /IT /LineDimension /Rect [0 0 200 200] /L {l} /AP << /N 5 0 R >> >>"
    );
    let poly = format!(
        "<< /Type /Annot /Subtype /PolyLine /IT /PolyLineDimension /Rect [0 0 200 200] /Vertices {v} /AP << /N 7 0 R >> >>"
    );
    let form =
        "<< /Type /XObject /Subtype /Form /BBox [0 0 200 200] /Length 0 >>\nstream\n\nendstream";
    let bodies = [
        catalog.as_str(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 400] /Resources << >> /Annots [4 0 R 6 0 R] >>",
        line.as_str(),
        form,
        poly.as_str(),
        form,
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

fn private(group: &str, extra: &str) -> String {
    format!("<< /Version 5 /Groups [{group}] /Dimensions [{LINEAR} {PERIMETER}] {extra}>>")
}

fn foreign(group: &str) -> String {
    format!(
        "<< /PCft_Measure << /LastModified (D:2026) /Private {} >> >>",
        private(group, "")
    )
}

fn open(bytes: Vec<u8>) -> EditSession {
    EditSession::new(Document::from_bytes(bytes).unwrap())
}

fn linear_a_b(s: &EditSession) -> (f64, f64) {
    match s
        .dimensions()
        .dimension_model()
        .dimension(DimensionId(1))
        .unwrap()
        .kind
    {
        DimensionKind::Linear { a, b, .. } => (a.x, b.x),
        ref other => panic!("linear, got {other:?}"),
    }
}

/// **The other writer's key loads; `/pdfcer` wins when both are present.**
#[test]
fn a_pcft_measure_sidecar_loads_and_pdfcer_wins() {
    let s = open(pdf(
        &foreign(GROUP_PLAN),
        "[10 10 10 100]",
        "[10 10 50 10 50 50]",
    ));
    let model = s.dimensions().dimension_model();
    assert_eq!(model.dimensions().len(), 2);
    assert_eq!(model.group(DEFAULT_GROUP_ID).unwrap().name, "Plan");

    let both = format!(
        "<< /pdfcer << /LastModified (D:2026) /Private {} >> /PCft_Measure << /LastModified (D:2026) /Private {} >> >>",
        "<< /Version 3 /Groups [<< /Id 0 /Name (Mine) /Unit (mm) /Scale /never /Frac /decimal /Places 2 >>] /Dimensions [] >>",
        private(GROUP_PLAN, "")
    );
    let s = open(pdf(&both, "[10 10 10 100]", "[10 10 50 10 50 50]"));
    let model = s.dimensions().dimension_model();
    assert_eq!(model.group(DEFAULT_GROUP_ID).unwrap().name, "Mine");
    assert!(model.dimensions().is_empty());
}

/// **A UTF-16BE group name decodes; a literal one is unchanged; a
/// non-ASCII name pdfcer writes is a text string the other reader decodes.**
#[test]
fn a_text_string_group_name_decodes_and_writes_back_as_one() {
    let s = open(pdf(
        &foreign(GROUP_EBAUCHE),
        "[10 10 10 100]",
        "[10 10 50 10 50 50]",
    ));
    assert_eq!(
        s.dimensions()
            .dimension_model()
            .group(DEFAULT_GROUP_ID)
            .unwrap()
            .name,
        "\u{c9}bauche"
    );
    let written = pdfcer_core::dimension::serialize_model(&s.dimensions().dimension_model());
    let back = pdfcer_core::dimension::deserialize_model(&written).unwrap();
    assert_eq!(back.group(DEFAULT_GROUP_ID).unwrap().name, "\u{c9}bauche");
    let Object::Dict(d) = &written else { panic!() };
    let Some(Object::Array(groups)) = d.get(b"Groups") else {
        panic!()
    };
    let Some(Object::String(name)) = groups[0].as_dict().unwrap().get(b"Name") else {
        panic!()
    };
    // PDFDocEncoding: one byte for É, not UTF-8's two.
    assert_eq!(name, &[0xC9, b'b', b'a', b'u', b'c', b'h', b'e']);
}

/// **A moved `/L` or reshaped `/Vertices` is the truth; agreeing or missing
/// geometry keeps the stored values.**
#[test]
fn annotation_geometry_wins_over_a_lagging_sidecar() {
    let s = open(pdf(
        &foreign(GROUP_PLAN),
        "[20 10 20 100]",
        "[10 10 60 10 60 70 10 70]",
    ));
    assert_eq!(linear_a_b(&s), (20.0, 20.0));
    let model = s.dimensions().dimension_model();
    let measured = model.display(DimensionId(1)).unwrap();
    let stored = open(pdf(
        &foreign(GROUP_PLAN),
        "[10 10 10 100]",
        "[10 10 50 10 50 50]",
    ));
    assert_eq!(
        measured,
        stored
            .dimensions()
            .dimension_model()
            .display(DimensionId(1))
            .unwrap(),
        "a move does not change the measurement"
    );
    match &model.dimension(DimensionId(2)).unwrap().kind {
        DimensionKind::Perimeter { points, .. } => {
            assert_eq!(points.len(), 4);
            assert_eq!((points[2].x, points[2].y), (60.0, 70.0));
        }
        other => panic!("perimeter, got {other:?}"),
    }
    // Unreadable or missing geometry: the stored values stand.
    let s = open(pdf(&foreign(GROUP_PLAN), "(bad)", "[1]"));
    assert_eq!(linear_a_b(&s), (10.0, 10.0));
    match &s
        .dimensions()
        .dimension_model()
        .dimension(DimensionId(2))
        .unwrap()
        .kind
    {
        DimensionKind::Perimeter { points, .. } => assert_eq!(points.len(), 3),
        other => panic!("perimeter, got {other:?}"),
    }
}

/// **A reshape moves each pick with its end of the line**, so the
/// measurement follows the new length.
#[test]
fn a_reshaped_line_moves_each_end() {
    let s = open(pdf(
        &foreign(GROUP_PLAN),
        "[10 10 10 150]",
        "[10 10 50 10 50 50]",
    ));
    match s
        .dimensions()
        .dimension_model()
        .dimension(DimensionId(1))
        .unwrap()
        .kind
    {
        DimensionKind::Linear { a, b, .. } => {
            assert_eq!((a.x, a.y, b.x, b.y), (10.0, 10.0, 10.0, 150.0));
        }
        ref other => panic!("linear, got {other:?}"),
    }
}

/// **pdfcer's own save writes `/pdfcer` with the reconciled geometry, and
/// leaves the other writer's key in place.**
#[test]
fn an_edit_writes_the_reconciled_geometry_under_pdfcer() {
    let mut s = open(pdf(
        &foreign(GROUP_PLAN),
        "[20 10 20 100]",
        "[10 10 50 10 50 50]",
    ));
    s.dimensions_mut()
        .set_dimension_label(DimensionId(1), Some("X <DIM>"))
        .unwrap();
    let bytes = s.to_incremental_bytes(&SaveOptions::identity()).unwrap().0;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    assert!(text.contains("/PCft_Measure"), "the other key is kept");
    let reopened = open(bytes);
    assert_eq!(linear_a_b(&reopened), (20.0, 20.0));
    assert_eq!(
        reopened
            .dimensions()
            .dimension_model()
            .label_override(DimensionId(1)),
        Some("X <DIM>")
    );
}
