//! Redaction of content it cannot place or measure, and of soft-mask groups
//! (request X191, `Pass 955.0` and `Pass 956.0`).
//!
//! A glyph under a composed `cm` that overflows `f64` has no finite box, so
//! it cannot be shown to lie outside a mark; on a page with a mark it is
//! removed. A soft-mask group (`/ExtGState /SMask /G`) that shows text under
//! a mark is cut in a copy; a shared group keeps its original for the other
//! users. A text show with no font resource is removed when it could reach
//! a mark. Each page is 400×400 with one `/Redact` mark over
//! `[50 50 250 250]`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use pdfcer_model::document::Document;
use pdfcer_model::filters::decode_stream;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{ObjId, Object};
use pdfcer_model::writer::SaveOptions;
use pdfcer_redact::{CarrierAction, RedactOptions, RedactionReport, apply_redactions_with};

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

/// Object 3 is the page, 4 its content, 5 Helvetica, 6 the mark; `extra`
/// are objects 7 onwards.
fn pdf(resources: &str, content: &str, extra: &[String]) -> Vec<u8> {
    pdf_with_kids("3 0 R", 1, resources, content, extra)
}

/// [`pdf`] with the page tree's `/Kids` and `/Count` given, so `extra` can
/// hold further pages.
fn pdf_with_kids(
    kids: &str,
    count: usize,
    resources: &str,
    content: &str,
    extra: &[String],
) -> Vec<u8> {
    let mut bodies = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        format!("<< /Type /Pages /Kids [{kids}] /Count {count} >>"),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 400] \
             /Resources << /Font << /F1 5 0 R >> {resources} >> /Contents 4 0 R \
             /Annots [6 0 R] >>"
        ),
        stream("", content),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
            .to_string(),
        "<< /Type /Annot /Subtype /Redact /Rect [50 50 250 250] /P 3 0 R >>".to_string(),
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

fn redact(bytes: Vec<u8>) -> (Document, RedactionReport) {
    let doc = Document::from_bytes(bytes).unwrap();
    let (out, report) =
        apply_redactions_with(&doc, &SaveOptions::identity(), &RedactOptions::default()).unwrap();
    (Document::from_bytes(out).unwrap(), report)
}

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

fn carrier(report: &RedactionReport, name: &str) -> Option<CarrierAction> {
    report
        .carriers
        .iter()
        .find(|c| c.carrier == name)
        .map(|c| c.action)
}

#[test]
fn a_glyph_that_cannot_be_placed_is_removed_on_a_marked_page() {
    let big = huge();
    let content = format!(
        "BT /F1 12 Tf 300 300 Td (KEPTOUTSIDE) Tj ET\n\
         q {big} 0 0 {big} 0 0 cm {big} 0 0 {big} 0 0 cm \
         BT /F1 12 Tf 0 0 Td (OVERFLOW) Tj ET Q"
    );
    let (doc, report) = redact(pdf("", &content, &[]));
    let streams = all_stream_bytes(&doc);
    assert!(!contains(&streams, "OVERFLOW"), "{report:?}");
    assert!(
        contains(&streams, "KEPTOUTSIDE"),
        "a placed glyph outside the mark is kept"
    );
    assert_eq!(report.unplaced_removed, 8, "{report:?}");
    assert!(
        report
            .notes
            .iter()
            .any(|n| n.contains("could not be placed")),
        "{:?}",
        report.notes
    );
}

/// Object 7 is the ExtGState, 8 the group: `SECRET` at `text_at`, and
/// `MASKKEPT` and a filled square beside the mark.
fn soft_mask_objects(text_at: (u32, u32)) -> [String; 2] {
    let (x, y) = text_at;
    let group = stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 400 400] \
         /Group << /S /Transparency /CS /DeviceGray >> /Resources << /Font << /F1 5 0 R >> >>",
        &format!(
            "1 g BT /F1 24 Tf {x} {y} Td (SECRET) Tj ET \
             BT /F1 24 Tf 280 340 Td (MASKKEPT) Tj ET 0.5 g 300 260 40 40 re f"
        ),
    );
    [
        "<< /Type /ExtGState /SMask << /Type /Mask /S /Luminosity /G 8 0 R >> >>".to_string(),
        group,
    ]
}

fn soft_mask_fixture(text_at: (u32, u32)) -> Vec<u8> {
    pdf(
        "/ExtGState << /GS1 7 0 R >>",
        "q /GS1 gs 0 0 400 400 re f Q",
        &soft_mask_objects(text_at),
    )
}

#[test]
fn a_soft_mask_group_showing_text_under_a_mark_is_scrubbed() {
    let (doc, report) = redact(soft_mask_fixture((100, 100)));
    let streams = all_stream_bytes(&doc);
    assert!(!contains(&streams, "SECRET"), "{report:?}");
    assert!(contains(&streams, "MASKKEPT"), "the group's other text");
    assert!(contains(&streams, "300 260 40 40 re"), "the group's path");
    assert_eq!(report.soft_masks_redacted, 1, "{report:?}");
    assert_eq!(report.soft_masks_unredacted, 0, "{report:?}");
    assert_eq!(report.glyphs_removed, 6, "{report:?}");
    assert!(report.redacted_text.iter().any(|t| t.contains("SECRET")));
    assert_eq!(
        carrier(&report, "soft_masks"),
        Some(CarrierAction::Scrubbed)
    );
    assert!(!report.has_disclosed_residuals(), "{report:?}");
}

#[test]
fn a_soft_mask_group_showing_text_beside_a_mark_is_untouched() {
    let (doc, report) = redact(soft_mask_fixture((300, 300)));
    assert_eq!(report.soft_masks_unredacted, 0, "{report:?}");
    assert_eq!(report.soft_masks_redacted, 0, "{report:?}");
    assert_eq!(carrier(&report, "soft_masks"), Some(CarrierAction::Absent));
    assert!(contains(&all_stream_bytes(&doc), "SECRET"));
}

/// The decoded group of every soft mask `page`'s content sets with `gs`.
fn masks_painted_by(doc: &Document, page: ObjId) -> Vec<u8> {
    let page = doc.value(page).and_then(Object::as_dict).unwrap();
    let content = match page.get(b"Contents").map(|o| doc.resolve(o)) {
        Some(Object::Array(a)) => doc.resolve(&a[0]),
        Some(other) => other,
        None => panic!("no content"),
    };
    let Object::Stream(content) = content else {
        panic!("content is not a stream")
    };
    let raw = content.data_span.slice(doc.bytes()).unwrap_or_default();
    let ops = decode_stream(&content.dict, raw).unwrap();
    let res = doc
        .resolve(page.get(b"Resources").unwrap())
        .as_dict()
        .unwrap();
    let states = doc
        .resolve(res.get(b"ExtGState").unwrap())
        .as_dict()
        .unwrap();
    let mut out = Vec::new();
    for (name, state) in states.iter() {
        let used = format!("/{} gs", String::from_utf8_lossy(name.as_bytes()));
        if !contains(&ops, &used) {
            continue;
        }
        let state = doc.resolve(state).as_dict().unwrap();
        let mask = doc.resolve(state.get(b"SMask").unwrap()).as_dict().unwrap();
        let Object::Stream(g) = doc.resolve(mask.get(b"G").unwrap()) else {
            panic!("/G is not a stream")
        };
        let raw = g.data_span.slice(doc.bytes()).unwrap_or_default();
        out.extend(decode_stream(&g.dict, raw).unwrap());
    }
    assert!(!out.is_empty(), "no soft mask painted");
    out
}

#[test]
fn a_shared_soft_mask_group_is_copied_for_the_marked_page_only() {
    let mut extra = soft_mask_objects((100, 100)).to_vec();
    extra.push(
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 400] \
         /Resources << /ExtGState << /GS1 7 0 R >> >> /Contents 10 0 R >>"
            .to_string(),
    );
    extra.push(stream("", "q /GS1 gs 0 0 400 400 re f Q"));
    let bytes = pdf_with_kids(
        "3 0 R 9 0 R",
        2,
        "/ExtGState << /GS1 7 0 R >>",
        "q /GS1 gs 0 0 400 400 re f Q",
        &extra,
    );
    let (doc, report) = redact(bytes);
    assert_eq!(report.soft_masks_redacted, 1, "{report:?}");
    let marked = masks_painted_by(&doc, ObjId::new(3, 0));
    assert!(!contains(&marked, "SECRET"), "{report:?}");
    assert!(contains(&marked, "MASKKEPT"));
    let unmarked = masks_painted_by(&doc, ObjId::new(9, 0));
    assert!(
        contains(&unmarked, "SECRET"),
        "the unmarked page's group lost its text"
    );
}

#[test]
fn text_with_no_font_resource_under_or_near_a_mark_is_removed() {
    let big = huge();
    let content = format!(
        "BT /F9 12 Tf 100 100 Td (HIDDEN) Tj ET\n\
         BT /F9 12 Tf 100 140 Td [(TJHID) -50 (DEN)] TJ ET\n\
         BT /F9 12 Tf 14 TL 100 180 Td (QUOTEHID) ' ET\n\
         BT /F9 12 Tf 260 260 Td (NEARBY) Tj ET\n\
         q {big} 0 0 {big} 0 0 cm {big} 0 0 {big} 0 0 cm \
         BT /F9 12 Tf 0 0 Td (NOWHERE) Tj ET Q\n\
         BT /F1 12 Tf 300 300 Td (MEASURED) Tj ET"
    );
    let (doc, report) = redact(pdf("", &content, &[]));
    let streams = all_stream_bytes(&doc);
    for gone in ["HIDDEN", "TJHID", "DEN", "QUOTEHID", "NEARBY", "NOWHERE"] {
        assert!(!contains(&streams, gone), "{gone} survived: {report:?}");
    }
    assert!(contains(&streams, "MEASURED"));
    assert!(contains(&streams, "T*"), "the ' line move is kept");
    assert_eq!(report.unmeasured_text_removed, 5, "{report:?}");
    assert!(
        report
            .notes
            .iter()
            .any(|n| n.contains("font resource is missing")),
        "{:?}",
        report.notes
    );
}

#[test]
fn text_with_no_font_resource_far_from_a_mark_is_kept() {
    let content = "BT /F9 12 Tf 350 350 Td (FARAWAY) Tj ET";
    let (doc, report) = redact(pdf("", content, &[]));
    assert!(contains(&all_stream_bytes(&doc), "FARAWAY"), "{report:?}");
    assert_eq!(report.unmeasured_text_removed, 0, "{report:?}");
}

/// `Bounds::union_point` already drops a non-finite corner, so no page scan
/// yields a part-finite drawn extent today; this pins the band growth
/// itself, so a later union that keeps ∞ cannot shrink every side to the
/// media box.
#[test]
fn band_growth_keeps_each_finite_side() {
    use pdfcer_model::page_tree::Rect;
    use pdfcer_redact::offpage::grow_to_drawn;
    use pdfcer_vector::geometry::{Bounds, Point};
    let page = Rect {
        llx: 0.0,
        lly: 0.0,
        urx: 400.0,
        ury: 400.0,
    };
    let drawn = Bounds {
        min: Point::new(-50.0, f64::NEG_INFINITY),
        max: Point::new(f64::NAN, 900.0),
    };
    let grown = grow_to_drawn(page, &drawn);
    assert_eq!(
        (grown.llx, grown.lly, grown.urx, grown.ury),
        (-50.0, 0.0, 400.0, 900.0)
    );
    assert_eq!(grow_to_drawn(page, &Bounds::EMPTY).urx, 400.0);
}
