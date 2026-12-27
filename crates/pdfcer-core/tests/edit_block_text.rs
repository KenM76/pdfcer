//! `EditSession::edit_block_text`: a block's whole text replaced and
//! re-wrapped (each character keeping its look, Pass 596.0), one undo entry, a preview that is the
//! commit's own plan (Pass 433.0).
//!
//! Fixture: `fixtures/synthetic/reflow/block_text.pdf` (generator
//! `tools/gen-block-text-fixtures.py`, provenance beside it).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

use pdfcer_core::edit::{CommandKind, EditSession};
use pdfcer_core::text_edit::{BlockEditError, BlockEditOptions, EditableTextModel};
use pdfcer_model::content::ContentStream;
use pdfcer_model::document::Document;
use pdfcer_model::page_tree;
use pdfcer_model::writer::SaveOptions;
use pdfcer_text::text_extract::{self, ExtractOptions};

const TAGGED: usize = 0;
const PER_LINE: usize = 1;

const LONGER: &str = "Synthetic placeholder words now make up a much longer first \
                      paragraph, so the edit must wrap the new text onto more lines \
                      than the three the block had, at the same width as before.";

fn session() -> EditSession {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/synthetic/reflow/block_text.pdf");
    let bytes = std::fs::read(path).expect("fixture: run tools/gen-block-text-fixtures.py");
    EditSession::new(Document::from_bytes(bytes).expect("parses"))
}

fn full_bytes(s: &EditSession) -> Vec<u8> {
    s.to_full_bytes(&SaveOptions::default()).expect("save").0
}

/// Each line of block 0 on `page` after a save: `(baseline, first x, text)`.
fn lines_of(s: &EditSession, page: usize) -> Vec<(f64, f64, String)> {
    let d = Document::from_bytes(full_bytes(s)).expect("reload");
    let pages = page_tree::pages(&d).expect("pages");
    let opts = ExtractOptions::default().with_provenance(true);
    let p = text_extract::extract_page(&d, &pages[page], page, &opts).expect("extract");
    let m = EditableTextModel::recognize(&p, &pdfcer_core::text_edit::reflow_recognition_options());
    let block = &m.blocks()[0];
    block
        .line_indices
        .iter()
        .map(|&li| {
            let l = &m.lines()[li];
            let x = m.glyph(l.glyphs[0]).map_or(0.0, |g| f64::from(g.x));
            (f64::from(l.baseline_y), x, m.line_text(l))
        })
        .collect()
}

/// `[q, Q, BDC+BMC, EMC, BT, ET]` in the page's content.
fn structure(s: &EditSession, page: usize) -> [usize; 6] {
    let d = Document::from_bytes(full_bytes(s)).expect("reload");
    let pages = page_tree::pages(&d).expect("pages");
    let view = d.view();
    let cs = ContentStream::from_page(&view, &pages[page]).expect("parses");
    let mut n = [0; 6];
    for op in cs.operations() {
        let i = match op.operator_name(&cs.buf) {
            Some(b"q") => 0,
            Some(b"Q") => 1,
            Some(b"BDC" | b"BMC") => 2,
            Some(b"EMC") => 3,
            Some(b"BT") => 4,
            Some(b"ET") => 5,
            _ => continue,
        };
        n[i] += 1;
    }
    n
}

#[test]
fn longer_text_rewraps_at_the_same_width_and_keeps_the_first_origin() {
    let mut s = session();
    let before = lines_of(&s, TAGGED);
    assert_eq!(before.len(), 3, "{before:?}");
    let report = s
        .text_mut()
        .edit_block_text(TAGGED, 0, LONGER, &BlockEditOptions::new())
        .expect("edit");
    assert_eq!(report.lines_before, 3);
    assert!(report.lines_after > 3, "{report:?}");
    let after = lines_of(&s, TAGGED);
    assert_eq!(after.len(), report.lines_after, "{after:?}");
    assert!(
        (after[0].0 - before[0].0).abs() < 0.01,
        "first baseline kept"
    );
    assert!((after[0].1 - before[0].1).abs() < 0.01, "first x kept");
    let joined: Vec<&str> = after.iter().map(|l| l.2.as_str()).collect();
    assert_eq!(
        joined.join(" "),
        LONGER.split_whitespace().collect::<Vec<_>>().join(" ")
    );
    assert!(
        report.overflow_pt.is_some_and(|o| o > 0.0),
        "taller block disclosed"
    );
    assert_eq!(report.base_font, "Helvetica");
    assert_eq!(report.tagged_mcid, Some(0));
    assert!(
        report
            .disclosures
            .iter()
            .any(|d| d.contains("wrapped from 3 to")),
        "{:?}",
        report.disclosures
    );
    let mut seen = std::collections::HashSet::new();
    assert!(
        report.disclosures.iter().all(|d| seen.insert(d)),
        "each disclosure once: {:?}",
        report.disclosures
    );
}

#[test]
fn one_undo_restores_the_original_bytes() {
    let mut s = session();
    let original = full_bytes(&s);
    s.text_mut()
        .edit_block_text(TAGGED, 0, LONGER, &BlockEditOptions::new())
        .expect("edit");
    assert_ne!(full_bytes(&s), original);
    assert_eq!(s.revision().undo_kinds().len(), 1, "one undo entry");
    assert!(matches!(
        s.history_mut().undo(),
        Some(CommandKind::EditBlockText {
            lines_before: 3,
            ..
        })
    ));
    assert_eq!(full_bytes(&s), original);
}

#[test]
fn the_preview_is_the_commit() {
    let mut s = session();
    let opts = BlockEditOptions::new().with_wrap_width(180.0);
    let preview = s
        .text()
        .edit_block_text_preview(TAGGED, 0, LONGER, &opts)
        .expect("preview");
    let report = s
        .text_mut()
        .edit_block_text(TAGGED, 0, LONGER, &opts)
        .expect("edit");
    assert_eq!(preview.report, report);
    let after = lines_of(&s, TAGGED);
    assert_eq!(after.len(), preview.lines.len());
    for (got, want) in after.iter().zip(&preview.lines) {
        assert_eq!(got.2, want.text);
        assert!(
            (got.0 - want.baseline_y).abs() < 0.01,
            "{got:?} vs {want:?}"
        );
        assert!((got.1 - want.origin_x).abs() < 0.01, "{got:?} vs {want:?}");
    }
    let chars: usize = preview.lines.iter().map(|l| l.text.chars().count()).sum();
    let glyphs: Vec<_> = preview.runs.iter().flat_map(|r| &r.glyphs).collect();
    assert_eq!(glyphs.len(), chars, "a glyph per code");
    let first = &preview.runs[0].glyphs[0];
    assert!((first.matrix[4] - preview.lines[0].origin_x).abs() < 0.01);
    assert!((first.matrix[5] - preview.lines[0].baseline_y).abs() < 0.01);
}

#[test]
fn an_unencodable_character_refuses_the_whole_edit_by_name() {
    let mut s = session();
    let original = full_bytes(&s);
    let err = s
        .text_mut()
        .edit_block_text(
            TAGGED,
            0,
            "Plain words then \u{3A9} and \u{3042}.",
            &BlockEditOptions::new(),
        )
        .expect_err("WinAnsi Helvetica has neither");
    assert!(matches!(err, BlockEditError::Text(_)), "{err:?}");
    let msg = err.to_string();
    assert!(msg.contains('\u{3A9}') && msg.contains('\u{3042}'), "{msg}");
    assert_eq!(s.revision().undo_kinds().len(), 0);
    assert_eq!(full_bytes(&s), original, "the session is unchanged");
}

#[test]
fn nesting_balances_and_the_next_paragraph_stays() {
    let mut s = session();
    let before = structure(&s, TAGGED);
    let second = {
        let d = Document::from_bytes(full_bytes(&s)).expect("reload");
        let pages = page_tree::pages(&d).expect("pages");
        let p = text_extract::extract_page(&d, &pages[0], 0, &ExtractOptions::default()).unwrap();
        p.runs
            .iter()
            .find(|r| r.text.starts_with("A second"))
            .map(|r| r.glyphs[0].y)
    };
    s.text_mut()
        .edit_block_text(
            TAGGED,
            0,
            "Short.\nTwo paragraphs.",
            &BlockEditOptions::new(),
        )
        .expect("edit");
    let after = structure(&s, TAGGED);
    assert_eq!(after[0], after[1], "q/Q balance");
    assert_eq!(after[2], after[3], "BDC/EMC balance");
    assert_eq!(after[2], before[2], "the enclosing sequences are kept");
    assert_eq!(after[4], before[4] - 2, "three text objects became one");
    let lines = lines_of(&s, TAGGED);
    assert_eq!(lines.len(), 2, "\\n is a paragraph break: {lines:?}");
    let d = Document::from_bytes(full_bytes(&s)).expect("reload");
    let pages = page_tree::pages(&d).expect("pages");
    let p = text_extract::extract_page(&d, &pages[0], 0, &ExtractOptions::default()).unwrap();
    let moved = p
        .runs
        .iter()
        .find(|r| r.text.starts_with("A second"))
        .map(|r| r.glyphs[0].y);
    assert_eq!(moved, second, "the paragraph after the block does not move");
}

#[test]
fn per_line_marked_content_is_removed_with_its_lines_and_disclosed() {
    let mut s = session();
    let before = structure(&s, PER_LINE);
    let report = s
        .text_mut()
        .edit_block_text(PER_LINE, 0, "Replaced.", &BlockEditOptions::new())
        .expect("edit");
    assert_eq!(report.marked_content_removed, 2, "the inner two sequences");
    let after = structure(&s, PER_LINE);
    assert_eq!(after[2], after[3]);
    assert_eq!(after[2], before[2] - 2);
    assert!(
        report
            .disclosures
            .iter()
            .any(|d| d.contains("marked-content")),
        "{:?}",
        report.disclosures
    );
}

#[test]
fn a_point_names_its_block_and_text() {
    let s = session();
    let hit = s
        .text()
        .block_at_point(TAGGED, 100.0, 701.0)
        .expect("ok")
        .expect("a block");
    assert_eq!(hit.block_index, 0);
    assert!(
        hit.text.starts_with("Synthetic placeholder words"),
        "{}",
        hit.text
    );
    assert!(!hit.text.contains('\n'));
    let second = s
        .text()
        .block_at_point(TAGGED, 100.0, 562.0)
        .expect("ok")
        .expect("a block");
    assert_eq!(second.block_index, 1);
    assert_eq!(
        s.text().block_at_point(TAGGED, 500.0, 100.0).expect("ok"),
        None
    );
}

/// A three-line paragraph; `mid` is shown between "quick " and "brown".
fn paragraph(mid: &str) -> EditSession {
    let content = format!(
        "BT /F1 12 Tf 14 TL 72 700 Td (The quick ) Tj {mid} (brown fox jumps over) Tj \
         T* (the lazy dog and runs into) Tj T* (the forest at dusk.) Tj ET\n"
    );
    EditSession::new(super::block_layout::doc_from_pages(&[&content], 0))
}

/// `looks` from the hit and from the preview, before anything is written.
fn looks_of(s: &EditSession) -> (Option<usize>, usize, Vec<String>) {
    let hit = s
        .text()
        .block_at_point(0, 100.0, 701.0)
        .expect("ok")
        .expect("a block");
    let preview = s
        .text()
        .edit_block_text_preview(
            0,
            hit.block_index,
            "New text.",
            &BlockEditOptions::default(),
        )
        .expect("previews");
    (hit.looks, preview.report.looks, preview.report.disclosures)
}

#[test]
fn a_uniform_paragraph_has_one_look() {
    let (hit, preview, disclosures) = looks_of(&paragraph(""));
    assert_eq!((hit, preview), (Some(1), 1));
    assert!(
        !disclosures.iter().any(|d| d.contains("mixed")),
        "{disclosures:?}"
    );
}

#[test]
fn a_word_in_a_second_colour_is_a_second_look() {
    let (hit, preview, disclosures) = looks_of(&paragraph("1 0 0 rg (red ) Tj 0 g"));
    assert_eq!((hit, preview), (Some(2), 2));
    assert!(
        disclosures.iter().any(|d| d.contains("2 looks are kept")),
        "{disclosures:?}"
    );
}

#[test]
fn stroke_colour_and_horizontal_scale_alone_count_as_looks() {
    for mid in ["1 0 0 RG (red ) Tj 0 G", "90 Tz (narrow ) Tj 100 Tz"] {
        let (hit, preview, _) = looks_of(&paragraph(mid));
        assert_eq!((hit, preview), (Some(2), 2), "{mid}");
    }
}

/// One Helvetica 12 block, one `Tj` per line, 14 pt leading.
fn block_of(lines: &[&str]) -> EditSession {
    let body: Vec<String> = lines.iter().map(|l| format!("({l}) Tj")).collect();
    let content = format!("BT /F1 12 Tf 14 TL 72 700 Td {} ET\n", body.join(" T* "));
    EditSession::new(super::block_layout::doc_from_pages(&[&content], 0))
}

#[test]
fn lines_too_full_for_the_next_word_read_as_wraps() {
    use pdfcer_core::text_edit::LineEnd;
    let s = block_of(&[
        "Alpha bravo charlie delta echo",
        "foxtrotgolfhotelindia juliet kilo",
        "lima mike.",
    ]);
    let hit = s
        .text()
        .block_at_point(0, 100.0, 701.0)
        .expect("ok")
        .expect("a block");
    assert_eq!(hit.line_ends, [LineEnd::Wrap, LineEnd::Wrap, LineEnd::Last]);
    assert_eq!(
        hit.text,
        "Alpha bravo charlie delta echo foxtrotgolfhotelindia juliet kilo lima mike."
    );
}

#[test]
fn a_short_line_the_next_word_would_have_joined_reads_as_a_break() {
    use pdfcer_core::text_edit::LineEnd;
    let s = block_of(&[
        "Dear reader,",
        "Alpha bravo charlie delta echo foxtrot",
        "golfhotelindiajuliet kilo.",
    ]);
    let hit = s
        .text()
        .block_at_point(0, 100.0, 701.0)
        .expect("ok")
        .expect("a block");
    assert_eq!(
        hit.line_ends,
        [LineEnd::Break, LineEnd::Wrap, LineEnd::Last]
    );
    assert_eq!(
        hit.text,
        "Dear reader,\nAlpha bravo charlie delta echo foxtrot golfhotelindiajuliet kilo."
    );
    assert_eq!(LineEnd::Break.as_str(), "break");
}

#[test]
fn a_block_rewritten_with_its_own_spelling_keeps_its_breaks() {
    let mut s = block_of(&[
        "Dear reader,",
        "Alpha bravo charlie delta echo foxtrot",
        "golfhotelindiajuliet kilo.",
    ]);
    let before = s
        .text()
        .block_at_point(0, 100.0, 701.0)
        .expect("ok")
        .expect("a block");
    s.text_mut()
        .edit_block_text(
            0,
            before.block_index,
            &before.text,
            &BlockEditOptions::default(),
        )
        .expect("edits");
    let after = s
        .text()
        .block_at_point(0, 100.0, 701.0)
        .expect("ok")
        .expect("a block");
    assert_eq!(after.text, before.text);
    assert_eq!(after.line_ends, before.line_ends);
}

#[test]
fn a_break_typed_after_a_full_line_reads_back_exactly() {
    use pdfcer_core::text_edit::{LineEnd, LineEndSource};
    let mut s = block_of(&[
        "Alpha bravo charlie delta echo foxtrot",
        "golf hotel india juliet kilo lima.",
    ]);
    let before = s
        .text()
        .block_at_point(0, 100.0, 701.0)
        .expect("ok")
        .expect("a block");
    assert_eq!(before.line_end_source, LineEndSource::Inferred);
    assert_eq!(before.line_gaps, None);
    let text = "Alpha bravo charlie delta echo foxtrot\ngolf hotel india juliet kilo lima.";
    s.text_mut()
        .edit_block_text(0, before.block_index, text, &BlockEditOptions::default())
        .expect("edits");
    let after = s
        .text()
        .block_at_point(0, 100.0, 701.0)
        .expect("ok")
        .expect("a block");
    assert_eq!(after.line_end_source, LineEndSource::Marked);
    assert_eq!(after.line_ends, [LineEnd::Break, LineEnd::Last]);
    assert_eq!(after.text, text);
    assert_eq!(LineEndSource::Marked.as_str(), "marked");
}

#[test]
fn a_marked_block_keeps_its_wraps_and_its_blank_lines() {
    use pdfcer_core::text_edit::LineEndSource;
    let mut s = block_of(&[
        "Alpha bravo charlie delta echo foxtrot",
        "golf hotel india juliet kilo lima.",
    ]);
    let text = "Dear reader,\n\nAlpha bravo charlie delta echo foxtrot golf hotel india.";
    s.text_mut()
        .edit_block_text(0, 0, text, &BlockEditOptions::default())
        .expect("edits");
    let after = s
        .text()
        .block_at_point(0, 100.0, 701.0)
        .expect("ok")
        .expect("a block");
    assert_eq!(after.line_end_source, LineEndSource::Marked);
    assert_eq!(after.text, text);
    let gaps = after.line_gaps.as_deref().expect("marked");
    assert_eq!(gaps.len() + 1, after.line_ends.len());
    assert_eq!(gaps.first(), Some(&2), "a break and one blank line");
    assert!(
        gaps.iter().skip(1).all(|&g| g == 0),
        "the rest wrap: {gaps:?}"
    );
    let d = Document::from_bytes(full_bytes(&s)).expect("reload");
    let view = d.view();
    let pages = page_tree::pages_in(&view).expect("pages");
    let cs = ContentStream::from_page(&view, &pages[0]).expect("parses");
    let content = String::from_utf8_lossy(&cs.buf).into_owned();
    assert_eq!(content.matches("/pdfc_TextBlock MP").count(), 1);
    assert_eq!(content.matches("/pdfc_Break MP").count(), 2);
}

#[test]
fn a_block_after_a_blank_line_block_is_still_the_one_edited() {
    let content = "BT /F1 12 Tf 72 700 Td (Alpha bravo charlie) Tj ET\n\
                   BT /F1 12 Tf 14 TL 72 560 Td (Second paragraph) Tj T* (its next line) Tj \
                   T* (and a last) Tj ET\n";
    let mut s = EditSession::new(super::block_layout::doc_from_pages(&[content], 0));
    let first = "Dear reader,\n\nAlpha bravo charlie delta echo foxtrot golf hotel india.";
    s.text_mut()
        .edit_block_text(0, 0, first, &BlockEditOptions::default())
        .expect("edits the first");
    let second = s
        .text()
        .block_at_point(0, 80.0, 561.0)
        .expect("ok")
        .expect("a block");
    assert_eq!(
        second.block_index, 1,
        "the blank line did not split block 0"
    );
    s.text_mut()
        .edit_block_text(
            0,
            second.block_index,
            "Changed.",
            &BlockEditOptions::default(),
        )
        .expect("edits the second");
    let hit = |y| {
        s.text()
            .block_at_point(0, 80.0, y)
            .expect("ok")
            .map(|h| h.text)
    };
    assert_eq!(hit(701.0).as_deref(), Some(first));
    assert_eq!(hit(561.0).as_deref(), Some("Changed."));
}
