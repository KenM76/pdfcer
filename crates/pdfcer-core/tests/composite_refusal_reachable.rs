//! Composite (`/Type0` / CIDFont) runs: what edits, and what is refused.
//!
//! # What this file used to pin, and why it changed
//!
//! It asserted that editing ANY composite run refused by name rather than
//! reporting `NoMatch`. That was the right test while composite runs were
//! uneditable: the defect it caught was `edit-text` classifying the font
//! *after* `match_run`, so an operator whose text was plainly on the page was
//! told it was absent — two different problems, two different next actions,
//! and only the wrong one on offer.
//!
//! Composite runs are editable as of Pass 29.0, so "every composite refuses"
//! is no longer true and the test would have been asserting a limitation
//! instead of a guarantee. The guarantees worth pinning now are two:
//!
//! 1. a composite font whose `/ToUnicode` **inverts** is genuinely editable,
//!    end to end, verified by reading the text back rather than by a success
//!    return;
//! 2. a composite font whose map **cannot** be inverted is refused BY NAME,
//!    with the obstruction stated — because that is a property of the font
//!    that no amount of pdfcer work will fix, and an operator needs to know
//!    which kind of "no" they are looking at (R110).
//!
//! # The fixture that had to be built for this
//!
//! Neither existing composite fixture could carry test 2 once editing worked.
//! The injective one now EDITS — it is test 1. The no-`/ToUnicode` one cannot
//! serve either, and the reason is worth stating because it is not obvious:
//! its text does not decode at all, so no anchor is ever found and `NoMatch`
//! is the honest answer — the test would pass without ever reaching the
//! refusal. So `cidfonttype2-noninjective-tounicode.pdf` exists: two CIDs
//! mapping to the same character, a map that is present and decodable and
//! still not a function.

use std::path::{Path, PathBuf};

use pdfcer_core::text_edit::{EditError, EditOptions, EditRequest, RInvTrigger, edit_text};
use pdfcer_model::document::Document;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/synthetic/text")
        .join(name)
}

fn load(name: &str) -> Document {
    let path = fixture(name);
    let bytes =
        std::fs::read(&path).unwrap_or_else(|e| panic!("missing fixture {}: {e}", path.display()));
    Document::from_bytes(bytes).expect("fixture parses")
}

/// **The capability.** An invertible composite font edits, end to end.
///
/// Asserted by reading the text back out of the SAVED document, not by the
/// call returning `Ok`. A composite edit that wrote the wrong CIDs would
/// return `Ok` and render confidently wrong glyphs — the failure mode this
/// whole encoding path exists to avoid — and only a round trip catches it.
#[test]
fn an_invertible_composite_run_is_editable_end_to_end() {
    let doc = load("composite-editable.pdf");
    let out = edit_text(
        &doc,
        &EditRequest::find_replace(0, "ABC", "CBA"),
        &EditOptions::default(),
    )
    .expect("an invertible composite font must be editable");

    let edited = Document::from_bytes(out.bytes).expect("the edited document re-parses");
    let pages = pdfcer_model::page_tree::pages(&edited).expect("pages");
    let page = pages.first().expect("one page");
    let text = pdfcer_text::text_extract::extract_page(
        &edited,
        page,
        0,
        &pdfcer_text::text_extract::ExtractOptions::default(),
    )
    .expect("the edited page still yields text")
    .runs
    .iter()
    .map(|r| r.text.clone())
    .collect::<String>();
    assert!(
        text.contains("CBA"),
        "the replacement must be readable back out of the saved file; got {text:?}"
    );
    assert!(
        !text.contains("ABC"),
        "the original must be gone, not merely overdrawn; got {text:?}"
    );
}

/// **The refusal that remains, and must.** A non-injective map is refused by
/// name, naming the obstruction, when the replacement adds the ambiguous
/// character (one left in place keeps its own code).
///
/// Two codes map to the same character, so writing that character back has no
/// single answer. Guessing would emit a real, wrong glyph — indistinguishable
/// from correct output on screen, which is exactly why this refuses instead.
#[test]
fn a_non_injective_composite_fonts_ambiguous_character_is_refused_by_name() {
    let doc = load("cidfonttype2-noninjective-tounicode.pdf");
    let err = edit_text(
        &doc,
        &EditRequest::find_replace(0, "A", "AA"),
        &EditOptions::default(),
    )
    .expect_err("a font whose map is not a function must not be edited");

    match err {
        EditError::Refused(r) => {
            // `Pass 256.1`: the refusal is now PER CHARACTER. The font is
            // accepted (nothing else in it is ambiguous), and the request
            // fails at the one character two codes produce, naming both.
            assert_eq!(r.trigger, RInvTrigger::Ambiguous);
            assert_eq!(r.character, Some('A'));
            let msg = r.message;
            assert!(
                msg.contains("different codes") && msg.contains("1, 2"),
                "the refusal must name the obstruction and the codes: {msg}"
            );
            // R110: the operator has to be able to tell "this font can never
            // be edited" from "pdfcer cannot do it yet". This is the first.
            assert!(
                !msg.contains("does not handle"),
                "this refusal is about the FONT, and must not read as a pdfcer \
                 limitation the operator could wait out: {msg}"
            );
            // A message with runs of spaces has been shipped three times in
            // this project from `\`-continuations in format strings.
            assert!(
                !msg.contains("  "),
                "the message must not contain collapsed-continuation whitespace: {msg}"
            );
        }
        other => panic!("expected the composite refusal, got {other:?}"),
    }
}

/// The positive control: a SIMPLE embedded font still edits.
///
/// The change reorders and rewrites a shared code path, so the way it could go
/// wrong is by breaking the path that has always worked — which would satisfy
/// both assertions above while breaking in-place editing for every document
/// that has ever worked.
#[test]
fn a_simple_font_run_still_edits() {
    let doc = load("subset-simple-embedded.pdf");
    let out = edit_text(
        &doc,
        &EditRequest::find_replace(0, "ABC", "ACB"),
        &EditOptions::default(),
    )
    .expect("a simple embedded font must still be editable");
    assert!(!out.bytes.is_empty());
    Document::from_bytes(out.bytes).expect("the edited document must re-parse");
}

/// A vertical-writing composite run is refused as vertical on every route,
/// not edited with horizontal advances. The fixture is the editable one with
/// its predefined CMap renamed `Identity-V` — a same-length byte swap, so the
/// font differs from the editable control in writing mode alone.
#[test]
fn a_vertical_composite_run_is_refused_as_vertical_on_every_route() {
    use pdfcer_core::edit::EditSession;
    use pdfcer_core::text_edit::UnsupportedCause;

    let path = fixture("composite-editable.pdf");
    let bytes = std::fs::read(&path).expect("fixture");
    let at = bytes
        .windows(10)
        .position(|w| w == b"Identity-H")
        .expect("the fixture names Identity-H");
    let mut vertical = bytes.clone();
    vertical[at + 9] = b'V';
    let doc = Document::from_bytes(vertical).expect("fixture parses");
    let req = EditRequest::find_replace(0, "ABC", "CBA");

    let err = edit_text(&doc, &req, &EditOptions::default()).expect_err("vertical must refuse");
    assert!(
        matches!(
            err,
            EditError::Unsupported(UnsupportedCause::VerticalWriting)
        ),
        "{err:?}"
    );

    let s = EditSession::new(doc);
    let err = s
        .text()
        .edit_text_preview(&req, &EditOptions::default())
        .expect_err("the preview must refuse too");
    assert!(
        matches!(
            err,
            EditError::Unsupported(UnsupportedCause::VerticalWriting)
        ),
        "{err:?}"
    );

    let rep = s
        .text()
        .run_repertoire(0, "ABC", None)
        .expect("an answer, not an error");
    assert!(rep.accepted.is_empty(), "a vertical run accepts nothing");
    assert_eq!(rep.cause, Some(UnsupportedCause::VerticalWriting));
}

/// Reflow names vertical writing too, rather than the generic composite
/// refusal, so the shell gives one reason on every route.
#[test]
fn reflow_of_a_vertical_composite_block_is_refused_as_vertical() {
    use pdfcer_core::edit::EditSession;
    use pdfcer_core::text_edit::{ReflowApplyError, ReflowRequest, UnsupportedCause};

    let mut bytes = std::fs::read(fixture("composite-editable.pdf")).expect("fixture");
    let at = bytes
        .windows(10)
        .position(|w| w == b"Identity-H")
        .expect("the fixture names Identity-H");
    bytes[at + 9] = b'V';
    let mut s = EditSession::new(Document::from_bytes(bytes).expect("fixture parses"));
    let err = s
        .text_mut()
        .reflow_block(0, 0, &ReflowRequest::default())
        .expect_err("vertical must refuse");
    assert!(
        matches!(
            err,
            ReflowApplyError::Unsupported(UnsupportedCause::VerticalWriting)
        ),
        "{err:?}"
    );
}

/// A size change on a two-byte (`Identity-H`) run keeps its codes two bytes
/// wide (G207): the run reads back as the same text, and its embedded
/// descendant program is reported as embedded. Codes below 256 are the case
/// that a one-byte emitter silently halves.
#[test]
fn a_size_change_on_a_composite_run_keeps_its_text_and_embedding() {
    use pdfcer_core::text_edit::{EditGlyphSource, FormatOptions, FormatRequest, set_format};
    let doc = load("composite-editable.pdf");
    let out = set_format(
        &doc,
        &FormatRequest::new(0, "ABC").size(36.0),
        &FormatOptions::default(),
    )
    .expect("a composite run can be resized");
    assert_eq!(out.report.glyph_source, EditGlyphSource::Embedded);
    let edited = Document::from_bytes(out.bytes).expect("re-parses");
    let pages = pdfcer_model::page_tree::pages(&edited).expect("pages");
    let runs = pdfcer_text::text_extract::extract_page(
        &edited,
        &pages[0],
        0,
        &pdfcer_text::text_extract::ExtractOptions::default(),
    )
    .expect("text")
    .runs;
    let text: String = runs.iter().map(|r| r.text.clone()).collect();
    assert!(
        text.contains("ABC"),
        "resized run must read back; got {text:?}"
    );
    assert!(!text.contains('\u{FFFD}'), "no garbled codes; got {text:?}");
}
