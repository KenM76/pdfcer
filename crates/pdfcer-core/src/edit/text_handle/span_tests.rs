//! Session-level span edits: a match across show operators a CAD exporter
//! wobbles between, and the narrowed preview of a spanning edit.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::edit::EditSession;
use crate::text_edit::{EditOptions, EditRequest};
use pdfcer_model::document::Document;

/// A minimal one-page PDF with a Helvetica (WinAnsi, non-embedded) run.
fn helvetica_pdf(content: &str) -> Document {
    let stream = format!(
        "<< /Length {} >>\nstream\n{content}\nendstream",
        content.len()
    );
    Document::from_bytes(pdfcer_forms::test_support::build_pdf_bytes(&[
        (1, "<< /Type /Catalog /Pages 2 0 R >>"),
        (
            2,
            "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 612 792] \
             /Resources << /Font << /F1 5 0 R >> >> >>",
        ),
        (3, "<< /Type /Page /Parent 2 0 R /Contents 4 0 R >>"),
        (4, &stream),
        (
            5,
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
        ),
    ]))
    .expect("loads")
}

/// A note split across show operators the way a real CAD exporter splits one
/// — re-stating `Tz` and nudging `Td`'s vertical by a float round-trip
/// between every fragment.
///
/// The numbers are measured from an operator's SOLIDWORKS drawing that cannot
/// be committed (rule 7): `Tz` wobbling in the fifth decimal around 100, and
/// a `Td` vertical of `-0.00661` against a 13.22835 text scale — the larger
/// drift on that page, and the one a flat tolerance missed.
fn wobbling_note() -> Document {
    helvetica_pdf(concat!(
        "BT /F1 1 Tf 13.22835 0 0 13.22835 72 700 Tm\n",
        "99.99553 Tz (#3 BOLT ITEM ) Tj\n",
        "100.03006 Tz 7.15247 -0.00661 Td (14) Tj\n",
        "99.97365 Tz 1.70167 0.00661 Td (  IN PLACE.) Tj\n",
        "ET\n",
    ))
}

/// `ITEM 14` spans two fragments whose `Tz` and baseline wobble; the edit
/// must reach it rather than refuse text plainly on the page.
#[test]
fn a_reference_split_across_wobbling_fragments_is_editable() {
    let mut s = EditSession::new(wobbling_note());
    // The change must straddle the fragment boundary: `ITEM 14` -> `ITEM 16`
    // narrows to the `4` alone, which sits in one operator.
    let report = s
        .text_mut()
        .edit_text(
            &EditRequest::find_replace(0, "ITEM 14", "ITEMS 24"),
            &EditOptions::default(),
        )
        .expect("a reference split across fragments must be editable");
    assert!(
        report.operators_spanned >= 2,
        "the edit must have SPANNED fragments — matching inside one means the \
         fixture stopped reproducing the defect: {report:?}"
    );
}

/// The drift tolerance is in unscaled text units while `a[5]` carries the
/// drift multiplied by the matrix's y scale; the same content at a 1.0 text
/// scale must behave identically.
#[test]
fn the_drift_tolerance_scales_with_the_text_matrix() {
    let mut s = EditSession::new(helvetica_pdf(concat!(
        "BT /F1 1 Tf 1 0 0 1 72 700 Tm\n",
        "99.99553 Tz (#3 BOLT ITEM ) Tj\n",
        "100.03006 Tz 7.15247 -0.00661 Td (14) Tj\n",
        "ET\n",
    )));
    s.text_mut()
        .edit_text(
            &EditRequest::find_replace(0, "ITEM 14", "ITEM 16"),
            &EditOptions::default(),
        )
        .expect("the same wobble at a 1.0 text scale must span too");
}

/// The tolerance must not swallow a real line break: the note's genuine
/// leading is three orders of magnitude beyond the drift.
#[test]
fn a_real_line_break_still_separates_two_lines() {
    let mut s = EditSession::new(helvetica_pdf(concat!(
        "BT /F1 1 Tf 13.22835 0 0 13.22835 72 700 Tm\n",
        "99.99553 Tz (FIRST LINE) Tj\n",
        "99.99553 Tz 0 -1.72646 Td (SECOND LINE) Tj\n",
        "ET\n",
    )));
    assert!(
        s.text_mut()
            .edit_text(
                &EditRequest::find_replace(0, "FIRST LINESECOND", "X"),
                &EditOptions::default(),
            )
            .is_err(),
        "a real line break must still end a span — if this succeeds the \
         tolerance has grown past the leading it must never reach"
    );
}

/// The session's preview of a spanning edit names the narrowed part the
/// planner rewrites (`pdfcer-text-edit` pins the narrowing itself).
#[test]
fn a_narrowed_preview_names_the_rewritten_part() {
    let doc = helvetica_pdf(concat!(
        "BT /F1 12 Tf 72 700 Td (Date Premises ) Tj ET\n",
        "BT /F1 12 Tf 160 700 Td (Required____ ) Tj ET\n",
    ));
    let find = "Date Premises Required____ ";
    // `(Date Premises ) Tj`: a pinned request may cross `ET`.
    let first = pdfcer_model::span::ByteSpan { start: 23, len: 19 };
    let req = EditRequest::spanning_from(0, first, find, &format!("{find}_"));
    let s = EditSession::new(doc);
    let preview = s
        .text()
        .edit_text_preview(&req, &EditOptions::default())
        .unwrap();
    assert_eq!(preview.rewritten, Some((26..27, " _".to_owned())));
    assert_eq!(preview.glyphs.len(), 2);
}
