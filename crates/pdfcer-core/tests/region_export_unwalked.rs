//! `pdfcer_region::extract_region` on content it cannot place or does not cut
//! (request X191, `Pass 955.0`).
//!
//! Each page is 400×400 and the region is `[50 50 250 250]`. The cases: a
//! glyph under a composed `cm` that overflows `f64`, a finite glyph beyond the
//! media box on the same page, a luminosity soft mask whose group shows text
//! outside the region (cut in a copy, `Pass 956.0`), a text show whose font
//! resource is missing, a tiling-pattern cell that shows text, and a Type 3
//! glyph procedure that shows text. Absence is checked on the decoded bytes
//! of every stream in the output, not on extracted text.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use pdfcer_core::edit::EditSession;
use pdfcer_model::document::Document;
use pdfcer_model::filters::decode_stream;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{ObjId, Object};
use pdfcer_model::page_tree::Rect;
use pdfcer_region::{RegionExport, RegionReport, extract_region};

const REGION: Rect = Rect {
    llx: 50.0,
    lly: 50.0,
    urx: 250.0,
    ury: 250.0,
};

const F1: &str = "/Font << /F1 5 0 R >>";

const FONT: &str =
    "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>";

/// `1e200` written out as a real: PDF numbers have no exponent form
/// (§7.3.3), and an integer this long is refused by the lexer.
fn huge() -> String {
    format!("1{}.0", "0".repeat(200))
}

fn stream(dict: &str, data: &str) -> String {
    format!(
        "<< {dict} /Length {} >>\nstream\n{data}\nendstream",
        data.len()
    )
}

/// A one-page file: object 3 is the page (with `resources` and content
/// object 4; [`F1`] names object 5), object 5 is Helvetica, `extra` are objects 6 onwards.
fn pdf(resources: &str, content: &str, extra: &[String]) -> Vec<u8> {
    let mut bodies = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 400] \
             /Resources << {resources} >> /Contents 4 0 R >>"
        ),
        stream("", content),
        FONT.to_string(),
    ];
    bodies.extend(extra.iter().cloned());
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

fn export(bytes: Vec<u8>) -> (Document, RegionReport) {
    let session = EditSession::new(Document::from_bytes(bytes).unwrap());
    let (out, report) =
        extract_region::<EditSession>(&session.view(), 0, REGION, &RegionExport::new()).unwrap();
    (Document::from_bytes(out).unwrap(), report)
}

/// Every stream in the file, decoded, concatenated.
fn all_stream_bytes(doc: &Document) -> Vec<u8> {
    let mut out = Vec::new();
    for n in 1..doc.next_object_number().unwrap() {
        if let Some(Object::Stream(s)) = doc.value(ObjId::new(n, 0)) {
            let raw = s.data_span.slice(doc.bytes()).unwrap_or_default();
            out.extend(decode_stream(&s.dict, raw).unwrap_or_default());
        }
    }
    out
}

fn contains(hay: &[u8], needle: &str) -> bool {
    hay.windows(needle.len()).any(|w| w == needle.as_bytes())
}

fn noted(report: &RegionReport, needle: &str) -> bool {
    report.notes.iter().any(|n| n.contains(needle))
}

#[test]
fn an_overflowed_glyph_and_a_finite_off_page_glyph_are_both_removed() {
    let big = huge();
    let content = format!(
        "BT /F1 12 Tf 60 100 Td (INSIDE) Tj ET\n\
         BT /F1 12 Tf 900 900 Td (SECRET) Tj ET\n\
         q {big} 0 0 {big} 0 0 cm {big} 0 0 {big} 0 0 cm \
         BT /F1 12 Tf 1 1 Td (OVERFLOW) Tj ET Q"
    );
    let (doc, report) = export(pdf(F1, &content, &[]));
    let streams = all_stream_bytes(&doc);
    assert!(contains(&streams, "INSIDE"), "the inside text was kept");
    for gone in ["SECRET", "OVERFLOW"] {
        assert!(!contains(&streams, gone), "{gone} survived: {report:?}");
    }
    assert!(report.unplaced_removed >= 1, "{report:?}");
    assert!(noted(&report, "could not be placed"), "{:?}", report.notes);
}

#[test]
fn an_overflowed_path_and_image_are_removed() {
    let big = huge();
    let content = format!(
        "BT /F1 12 Tf 60 100 Td (INSIDE) Tj ET\n\
         q {big} 0 0 {big} 0 0 cm {big} 0 0 {big} 0 0 cm 1 1 2 2 re f Q\n\
         q {big} 0 0 {big} 0 0 cm {big} 0 0 {big} 0 0 cm /Im1 Do Q"
    );
    let image = stream(
        "/Type /XObject /Subtype /Image /Width 6 /Height 1 /ColorSpace /DeviceGray \
         /BitsPerComponent 8",
        "SAMPLE",
    );
    let (doc, report) = export(pdf(
        &format!("{F1} /XObject << /Im1 6 0 R >>"),
        &content,
        &[image],
    ));
    let streams = all_stream_bytes(&doc);
    assert!(!contains(&streams, "re f"), "the path survived: {report:?}");
    // Removed, not cleared and re-encoded under a fresh name: no image is
    // drawn at all, and its samples are gone from every stream.
    assert!(!contains(&streams, " Do"), "the image survived: {report:?}");
    assert!(
        !contains(&streams, "SAMPLE"),
        "the samples survived: {report:?}"
    );
    assert_eq!(report.images_removed, 1, "{report:?}");
    assert!(report.unplaced_removed >= 1, "{report:?}");
}

fn soft_mask_fixture(text_at: (u32, u32)) -> Vec<u8> {
    let (x, y) = text_at;
    let group = stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 400 400] \
         /Group << /S /Transparency /CS /DeviceGray >> /Resources << /Font << /F1 5 0 R >> >>",
        &format!("1 g BT /F1 24 Tf {x} {y} Td (SECRET) Tj ET"),
    );
    pdf(
        &format!("{F1} /ExtGState << /GS1 6 0 R >>"),
        "BT /F1 12 Tf 60 100 Td (INSIDE) Tj ET\nq /GS1 gs 60 60 100 100 re f Q",
        &[
            "<< /Type /ExtGState /SMask << /Type /Mask /S /Luminosity /G 7 0 R >> >>".to_string(),
            group,
        ],
    )
}

#[test]
fn a_soft_mask_group_showing_text_outside_is_cut() {
    let (doc, report) = export(soft_mask_fixture((300, 300)));
    assert!(!report.has_residuals(), "{report:?}");
    assert_eq!(report.soft_masks_kept, 0, "{report:?}");
    assert_eq!(report.soft_masks_cut, 1, "{report:?}");
    let streams = all_stream_bytes(&doc);
    assert!(!contains(&streams, "SECRET"), "{report:?}");
    assert!(contains(&streams, "INSIDE"));
}

#[test]
fn a_soft_mask_group_painting_only_a_straddling_path_is_cut_without_a_residual() {
    let group = stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 400 400] \
         /Group << /S /Transparency /CS /DeviceGray >>",
        "1 g 100 100 250 250 re f",
    );
    let (doc, report) = export(pdf(
        &format!("{F1} /ExtGState << /GS1 6 0 R >>"),
        "BT /F1 12 Tf 60 100 Td (INSIDE) Tj ET\nq /GS1 gs 60 60 100 100 re f Q",
        &[
            "<< /Type /ExtGState /SMask << /Type /Mask /S /Luminosity /G 7 0 R >> >>".to_string(),
            group,
        ],
    ));
    assert!(!report.has_residuals(), "{report:?}");
    assert_eq!(report.soft_masks_kept, 0, "{report:?}");
    assert_eq!(report.soft_masks_cut, 1, "{report:?}");
    assert!(contains(&all_stream_bytes(&doc), "INSIDE"));
}

#[test]
fn a_soft_mask_group_showing_text_inside_is_kept() {
    let (doc, report) = export(soft_mask_fixture((70, 70)));
    assert_eq!(report.soft_masks_kept, 0, "{report:?}");
    assert!(!report.has_residuals(), "{report:?}");
    assert!(contains(&all_stream_bytes(&doc), "SECRET"), "{report:?}");
}

#[test]
fn text_with_no_font_resource_is_kept_only_when_wholly_inside() {
    let content = "BT /F9 12 Tf 120 150 Td (DEEP) Tj ET\n\
                   BT /F9 12 Tf 60 100 Td (EDGEWORD) Tj ET\n\
                   BT /F9 12 Tf 300 300 Td (OUTSIDE) Tj ET\n\
                   BT /F1 12 Tf 60 200 Td (INSIDE) Tj ET";
    let (doc, report) = export(pdf(F1, content, &[]));
    let streams = all_stream_bytes(&doc);
    assert!(contains(&streams, "DEEP"), "{report:?}");
    assert!(contains(&streams, "INSIDE"), "{report:?}");
    assert!(!contains(&streams, "EDGEWORD"), "{report:?}");
    assert!(!contains(&streams, "OUTSIDE"), "{report:?}");
    assert_eq!(report.unmeasured_text_removed, 2, "{report:?}");
    assert!(
        noted(&report, "font resource is missing"),
        "{:?}",
        report.notes
    );
}

#[test]
fn a_tiling_cell_that_shows_text_is_a_residual() {
    let cell = stream(
        "/Type /Pattern /PatternType 1 /PaintType 1 /TilingType 1 /BBox [0 0 50 50] \
         /XStep 50 /YStep 50 /Resources << /Font << /F1 5 0 R >> >>",
        "BT /F1 10 Tf 2 20 Td (SECRET) Tj ET",
    );
    let content = "BT /F1 12 Tf 60 100 Td (INSIDE) Tj ET\n\
                   /Pattern cs /P1 scn 300 300 80 80 re f";
    let (_, report) = export(pdf(
        &format!("{F1} /Pattern << /P1 6 0 R >>"),
        content,
        &[cell],
    ));
    assert!(report.has_residuals(), "{report:?}");
    assert_eq!(report.pattern_cells_kept, 1, "{report:?}");
    assert!(noted(&report, "tiling pattern"), "{:?}", report.notes);
}

#[test]
fn a_tiling_cell_that_paints_only_paths_is_not_a_residual() {
    let cell = stream(
        "/Type /Pattern /PatternType 1 /PaintType 1 /TilingType 1 /BBox [0 0 50 50] \
         /XStep 50 /YStep 50 /Resources << >>",
        "0 0 10 10 re f",
    );
    let content = "/Pattern cs /P1 scn 60 60 80 80 re f";
    let (_, report) = export(pdf(
        &format!("{F1} /Pattern << /P1 6 0 R >>"),
        content,
        &[cell],
    ));
    assert_eq!(report.pattern_cells_kept, 0, "{report:?}");
    assert!(!report.has_residuals(), "{report:?}");
}

#[test]
fn a_type3_procedure_that_shows_text_is_a_residual() {
    let font = "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 1000 1000] \
                /FontMatrix [0.001 0 0 0.001 0 0] /CharProcs << /a 7 0 R >> \
                /Encoding << /Type /Encoding /Differences [97 /a] >> /FirstChar 97 /LastChar 97 \
                /Widths [1000] /Resources << /Font << /F1 5 0 R >> >> >>"
        .to_string();
    let proc_ = stream("", "1000 0 d0 BT /F1 500 Tf (SECRET) Tj ET");
    let content = "BT /F1 12 Tf 60 100 Td (INSIDE) Tj ET\nBT /T3 12 Tf 300 300 Td (a) Tj ET";
    let (_, report) = export(pdf(
        "/Font << /F1 5 0 R /T3 6 0 R >>",
        content,
        &[font, proc_],
    ));
    assert!(report.has_residuals(), "{report:?}");
    assert_eq!(report.type3_procs_kept, 1, "{report:?}");
    assert!(noted(&report, "Type 3"), "{:?}", report.notes);
}

#[test]
fn an_overflowed_form_is_walked_and_its_text_removed() {
    let big = huge();
    let form = stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 400 400] /Resources << /Font << /F1 5 0 R >> >>",
        "BT /F1 12 Tf 1 1 Td (SECRET) Tj ET",
    );
    let content = format!(
        "BT /F1 12 Tf 60 100 Td (INSIDE) Tj ET\n\
         q {big} 0 0 {big} 0 0 cm {big} 0 0 {big} 0 0 cm /Fm1 Do Q"
    );
    let (doc, report) = export(pdf(
        &format!("{F1} /XObject << /Fm1 6 0 R >>"),
        &content,
        &[form],
    ));
    let streams = all_stream_bytes(&doc);
    assert!(contains(&streams, "INSIDE"), "the inside text was kept");
    assert!(
        !contains(&streams, "SECRET"),
        "the form's text survived: {report:?}"
    );
}
