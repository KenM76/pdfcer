//! `ExtractedGlyph::precise` and the provenance `*64` matrices hold a glyph
//! within 0.1 device pixel at 2,000 and 20,000 px per point near the far
//! edge of a 2,384 pt page, where the `f32` fields do not.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use pdfcer_model::document::Document;
use pdfcer_text::text_extract::{ExtractOptions, ExtractedGlyph, extract_document};

/// Device pixels per point at 200,000 % and 2,000,000 %.
const ZOOMS: [f64; 2] = [2_000.0, 20_000.0];
const BOUND_PX: f64 = 0.1;

/// `cm` and `Td` as written; their sum is the first origin.
const CM: (f64, f64) = (2000.0625, 1000.0);
const TD: (f64, f64) = (340.0611, 600.4321);
const SIZE: f64 = 12.0;
/// `/Widths [600]`: 0.6 em.
const ADVANCE: f64 = 0.6 * SIZE;
/// `-250` in the `TJ` array moves the pen 0.25 em forward.
const KERN: f64 = 0.25 * SIZE;

fn pdf() -> Vec<u8> {
    let content = format!(
        "q 1 0 0 1 {} {} cm BT /F1 12 Tf {} {} Td [(A) -250 (A)] TJ (AAAA) Tj ET Q",
        CM.0, CM.1, TD.0, TD.1
    );
    let bodies = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 2384 1684] /Contents 4 0 R \
         /Resources << /Font << /F1 5 0 R >> >> >>"
            .to_owned(),
        format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Stated-Face /FirstChar 65 \
         /LastChar 65 /Widths [600] >>"
            .to_owned(),
    ];
    let mut buf = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in bodies.iter().enumerate() {
        offsets.push(buf.len());
        buf.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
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

fn glyphs() -> Vec<ExtractedGlyph> {
    let doc = Document::from_bytes(pdf()).unwrap();
    let options = ExtractOptions::default().with_provenance(true);
    let text = extract_document(&doc, &options).unwrap();
    text.pages[0]
        .runs
        .iter()
        .flat_map(|r| r.glyphs.iter().cloned())
        .filter(|g| g.provenance.is_some())
        .collect()
}

/// The six origins in exact decimal arithmetic carried in `f64`.
fn reference() -> Vec<(f64, f64)> {
    let (x0, y) = (CM.0 + TD.0, CM.1 + TD.1);
    let mut x = x0;
    let mut out = vec![(x, y)];
    x += ADVANCE + KERN;
    out.push((x, y));
    for _ in 0..4 {
        x += ADVANCE;
        out.push((x, y));
    }
    out
}

/// The largest distance, in points, between a placement and the reference.
fn worst(glyphs: &[ExtractedGlyph], at: impl Fn(&ExtractedGlyph) -> (f64, f64)) -> f64 {
    glyphs
        .iter()
        .zip(reference())
        .map(|(g, (rx, ry))| {
            let (x, y) = at(g);
            (x - rx).abs().max((y - ry).abs())
        })
        .fold(0.0, f64::max)
}

#[test]
fn precise_origins_hold_a_tenth_of_a_pixel_where_the_f32_fields_do_not() {
    let glyphs = glyphs();
    assert_eq!(glyphs.len(), 6);
    let precise = worst(&glyphs, |g| (g.precise.x, g.precise.y));
    let narrow = worst(&glyphs, |g| (f64::from(g.x), f64::from(g.y)));
    for zoom in ZOOMS {
        println!(
            "origin at {zoom} px/pt: f64 {:.5} px, f32 {:.5} px",
            precise * zoom,
            narrow * zoom
        );
        assert!(precise * zoom <= BOUND_PX, "f64 {} px", precise * zoom);
        assert!(narrow * zoom > BOUND_PX, "f32 {} px", narrow * zoom);
    }
}

#[test]
fn the_caret_after_a_glyph_holds_a_tenth_of_a_pixel() {
    let glyphs = glyphs();
    let reference = reference();
    // The end of glyph 2 is the origin of glyph 3; of glyph 5, one advance on.
    let ends = [
        (2, reference[3]),
        (5, (reference[5].0 + ADVANCE, reference[5].1)),
    ];
    for (i, (rx, ry)) in ends {
        let (x, y) = glyphs[i].advance_end64();
        let precise = (x - rx).abs().max((y - ry).abs());
        let (x, y) = glyphs[i].advance_end();
        let narrow = (f64::from(x) - rx).abs().max((f64::from(y) - ry).abs());
        for zoom in ZOOMS {
            println!(
                "caret {i} at {zoom} px/pt: f64 {:.5} px, f32 {:.5} px",
                precise * zoom,
                narrow * zoom
            );
            assert!(precise * zoom <= BOUND_PX, "f64 {} px", precise * zoom);
        }
    }
}

#[test]
fn precise_advance_and_size_match_the_reference() {
    for g in glyphs() {
        for zoom in ZOOMS {
            assert!((g.precise.advance - ADVANCE).abs() * zoom <= BOUND_PX);
            assert!((g.precise.size - SIZE).abs() * zoom <= BOUND_PX);
        }
    }
}

#[test]
fn provenance_matrices_carry_the_operands_as_written() {
    let glyphs = glyphs();
    let p = glyphs[0].provenance.as_ref().unwrap();
    assert_eq!(p.text_matrix64, [1.0, 0.0, 0.0, 1.0, TD.0, TD.1]);
    assert_eq!(p.ctm64, [1.0, 0.0, 0.0, 1.0, CM.0, CM.1]);
    // Recomputing the origin from the `f32` pair is what drifted.
    let narrow = f64::from(p.text_matrix[4]) + f64::from(p.ctm[4]);
    let precise = p.text_matrix64[4] + p.ctm64[4];
    let reference = CM.0 + TD.0;
    for zoom in ZOOMS {
        println!(
            "provenance origin at {zoom} px/pt: f64 {:.5} px, f32 {:.5} px",
            (precise - reference).abs() * zoom,
            (narrow - reference).abs() * zoom
        );
        assert!((precise - reference).abs() * zoom <= BOUND_PX);
    }
    // The `f32` matrices are each operand narrowed, as they always were.
    #[allow(clippy::cast_possible_truncation)]
    let narrowed = [TD.0 as f32, CM.0 as f32];
    assert_eq!([p.text_matrix[4], p.ctm[4]], narrowed);
    // A later glyph's text matrix has the advance folded in.
    let later = glyphs[2].provenance.as_ref().unwrap().text_matrix64[4];
    let expected = TD.0 + 2.0 * ADVANCE + KERN;
    assert!((later - expected).abs() * 20_000.0 <= BOUND_PX);
}
