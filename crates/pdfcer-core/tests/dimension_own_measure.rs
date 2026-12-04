//! `Pass 800.0` (X130): a never-set group from another writer of the sidecar
//! layout takes each annotation's own `/Measure` (ISO 32000-2 §12.9) as its
//! scale instead of reading as raw points; the next group id is stored.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use pdfcer_core::dimension::{DEFAULT_GROUP_ID, DimensionId, ScaleState};
use pdfcer_core::document::Document;
use pdfcer_core::edit::EditSession;

const LINEAR: &str = "<< /Id 1 /Group 0 /Kind /linear /A [10 10] /B [10 100] /Constraint /aligned /Annot 4 0 R /Ap 5 0 R >>";
const PERIMETER: &str = "<< /Id 2 /Group 0 /Kind /perimeter /Points [10 10 50 10 50 50] /Closed false /Annot 6 0 R /Ap 7 0 R >>";
const METRES: &str =
    "<< /Type /Measure /Subtype /RL /R (1 pt = 2 m) /X [<< /U (m) /C 2 /D 100 >>] >>";

/// A one-page PDF: catalog `/PieceInfo` = `piece`; a 90 pt `/Line` and a
/// `/PolyLine` whose dictionaries end with `line_extra` / `poly_extra`;
/// object 8 is `METRES`, for an indirect `/Measure`.
fn pdf(piece: &str, line_extra: &str, poly_extra: &str) -> Vec<u8> {
    let catalog = format!("<< /Type /Catalog /Pages 2 0 R /PieceInfo {piece} >>");
    let line = format!(
        "<< /Type /Annot /Subtype /Line /IT /LineDimension /Rect [0 0 200 200] /L [10 10 10 100] /AP << /N 5 0 R >> {line_extra} >>"
    );
    let poly = format!(
        "<< /Type /Annot /Subtype /PolyLine /IT /PolyLineDimension /Rect [0 0 200 200] /Vertices [10 10 50 10 50 50] /AP << /N 7 0 R >> {poly_extra} >>"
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
        METRES,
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

fn piece(key: &str, scale: &str) -> String {
    format!(
        "<< /{key} << /Private << /Version 5 /Groups [<< /Id 0 /Name (Plan) /Unit (mm) /Scale {scale} /Frac /decimal /Places 2 >>] /Dimensions [{LINEAR} {PERIMETER}] >> >> >>"
    )
}

fn open(bytes: Vec<u8>) -> EditSession {
    EditSession::new(Document::from_bytes(bytes).unwrap())
}

/// **A `/Measure` on one member splits it into a group at that scale; the
/// member without one stays raw.**
#[test]
fn a_never_set_dimension_measures_with_its_own_measure() {
    let line = format!("/Measure {METRES}");
    let s = open(pdf(&piece("PCft_Measure", "/never"), &line, ""));
    let model = s.dimensions().dimension_model();
    let shown = model.display(DimensionId(1)).unwrap();
    assert!(!shown.raw_page_units);
    assert!(shown.text.starts_with("180"), "{}", shown.text);
    assert!(shown.text.ends_with(" m"), "{}", shown.text);
    let moved = model.dimension(DimensionId(1)).unwrap().group;
    assert_ne!(moved, DEFAULT_GROUP_ID);
    assert_eq!(model.group(moved).unwrap().name, "Plan (1 pt = 2 m)");
    assert!(model.display(DimensionId(2)).unwrap().raw_page_units);
    assert_eq!(
        model.dimension(DimensionId(2)).unwrap().group,
        DEFAULT_GROUP_ID
    );
}

/// **One scale shared by every member (direct or indirect) calibrates the
/// group in place.**
#[test]
fn a_shared_measure_calibrates_the_group_in_place() {
    let line = format!("/Measure {METRES}");
    let s = open(pdf(
        &piece("PCft_Measure", "/never"),
        &line,
        "/Measure 8 0 R",
    ));
    let model = s.dimensions().dimension_model();
    assert_eq!(model.groups().len(), 1);
    let g = model.group(DEFAULT_GROUP_ID).unwrap();
    assert_eq!(g.scale, ScaleState::Calibrated { scale: 2.0 });
    assert_eq!(g.name, "Plan");
    assert!(!model.display(DimensionId(2)).unwrap().raw_page_units);
}

/// **A missing, non-rectilinear, unknown-unit or non-positive `/Measure`
/// is not guessed at: raw points, as before.**
#[test]
fn an_unreadable_measure_stays_raw() {
    for bad in [
        "/Measure << /Subtype /GEO /X [<< /U (m) /C 2 >>] >>",
        "/Measure << /X [<< /U (furlong) /C 2 >>] >>",
        "/Measure << /X [<< /U (m) /C 0 >>] >>",
        "/Measure << /X [] >>",
        "/Measure 99 0 R",
    ] {
        let s = open(pdf(&piece("PCft_Measure", "/never"), bad, ""));
        let model = s.dimensions().dimension_model();
        assert_eq!(model.groups().len(), 1, "{bad}");
        assert!(
            model.display(DimensionId(1)).unwrap().raw_page_units,
            "{bad}"
        );
    }
}

/// **A set group scale wins over the annotation's `/Measure`; pdfcer's own
/// sidecar is read as stored.**
#[test]
fn a_set_scale_or_pdfcer_sidecar_is_unchanged() {
    let line = format!("/Measure {METRES}");
    let s = open(pdf(&piece("PCft_Measure", "/one"), &line, ""));
    let g = s
        .dimensions()
        .dimension_model()
        .group(DEFAULT_GROUP_ID)
        .unwrap()
        .clone();
    assert_eq!(g.scale, ScaleState::OneToOne);
    assert_eq!(s.dimensions().dimension_model().groups().len(), 1);

    let s = open(pdf(&piece("pdfcer", "/never"), &line, ""));
    assert!(
        s.dimensions()
            .dimension_model()
            .display(DimensionId(1))
            .unwrap()
            .raw_page_units
    );
    assert_eq!(s.dimensions().dimension_model().groups().len(), 1);
}

/// **A deleted group's id is not given out again after a save and reload:
/// `/NextGroup` carries the counter, and is written only when it must be.**
#[test]
fn a_deleted_group_id_stays_retired_across_a_reload() {
    use pdfcer_core::dimension::{GroupId, Unit};
    use pdfcer_core::writer::SaveOptions;

    let two = "<< /pdfcer << /Private << /Version 5 /Groups [<< /Id 0 /Name (Plan) /Unit (mm) /Scale /never /Frac /decimal /Places 2 >> << /Id 1 /Name (Spare) /Unit (mm) /Scale /never /Frac /decimal /Places 2 >>] /Dimensions [] >> >> >>";
    let mut s = open(pdf(two, "", ""));
    s.dimensions_mut()
        .delete_dimension_group(GroupId(1))
        .unwrap();
    let bytes = s.to_incremental_bytes(&SaveOptions::identity()).unwrap().0;
    assert!(String::from_utf8_lossy(&bytes).contains("/NextGroup 2"));
    let mut back = open(bytes);
    assert_eq!(
        back.dimensions_mut()
            .add_dimension_group("New", Unit::Millimeter)
            .unwrap(),
        GroupId(2)
    );

    // Without a deletion the counter is implied by the groups: no key.
    let mut s = open(pdf(two, "", ""));
    s.dimensions_mut()
        .add_dimension_group("Third", Unit::Millimeter)
        .unwrap();
    let bytes = s.to_incremental_bytes(&SaveOptions::identity()).unwrap().0;
    assert!(!String::from_utf8_lossy(&bytes).contains("/NextGroup"));
}
