//! `convert_to_pdfa` default colour spaces (ISO 19005-2 §6.2.4.3; spec RAG
//! `pdfa__req__output_intent_colour.md` PAI-CS-4 to CS-6): a device family
//! the output intent does not cover gets a `/Default*` from a supplied
//! profile in every resource dictionary (ISO 32000-2 §8.6.5.6, `DEF-4`).

use pdfcer_core::document::Document;
use pdfcer_core::edit::EditSession;
use pdfcer_core::object::{ObjId, Object};
use pdfcer_core::preflight::{PdfaConversion, PdfaConversionReport, PdfaLevel, Severity};

fn fixture(name: &str) -> Vec<u8> {
    let path = format!(
        "{}/../../fixtures/synthetic/icc-rgb/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read(path).expect("profile fixture")
}

/// A page painting DeviceRGB and DeviceCMYK, and a form (with its own,
/// indirect resources, object 6) painting DeviceCMYK.
fn cmyk_page() -> Vec<u8> {
    let page = "1 0 0 rg 0 0 10 10 re f 0 0 0 1 k 0 10 10 10 re f /Fm0 Do";
    let form = "0 1 0 0 k 0 0 5 5 re f";
    let objects = [
        (1, "<< /Type /Catalog /Pages 2 0 R >>".to_owned()),
        (2, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned()),
        (
            3,
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R \
             /Resources << /XObject << /Fm0 5 0 R >> >> >>"
                .to_owned(),
        ),
        (
            4,
            format!("<< /Length {} >>\nstream\n{page}\nendstream", page.len()),
        ),
        (
            5,
            format!(
                "<< /Type /XObject /Subtype /Form /BBox [0 0 10 10] /Resources 6 0 R \
                 /Length {} >>\nstream\n{form}\nendstream",
                form.len()
            ),
        ),
        (6, "<< /ProcSet [/PDF] >>".to_owned()),
    ];
    let mut buf = b"%PDF-1.6\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = Vec::new();
    for (num, body) in &objects {
        offsets.push(buf.len());
        buf.extend_from_slice(format!("{num} 0 obj\n{body}\nendobj\n").as_bytes());
    }
    let xref_at = buf.len();
    buf.extend_from_slice(b"xref\n0 7\n0000000000 65535 f \n");
    for off in offsets {
        buf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    buf.extend_from_slice(
        format!("trailer\n<< /Size 7 /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n").as_bytes(),
    );
    buf
}

fn convert(level: PdfaLevel, cmyk: Vec<u8>) -> (EditSession, PdfaConversionReport) {
    let mut s = EditSession::new(Document::from_bytes(cmyk_page()).expect("loads"));
    let conversion = PdfaConversion::new()
        .with_output_profile(fixture("swap-rg.icc"))
        .with_default_profile(cmyk)
        .with_time(1_700_000_000);
    let report = s.convert_to_pdfa(level, &conversion).expect("runs");
    (s, report)
}

fn cs5(report: &PdfaConversionReport) -> bool {
    report
        .validation
        .preflight
        .findings
        .iter()
        .any(|f| f.rule_id == "PAI-CS-5" && f.severity == Severity::Error)
}

/// The `/ColorSpace` of object `id`'s resources (`id` itself when it is the
/// resource dictionary).
fn colour_spaces(s: &EditSession, id: u32, own: bool) -> pdfcer_core::object::Dict {
    let view = s.view();
    let obj = view
        .graph()
        .value(ObjId::new(id, 0))
        .cloned()
        .expect("object");
    let dict = obj.as_dict().expect("dict").clone();
    let res = if own {
        dict
    } else {
        dict.get(b"Resources")
            .and_then(Object::as_dict)
            .expect("resources")
            .clone()
    };
    res.get(b"ColorSpace")
        .and_then(Object::as_dict)
        .cloned()
        .unwrap_or_default()
}

#[test]
fn at_2b_device_cmyk_gets_a_default_space_in_every_resource_dictionary() {
    let (s, report) = convert(PdfaLevel::A2b, fixture("dest-cmyk.icc"));
    assert!(!cs5(&report), "{:?}", report.validation.preflight.findings);
    let page = colour_spaces(&s, 3, false);
    let form = colour_spaces(&s, 6, true);
    for cs in [&page, &form] {
        assert!(cs.contains_key(b"DefaultCMYK"), "{cs:?}");
        assert!(!cs.contains_key(b"DefaultRGB"), "the RGB intent covers RGB");
    }
    assert_eq!(
        page.get(b"DefaultCMYK"),
        form.get(b"DefaultCMYK"),
        "one profile"
    );
    assert!(
        report
            .steps
            .iter()
            .any(|l| l == "Added 1 default colour space(s) to 2 resource dictionaries."),
        "{:?}",
        report.steps
    );
    assert!(
        report
            .disclosures
            .iter()
            .any(|l| l.starts_with("DeviceCMYK now renders through")),
        "{:?}",
        report.disclosures
    );
}

#[test]
fn at_1b_the_default_profile_is_not_used_and_disclosed() {
    let (s, report) = convert(PdfaLevel::A1b, fixture("dest-cmyk.icc"));
    assert!(cs5(&report));
    assert!(colour_spaces(&s, 3, false).is_empty());
    assert!(
        report.disclosures.iter().any(|l| l.contains("not sourced")),
        "{:?}",
        report.disclosures
    );
}

#[test]
fn an_unusable_default_profile_is_disclosed_and_not_installed() {
    let mut short = fixture("dest-cmyk.icc");
    short.truncate(100);
    let (s, report) = convert(PdfaLevel::A2b, short);
    assert!(cs5(&report));
    assert!(colour_spaces(&s, 3, false).is_empty());
    assert!(
        report.disclosures.iter().any(|l| l.contains("too short")),
        "{:?}",
        report.disclosures
    );
}
