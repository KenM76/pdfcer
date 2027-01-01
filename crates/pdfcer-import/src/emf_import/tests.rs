//! The byte budget, driven with a small limit no real picture would set.

use super::{EmfImportError, import_within};

fn le(values: &[i32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn record(out: &mut Vec<u8>, kind: u32, fields: &[u8]) {
    out.extend_from_slice(&kind.to_le_bytes());
    out.extend_from_slice(&u32::try_from(8 + fields.len()).unwrap().to_le_bytes());
    out.extend_from_slice(fields);
}

/// An EMF of `pictures` EMR_STRETCHDIBITS records, each a 2 x 2 24-bpp DIB.
fn pictures(pictures: usize) -> Vec<u8> {
    let mut body = Vec::new();
    for _ in 0..pictures {
        let mut d = le(&[0, 0, -1, -1, 0, 0, 0, 0, 2, 2]);
        d.extend_from_slice(&le(&[80, 40, 120, 16, 0, 0x00CC_0020, 200, 100]));
        d.extend_from_slice(&le(&[40, 2, 2, 0x0018_0001, 0, 0, 0, 0, 0, 0]));
        d.extend_from_slice(&[0x80; 16]);
        record(&mut body, 0x51, &d);
    }
    let mut h = le(&[0, 0, 999, 499, 0, 0, 9_999, 4_999]);
    h.extend_from_slice(b" EMF");
    h.extend_from_slice(&0x0001_0000u32.to_le_bytes());
    let total = 108 + body.len() + 20;
    h.extend_from_slice(&u32::try_from(total).unwrap().to_le_bytes());
    h.extend_from_slice(&u32::try_from(pictures + 2).unwrap().to_le_bytes());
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
fn held_pictures_count_against_the_budget_before_the_next_is_kept() {
    let all = import_within(&pictures(3), usize::MAX).unwrap();
    let image = all.images()[0].1.data.len();
    assert!(image > 0 && all.images().iter().all(|(_, i)| i.data.len() == image));
    assert!(all.images()[0].1.soft_mask.is_none());
    // One byte short of the content (before its closing Q) and all three
    // pictures: the content alone fits, and so do two pictures, but the
    // third is not kept.
    let limit = all.content().len() - 2 + 3 * image - 1;
    assert_eq!(
        import_within(&pictures(3), limit),
        Err(EmfImportError::TooComplex { limit })
    );
    assert_eq!(import_within(&pictures(2), limit).unwrap().image_count(), 2);
    assert_eq!(import_within(&pictures(3), limit + 1).unwrap(), all);
}
