//! An embedded TrueType program whose `loca` offsets are not ascending
//! (OpenType 1.9.1 `loca` requires ascending order) still holds every
//! glyph description at its offset. The glyphs are found again and the
//! repair is noted; the page draws as it does from the well-ordered font.
//! A `head.indexToLocFormat` other than 0 or 1 is read as long (the
//! OpenType `head` table defines only those two values), likewise noted.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::type1_names_beat_builtin_codes::{build, ink, render, stream};

fn be16(d: &[u8], at: usize) -> usize {
    usize::from(u16::from_be_bytes([d[at], d[at + 1]]))
}

fn be32(d: &[u8], at: usize) -> usize {
    u32::from_be_bytes([d[at], d[at + 1], d[at + 2], d[at + 3]]) as usize
}

/// (directory entry offset, table offset, table length) of `tag`.
fn table(font: &[u8], tag: &[u8; 4]) -> (usize, usize, usize) {
    (0..be16(font, 4))
        .map(|i| 12 + i * 16)
        .find(|&e| &font[e..e + 4] == tag)
        .map(|e| (e, be32(font, e + 8), be32(font, e + 12)))
        .expect("table present")
}

/// The synthetic donor face, and how many glyphs it has.
fn donor() -> (Vec<u8>, usize) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/synthetic/text/subset-donor.ttf");
    let font = std::fs::read(path).expect("donor face");
    let (_, maxp, _) = table(&font, b"maxp");
    let glyphs = be16(&font, maxp + 4);
    (font, glyphs)
}

/// The donor with its glyph descriptions stored last-glyph-first: same
/// descriptions, a `loca` that descends.
fn stored_backwards(font: &[u8], glyphs: usize) -> Vec<u8> {
    relaid(font, glyphs, true, 1)
}

/// The donor's glyph descriptions in a long `loca`, stored last-glyph-first
/// when `backwards`, with `head.indexToLocFormat` set to `format`. `loca`
/// and `glyf` are appended as new tables and the directory repointed.
fn relaid(font: &[u8], glyphs: usize, backwards: bool, format: u16) -> Vec<u8> {
    let (_, head, _) = table(font, b"head");
    let long = be16(font, head + 50) != 0;
    let (loca_entry, loca, _) = table(font, b"loca");
    let (glyf_entry, glyf, _) = table(font, b"glyf");
    let at = |g: usize| {
        if long {
            be32(font, loca + g * 4)
        } else {
            be16(font, loca + g * 2) * 2
        }
    };

    let mut new_glyf = Vec::new();
    let mut offsets = vec![0u32; glyphs + 1];
    let order: Vec<usize> = if backwards {
        (0..glyphs).rev().collect()
    } else {
        (0..glyphs).collect()
    };
    for g in order {
        offsets[g] = u32::try_from(new_glyf.len()).unwrap();
        new_glyf.extend_from_slice(&font[glyf + at(g)..glyf + at(g + 1)]);
        new_glyf.resize(new_glyf.len().next_multiple_of(4), 0);
    }
    offsets[glyphs] = u32::try_from(new_glyf.len()).unwrap();
    let new_loca: Vec<u8> = offsets.iter().flat_map(|o| o.to_be_bytes()).collect();

    let mut out = font.to_vec();
    out[head + 50..head + 52].copy_from_slice(&format.to_be_bytes());
    for (entry, body) in [(loca_entry, new_loca), (glyf_entry, new_glyf)] {
        out.resize(out.len().next_multiple_of(4), 0);
        let (offset, len) = (out.len() as u32, body.len() as u32);
        out[entry + 8..entry + 12].copy_from_slice(&offset.to_be_bytes());
        out[entry + 12..entry + 16].copy_from_slice(&len.to_be_bytes());
        out.extend_from_slice(&body);
    }
    out
}

/// One page showing every glyph of `font` but `.notdef`, by glyph index.
fn page(font: &[u8], glyphs: usize) -> Vec<u8> {
    let shown: String = (1..glyphs).map(|g| format!("{g:04X}")).collect();
    let content = format!("BT /F1 30 Tf 5 40 Td <{shown}> Tj ET");
    build(&[
        (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
        (2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec()),
        (
            3,
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 100] /Contents 4 0 R \
              /Resources << /Font << /F1 5 0 R >> >> >>"
                .to_vec(),
        ),
        (4, stream("", content.as_bytes())),
        (
            5,
            b"<< /Type /Font /Subtype /Type0 /BaseFont /Donor /Encoding /Identity-H \
              /DescendantFonts [6 0 R] >>"
                .to_vec(),
        ),
        (
            6,
            b"<< /Type /Font /Subtype /CIDFontType2 /BaseFont /Donor /CIDToGIDMap /Identity \
              /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> \
              /DW 600 /FontDescriptor 7 0 R >>"
                .to_vec(),
        ),
        (
            7,
            b"<< /Type /FontDescriptor /FontName /Donor /Flags 4 /FontBBox [0 0 1000 1000] \
              /ItalicAngle 0 /Ascent 900 /Descent 0 /CapHeight 900 /StemV 80 /FontFile2 8 0 R >>"
                .to_vec(),
        ),
        (8, stream(&format!("/Length1 {}", font.len()), font)),
    ])
}

fn noted(r: &pdfcer_render::RenderedPage) -> bool {
    r.diagnostics
        .sample_ops
        .iter()
        .any(|n| n.contains("out of loca order"))
}

#[test]
fn glyphs_stored_out_of_loca_order_draw_as_from_the_ordered_font() {
    let (font, glyphs) = donor();
    let ordered = render(page(&font, glyphs));
    assert!(ink(&ordered, 0..100) > 200, "the donor's glyphs draw");
    assert!(!noted(&ordered));

    let backwards = render(page(&stored_backwards(&font, glyphs), glyphs));
    assert!(
        backwards.pixmap.data() == ordered.pixmap.data(),
        "the same glyph descriptions, found at their offsets"
    );
    assert!(noted(&backwards), "{:?}", backwards.diagnostics.sample_ops);
}

#[test]
fn an_invalid_loca_format_reads_the_long_offsets_it_holds() {
    let (font, glyphs) = donor();
    let ordered = render(page(&font, glyphs));
    let invalid = render(page(&relaid(&font, glyphs, false, 256), glyphs));
    assert!(
        invalid.pixmap.data() == ordered.pixmap.data(),
        "the long offsets are read whatever the non-zero format says"
    );
    assert!(noted(&invalid), "{:?}", invalid.diagnostics.sample_ops);
}
