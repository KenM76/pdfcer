//! Reflow that keeps line breaks, and the leading refusals beside it, driven
//! through the session (the undo-able command) and the free engines.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use pdfcer_core::edit::EditSession;
use pdfcer_core::text_edit::{
    AddTextError, AddTextRequest, BlockAlignment, LineBreaks, PageTemplate, PlaceTextError,
    ReflowApplyError, ReflowError, ReflowRequest, add_text,
};
use pdfcer_fonts::fontdata::Std14;
use pdfcer_model::document::Document;
use pdfcer_model::page_tree;
use pdfcer_model::writer::SaveOptions;
use pdfcer_pageops::InsertPosition;
use pdfcer_text::text_extract::{self, ExtractOptions};

/// A one-page Courier PDF whose page paints `content`. Courier at 10 pt
/// advances 6 pt a glyph, so every x below is hand-computable.
fn pdf(content: &str) -> Vec<u8> {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 612 792] >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /Contents 4 0 R \
         /Resources << /Font << /F1 5 0 R >> >> >>"
            .to_owned(),
        format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>"
            .to_owned(),
    ];
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref_at = out.len();
    out.extend_from_slice(b"xref\n0 6\n0000000000 65535 f \n");
    for off in offsets {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!("trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n").as_bytes(),
    );
    out
}

/// Three right-aligned lines whose lengths differ by 3 pt: inside the
/// alignment tolerance, so a refill reads the paragraph as left-aligned.
fn right_aligned() -> Vec<u8> {
    pdf("BT /F1 10 Tf 204 740 Td (alpha beta gamma) Tj ET\n\
         BT /F1 10 Tf 207 728 Td (delta epsi kappa) Tj ET\n\
         BT /F1 10 Tf 204 716 Td (omega sigma zeta) Tj ET\n")
}

/// Page 0's lines, top first: `(baseline y, first glyph x, text)`, positions
/// in hundredths of a point.
fn lines(bytes: &[u8]) -> Vec<(i64, i64, String)> {
    let doc = Document::from_bytes(bytes.to_vec()).expect("reloads");
    let pages = page_tree::pages(&doc).expect("page tree");
    let page = text_extract::extract_page(&doc, &pages[0], 0, &ExtractOptions::default())
        .expect("extract");
    let mut glyphs: Vec<(i64, i64, u8)> = page
        .runs
        .iter()
        .flat_map(|r| &r.glyphs)
        .map(|g| {
            let hundredths = |v: f32| (f64::from(v) * 100.0).round() as i64;
            (hundredths(g.y), hundredths(g.x), g.code as u8)
        })
        .collect();
    glyphs.sort_by_key(|&(y, x, _)| (-y, x));
    let mut out: Vec<(i64, i64, String)> = Vec::new();
    for (y, x, code) in glyphs {
        match out.last_mut() {
            Some(line) if line.0 == y => line.2.push(char::from(code)),
            _ => out.push((y, x, char::from(code).to_string())),
        }
    }
    out
}

fn saved(session: &EditSession) -> Vec<u8> {
    session
        .to_incremental_bytes(&SaveOptions::identity())
        .expect("save")
        .0
}

#[test]
fn a_kept_reflow_saves_the_same_lines_at_a_new_gap_and_undoes_to_the_original() {
    let src = right_aligned();
    let mut s = EditSession::new(Document::from_bytes(src.clone()).unwrap());
    let req = ReflowRequest::new()
        .with_leading(18.0)
        .with_line_breaks(LineBreaks::Keep);
    let report = s
        .text_mut()
        .reflow_block(0, 0, &req)
        .expect("reflow commits");
    assert_eq!(report.line_breaks, LineBreaks::Keep);

    // Saved and reopened: each line keeps its words and its x.
    assert_eq!(
        lines(&saved(&s)),
        [
            (74000, 20400, "alpha beta gamma".to_owned()),
            (72200, 20700, "delta epsi kappa".to_owned()),
            (70400, 20400, "omega sigma zeta".to_owned()),
        ]
    );

    assert!(s.history_mut().undo().is_some(), "one undo-able command");
    assert!(
        s.revision().dirty_set().is_empty(),
        "undo restores the model"
    );
    assert_eq!(saved(&s), src, "undo restores the original bytes");
}

#[test]
fn the_session_refuses_an_unusable_leading_and_changes_nothing() {
    let mut s = EditSession::new(Document::from_bytes(right_aligned()).unwrap());
    for bad in [f64::NAN, f64::INFINITY, 0.0, -2.0] {
        let err = s
            .text_mut()
            .reflow_block(0, 0, &ReflowRequest::new().with_leading(bad))
            .unwrap_err();
        assert!(
            matches!(err, ReflowApplyError::Preview(ReflowError::BadLeading(_))),
            "leading {bad}: {err}"
        );
    }
    assert!(s.revision().dirty_set().is_empty());
}

#[test]
fn added_text_refuses_an_unusable_leading_at_a_point_and_in_a_box() {
    let doc = Document::from_bytes(right_aligned()).unwrap();
    for bad in [f64::NAN, f64::INFINITY, 0.0, -3.0] {
        let point = AddTextRequest::new(0, (72.0, 600.0), "one line").with_leading(Some(bad));
        let boxed = point.clone().with_box(72.0, 500.0, 200.0, 100.0);
        for req in [point, boxed] {
            let got = add_text(&doc, &req).map(|o| o.report.disclosures);
            assert!(
                matches!(got, Err(AddTextError::InvalidLeading(_))),
                "leading {bad}: {got:?}"
            );
        }
    }
}

#[test]
fn point_text_says_which_of_leading_and_alignment_it_did_not_apply() {
    let doc = Document::from_bytes(right_aligned()).unwrap();
    let plain = AddTextRequest::new(0, (72.0, 600.0), "one line");
    let quiet = add_text(&doc, &plain)
        .unwrap()
        .report
        .disclosures
        .join("\n");
    assert!(!quiet.contains("NOT applied"), "{quiet}");

    let req = plain
        .with_leading(Some(20.0))
        .with_alignment(BlockAlignment::Right);
    let out = add_text(&doc, &req).unwrap();
    let said = out.report.disclosures.join("\n");
    assert!(said.contains("leading 20.00pt was NOT applied"), "{said}");
    assert!(said.contains("alignment right was NOT applied"), "{said}");
    // The run starts at the anchor: the alignment moved nothing.
    let added = lines(&out.bytes);
    assert!(
        added.contains(&(60000, 7200, "one line".to_owned())),
        "{added:?}"
    );
}

#[test]
fn placed_text_refuses_an_unusable_leading() {
    for bad in [f64::NAN, f64::INFINITY, 0.0, -1.0] {
        let mut s = EditSession::new(Document::from_bytes(right_aligned()).unwrap());
        let template = PageTemplate::new()
            .with_font(Std14::Helvetica)
            .with_leading(Some(bad));
        let got = s
            .text_mut()
            .place_text("some words to place", &template, InsertPosition::End);
        assert!(
            matches!(got, Err(PlaceTextError::InvalidLeading(_))),
            "leading {bad}: {got:?}"
        );
        assert!(s.revision().dirty_set().is_empty());
    }
}
