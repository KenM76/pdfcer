//! A `CIDFontType0` descendant whose embedded program is NOT CID-keyed
//! uses CIDs as glyph indices (ISO 32000-1 §9.7.4.2), and Table 117 allows
//! `/CIDToGIDMap` on `CIDFontType2` only. A file that carries a map stream
//! there anyway has stated its glyphs: the map is followed, with a note.
//!
//! The font is the two-box CFF of the sibling test: GID 1 inks the lower
//! half of the em, GID 2 the upper half. The page shows CID 1.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::type1_names_beat_builtin_codes::{build, cff, ink, render, stream};

/// `map` is the descendant's `/CIDToGIDMap` entry, or empty for none.
fn page(map: &str) -> Vec<u8> {
    let descendant = format!(
        "<< /Type /Font /Subtype /CIDFontType0 /BaseFont /Boxes \
         /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> \
         /DW 600 /FontDescriptor 7 0 R {map} >>"
    );
    build(&[
        (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
        (2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec()),
        (
            3,
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Contents 4 0 R \
              /Resources << /Font << /F1 5 0 R >> >> >>"
                .to_vec(),
        ),
        (4, stream("", b"BT /F1 100 Tf 0 0 Td <0001> Tj ET")),
        (
            5,
            b"<< /Type /Font /Subtype /Type0 /BaseFont /Boxes /Encoding /Identity-H \
              /DescendantFonts [6 0 R] >>"
                .to_vec(),
        ),
        (6, descendant.into_bytes()),
        (
            7,
            b"<< /Type /FontDescriptor /FontName /Boxes /Flags 4 /FontBBox [0 0 1000 1000] \
              /ItalicAngle 0 /Ascent 900 /Descent 0 /CapHeight 900 /StemV 80 /FontFile3 8 0 R >>"
                .to_vec(),
        ),
        (8, stream("/Subtype /CIDFontType0C", &cff())),
        // CID 0 -> GID 0, CID 1 -> GID 2.
        (9, stream("", &[0, 0, 0, 2])),
    ])
}

#[test]
fn a_map_stream_on_a_type0_cidfont_is_followed_and_disclosed() {
    let r = render(page("/CIDToGIDMap 9 0 R"));
    assert!(ink(&r, 15..35) > 500, "CID 1 is GID 2 through the map");
    assert_eq!(ink(&r, 65..85), 0, "GID 1 must not draw");
    assert!(
        r.diagnostics
            .sample_ops
            .iter()
            .any(|n| n.contains("CIDToGIDMap followed")),
        "{:?}",
        r.diagnostics.sample_ops
    );
}

#[test]
fn without_a_map_the_cid_is_the_glyph_index() {
    let r = render(page(""));
    assert!(ink(&r, 65..85) > 500, "CID 1 is GID 1");
    assert_eq!(ink(&r, 15..35), 0);
    assert!(
        !r.diagnostics
            .sample_ops
            .iter()
            .any(|n| n.contains("CIDToGIDMap")),
    );
}
