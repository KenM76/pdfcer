//! `EmfText::EmbeddedFonts`, the print route's text: an embedded font's
//! runs become glyph-index `EMR_EXTTEXTOUTW` in a rebuilt copy of the
//! program; every font that cannot be sent stays outlines, counted by
//! reason. Fixtures: the synthetic donor faces of
//! `tools/gen-subset-font-fixtures.py` and hand-built pages (`docs/LEGAL.md` §5).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeSet;
use std::sync::Arc;

use pdfcer_emf::{EmfExport, EmfOptions, EmfText, export_emf};
use pdfcer_model::document::Document;
use pdfcer_model::page_tree;
use pdfcer_render::RenderOptions;
use skrifa::MetadataProvider;

use super::export_emf_keep_text::{donor_page, fixture, fonts, i32_at, records, std14_page};

fn export(doc: &Document, text: EmfText, installed: &[&str]) -> EmfExport {
    let page = page_tree::pages(doc).unwrap().remove(0);
    let installed: BTreeSet<String> = installed.iter().map(|s| (*s).to_owned()).collect();
    let options = EmfOptions::default()
        .with_raster_dpi(144.0)
        .with_text(text)
        .with_installed_faces(Arc::new(installed));
    export_emf(doc, &page, &RenderOptions::default(), &options).unwrap()
}

fn stream(dict: &str, data: &[u8]) -> Vec<u8> {
    let mut out = format!("<< /Length {} {dict} >>\nstream\n", data.len()).into_bytes();
    out.extend_from_slice(data);
    out.extend_from_slice(b"\nendstream");
    out
}

/// A 200 × 120 pt page showing `content` with `/F1` = `font`; `extra` are
/// objects 5 onward.
fn page(font: &str, content: &str, extra: &[(u32, Vec<u8>)]) -> Document {
    let mut objects: Vec<(u32, Vec<u8>)> = vec![
        (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
        (
            2,
            format!(
                "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 200 120] \
                 /Resources << /Font << /F1 {font} >> >> >>"
            )
            .into_bytes(),
        ),
        (
            3,
            b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R >>".to_vec(),
        ),
        (4, stream("", content.as_bytes())),
    ];
    objects.extend(extra.iter().cloned());
    let mut buf = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = Vec::new();
    for (num, body) in &objects {
        offsets.push(buf.len());
        buf.extend_from_slice(format!("{num} 0 obj\n").as_bytes());
        buf.extend_from_slice(body);
        buf.extend_from_slice(b"\nendobj\n");
    }
    let xref = buf.len();
    let size = objects.len() + 1;
    buf.extend_from_slice(format!("xref\n0 {size}\n0000000000 65535 f \n").as_bytes());
    for off in offsets {
        buf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    buf.extend_from_slice(
        format!("trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
    );
    Document::from_bytes(buf).unwrap()
}

/// A simple TrueType font embedding the whole of `program` (`FontFile2`).
fn truetype_page(program: &[u8], text: &str) -> Document {
    page(
        "6 0 R",
        &format!("BT /F1 24 Tf 20 60 Td ({text}) Tj ET"),
        &[
            (5, stream(&format!("/Length1 {}", program.len()), program)),
            (
                6,
                b"<< /Type /Font /Subtype /TrueType /BaseFont /Donor /Encoding /WinAnsiEncoding \
                  /FontDescriptor 7 0 R >>"
                    .to_vec(),
            ),
            (
                7,
                b"<< /Type /FontDescriptor /FontName /Donor /Flags 32 \
                  /FontBBox [0 -200 1000 800] /ItalicAngle 0 /Ascent 800 \
                  /Descent -200 /CapHeight 700 /StemV 80 /FontFile2 5 0 R >>"
                    .to_vec(),
            ),
        ],
    )
}

/// The `Options` field and the UTF-16 units of each `EMR_EXTTEXTOUTW`.
fn glyph_runs(emf: &[u8]) -> Vec<(u32, Vec<u16>)> {
    records(emf, 0x54)
        .into_iter()
        .map(|r| {
            let n = i32_at(r, 44) as usize;
            let at = i32_at(r, 48) as usize;
            let units = (0..n)
                .map(|i| u16::from_le_bytes([r[at + 2 * i], r[at + 2 * i + 1]]))
                .collect();
            (i32_at(r, 52) as u32, units)
        })
        .collect()
}

#[test]
fn an_embedded_truetype_run_is_glyph_index_text_in_its_own_rebuilt_face() {
    let doc = donor_page("ABCA", 0);
    let out = export(&doc, EmfText::EmbeddedFonts, &[]);
    assert_eq!(out.outcome.text.runs_as_text, 1, "{:?}", out.outcome.text);
    assert_eq!(out.faces.len(), 1);
    let face = &out.faces[0];
    assert!(face.name.starts_with("pdfcer-"), "{}", face.name);
    let (_, _, weight, italic, name) = fonts(&out.emf).remove(0);
    assert_eq!(name, face.name, "the record names the face to load");
    assert_eq!((weight, italic), (0, false), "no simulated style");
    let (options, ids) = glyph_runs(&out.emf).remove(0);
    assert_eq!(options, 0x10, "ETO_GLYPH_INDEX");
    // Four glyphs, the first and last the same: ids into the rebuilt face.
    assert_eq!(ids.len(), 4);
    assert_eq!(ids[0], ids[3]);
    assert!(ids.iter().all(|&g| g != 0), "no .notdef: {ids:?}");
    // None of the added text became a path: the page has exactly the
    // paths of the base page it was added to, and as outlines it has more.
    let paths = |e: &EmfExport| records(&e.emf, 0x3B).len();
    let base = Document::from_bytes(fixture("hello.pdf")).unwrap();
    let base = export(&base, EmfText::EmbeddedFonts, &[]);
    assert_eq!(paths(&out), paths(&base), "no glyph paths");
    let outlined = export(&doc, EmfText::Outlines, &[]);
    assert!(paths(&outlined) > paths(&out));
    assert!(records(&outlined.emf, 0x54).is_empty());
    // The rebuilt program is an sfnt whose name table carries the face name.
    let font = skrifa::FontRef::new(&face.data).expect("sfnt");
    let family = font
        .localized_strings(skrifa::string::StringId::FAMILY_NAME)
        .english_or_first()
        .unwrap()
        .to_string();
    assert_eq!(family, face.name);
}

#[test]
fn a_whole_embedded_truetype_program_prints_as_text() {
    let doc = truetype_page(&fixture("text/subset-donor.ttf"), "ABC");
    let out = export(&doc, EmfText::EmbeddedFonts, &[]);
    assert_eq!(
        out.outcome.text.runs_as_text, 1,
        "{:#?}",
        out.outcome.diagnostics
    );
    assert_eq!(glyph_runs(&out.emf)[0].0, 0x10);
    assert_eq!(out.faces.len(), 1);
}

#[test]
fn a_font_whose_licence_forbids_embedding_stays_outlines() {
    let doc = truetype_page(&fixture("text/subset-fstype-restricted.ttf"), "ABC");
    let out = export(&doc, EmfText::EmbeddedFonts, &[]);
    assert!(records(&out.emf, 0x54).is_empty());
    assert!(out.faces.is_empty());
    assert_eq!(
        out.outcome.text.fallback_restricted, 1,
        "{:?}",
        out.outcome.text
    );
}

#[test]
fn a_preview_and_print_font_prints_as_text_and_is_counted() {
    let doc = truetype_page(&fixture("text/subset-fstype-preview-print.ttf"), "ABC");
    let out = export(&doc, EmfText::EmbeddedFonts, &[]);
    assert_eq!(out.outcome.text.runs_as_text, 1, "{:?}", out.outcome.text);
    assert_eq!(out.outcome.text.runs_preview_print_only, 1);
    let editable = truetype_page(&fixture("text/subset-fstype-editable.ttf"), "ABC");
    let out = export(&editable, EmfText::EmbeddedFonts, &[]);
    assert_eq!(out.outcome.text.runs_as_text, 1);
    assert_eq!(out.outcome.text.runs_preview_print_only, 0);
}

#[test]
fn a_type3_font_stays_outlines() {
    let doc = page(
        "<< /Type /Font /Subtype /Type3 /FontMatrix [0.001 0 0 0.001 0 0] \
         /FontBBox [0 0 1000 1000] /CharProcs << /sq 5 0 R >> \
         /Encoding << /Type /Encoding /Differences [65 /sq] >> \
         /FirstChar 65 /LastChar 65 /Widths [1000] /Resources << >> >>",
        "BT /F1 24 Tf 20 60 Td (AA) Tj ET",
        &[(5, stream("", b"1000 0 0 0 1000 1000 d1 0 0 1000 1000 re f"))],
    );
    let out = export(&doc, EmfText::EmbeddedFonts, &[]);
    assert!(records(&out.emf, 0x54).is_empty());
    assert!(out.faces.is_empty());
    assert_eq!(out.outcome.text.runs_as_text, 0, "{:?}", out.outcome.text);
}

#[test]
fn a_non_embedded_font_is_text_only_when_its_face_is_installed() {
    let doc = std14_page("Helvetica", "BT /F1 12 Tf 10 20 Td (Hi) Tj ET");
    let missing = export(&doc, EmfText::EmbeddedFonts, &[]);
    assert!(records(&missing.emf, 0x54).is_empty());
    assert_eq!(missing.outcome.text.fallback_not_installed, 1);
    let present = export(&doc, EmfText::EmbeddedFonts, &["Arial"]);
    assert_eq!(present.outcome.text.runs_as_text, 1);
    assert_eq!(
        glyph_runs(&present.emf)[0],
        (0, "Hi".encode_utf16().collect())
    );
    assert!(present.faces.is_empty(), "an installed face is not loaded");
}

#[test]
fn outlines_mode_ignores_the_installed_faces() {
    let doc = donor_page("ABCA", 0);
    let plain = export(&doc, EmfText::Outlines, &[]);
    let with_faces = export(&doc, EmfText::Outlines, &["Arial"]);
    assert_eq!(plain.emf, with_faces.emf);
    assert!(plain.faces.is_empty());
    assert_eq!(plain.outcome.text, Default::default());
}

/// `print` renders with hard edges by default; GDI draws the text itself,
/// so the raster's edge mode must not push a run to outlines.
#[test]
fn hard_edged_printing_still_sends_text() {
    let doc = donor_page("ABCA", 0);
    let page = page_tree::pages(&doc).unwrap().remove(0);
    let render =
        RenderOptions::default().with_edge_antialiasing(pdfcer_render::EdgeAntialiasing::Off);
    let options = EmfOptions::default()
        .with_raster_dpi(600.0)
        .with_text(EmfText::EmbeddedFonts);
    let out = export_emf(&doc, &page, &render, &options).unwrap();
    assert_eq!(out.outcome.text.runs_as_text, 1, "{:?}", out.outcome.text);
    assert_eq!(glyph_runs(&out.emf)[0].0, 0x10);
}
