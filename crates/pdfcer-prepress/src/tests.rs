//! Test-only builders for synthetic PDF bytes, and whole-file tests of the
//! read-only reports called directly (not through `pdfcer_core::prepress`).

#![allow(
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    clippy::indexing_slicing
)]

/// A classic-xref file whose object `i + 1` is `bodies[i]`.
pub(crate) fn build(bodies: &[Vec<u8>]) -> Vec<u8> {
    let mut buf = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in bodies.iter().enumerate() {
        offsets.push(buf.len());
        buf.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        buf.extend_from_slice(body);
        buf.extend_from_slice(b"\nendobj\n");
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

/// A stream object body with `dict` entries and an exact `/Length`.
pub(crate) fn stream(dict: &str, data: &[u8]) -> Vec<u8> {
    let mut out = format!("<< {dict} /Length {} >>\nstream\n", data.len()).into_bytes();
    out.extend_from_slice(data);
    out.extend_from_slice(b"\nendstream");
    out
}

/// A page painting with a `/Separation` ink, as file bytes straight into
/// [`crate::inks`]: the whole-file report needs no edit session.
#[test]
fn inks_reports_a_spot_ink_from_file_bytes() {
    use crate::{InkKind, inks};
    use pdfcer_model::document::Document;

    let bytes = build(&[
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 9 9] /Contents 4 0 R \
           /Resources << /ColorSpace << /CS0 [/Separation /PANTONE#20185#20C \
           /DeviceCMYK << /FunctionType 2 /Domain [0 1] /C0 [0 0 0 0] \
           /C1 [0 1 1 0] /N 1 >>] >> >> >>"
            .to_vec(),
        stream("", b"/CS0 cs 1 scn 0 0 5 5 re f"),
    ]);
    let doc = Document::from_bytes(bytes).unwrap();
    let list = inks(&doc.view());
    assert!(list.complete, "{list:?}");
    let spot: Vec<_> = list
        .inks
        .iter()
        .filter(|i| i.kind == InkKind::Spot)
        .collect();
    assert_eq!(spot.len(), 1, "{list:?}");
    assert_eq!(spot[0].name, "PANTONE 185 C");
}
