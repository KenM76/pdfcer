//! `emf_import` driven through `pdfcer-import` alone, without the core façade.

use pdfcer_import::emf_import::import;

fn le(values: &[i32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn record(out: &mut Vec<u8>, kind: u32, fields: &[u8]) {
    out.extend_from_slice(&kind.to_le_bytes());
    out.extend_from_slice(&u32::try_from(8 + fields.len()).unwrap().to_le_bytes());
    out.extend_from_slice(fields);
}

/// Frame 100 x 50 mm; a red brush selected, then one rectangle.
fn filled_rectangle() -> Vec<u8> {
    let mut body = Vec::new();
    record(&mut body, 0x27, &le(&[1, 0, 0x0000_00FF, 0])); // CREATEBRUSHINDIRECT
    record(&mut body, 0x25, &le(&[1])); // SELECTOBJECT
    record(&mut body, 0x2B, &le(&[100, 100, 500, 300])); // RECTANGLE
    let mut h = le(&[0, 0, 999, 499, 0, 0, 9_999, 4_999]);
    h.extend_from_slice(b" EMF");
    h.extend_from_slice(&0x0001_0000u32.to_le_bytes());
    let total = 108 + body.len() + 20;
    h.extend_from_slice(&u32::try_from(total).unwrap().to_le_bytes());
    h.extend_from_slice(&5u32.to_le_bytes());
    h.extend_from_slice(&[8, 0, 0, 0]);
    h.extend_from_slice(&[0; 12]);
    for v in [1000u32, 1000, 100, 100, 0, 0, 0, 100_000, 100_000] {
        h.extend_from_slice(&v.to_le_bytes());
    }
    let mut out = Vec::new();
    record(&mut out, 1, &h);
    out.extend_from_slice(&body);
    record(&mut out, 0x0E, &le(&[0, 16, 20]));
    out
}

#[test]
fn a_rectangle_imports_at_its_frame_size() {
    let emf = import(&filled_rectangle()).unwrap();
    let (w, h) = emf.natural_size_pt();
    assert!(
        (w - 283.46).abs() < 1.0 && (h - 141.73).abs() < 1.0,
        "{w} x {h}"
    );
    assert!(!emf.content().is_empty());
    assert!(emf.images().is_empty() && emf.fonts().is_empty());
}

#[test]
fn every_truncation_is_refused_not_panicked() {
    let bytes = filled_rectangle();
    for n in 0..bytes.len() {
        let _ = import(&bytes[..n]);
    }
    assert!(import(&bytes[..40]).is_err());
}
