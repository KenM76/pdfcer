//! The document-wide text scan behind find-text and find-and-mark-redactions.

use pdfcer_model::view::DocumentView;
use pdfcer_text::text_extract::{self, ExtractOptions, ExtractedText, TextOrigin, TextRun};

use crate::search::{
    TextMatch, TextSearch, WordBoundary, first_significant, flank_is_boundary, match_quad,
};

/// Why [`scan_text_matches`] could not read the document's text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextScanFault {
    /// The document's text could not be extracted; carries the extractor's
    /// message.
    TextExtraction(String),
}

/// Every glyph-backed hit of `matcher` in the text of `view`, with its quad.
///
/// `matcher` finds raw byte ranges in one run's text. `whole_word`
/// (`Some(rule)` to require whole-word hits, `None` for substring behaviour)
/// is applied here, not in the matcher, because the flanking-character test
/// reads neighbouring runs. A hit is reported once per overlapping glyph
/// span, so a ligature or a multi-glyph character is covered at both edges.
/// The extraction diagnostics are returned with the hits so a caller can tell
/// "not in the document" from "text never readable". Mutates nothing.
///
/// Pages are indexed against `view`'s page order, the same order the
/// redaction path resolves through.
///
/// # Errors
///
/// [`TextScanFault::TextExtraction`] if the text cannot be extracted.
pub fn scan_text_matches(
    view: &DocumentView<'_>,
    matcher: &dyn Fn(&str) -> Vec<(usize, usize)>,
    whole_word: Option<WordBoundary>,
) -> Result<TextSearch, TextScanFault> {
    let extracted: ExtractedText =
        text_extract::extract_document_view(view, &ExtractOptions::default())
            .map_err(|e| TextScanFault::TextExtraction(e.to_string()))?;

    let mut matches: Vec<TextMatch> = Vec::new();
    for page in &extracted.pages {
        let runs = page.runs.as_slice();
        for (run_index, run) in runs.iter().enumerate() {
            // Glyph-backed runs only: text without glyph geometry has no quad.
            if run.origin != TextOrigin::Glyphs || run.glyphs.is_empty() {
                continue;
            }
            for (start, end) in matcher(&run.text) {
                if let Some(rule) = whole_word
                    && !is_whole_word(runs, run_index, start, end, rule)
                {
                    continue;
                }
                if let Some(quad) = hit_quad(run, start, end) {
                    matches.push(TextMatch {
                        page_index: page.page_index,
                        quad,
                        text: run.text.get(start..end).unwrap_or_default().to_owned(),
                    });
                }
            }
        }
    }
    Ok(TextSearch {
        matches,
        diagnostics: extracted.diagnostics,
    })
}

/// Whether the hit `start..end` of `runs[run_index]` is flanked by word
/// boundaries on both sides.
///
/// Both context walks are lazy: the neighbouring runs, in page-content order,
/// are touched only when the hit sits flush against a run edge, and then only
/// until the first non-transparent character.
fn is_whole_word(
    runs: &[TextRun],
    run_index: usize,
    start: usize,
    end: usize,
    rule: WordBoundary,
) -> bool {
    let Some(run) = runs.get(run_index) else {
        return false;
    };
    let before = run.text.get(..start).unwrap_or_default();
    let after = run.text.get(end..).unwrap_or_default();
    let left = first_significant(
        before.chars().rev().chain(
            runs.get(..run_index)
                .unwrap_or_default()
                .iter()
                .rev()
                .flat_map(|r| r.text.chars().rev()),
        ),
    );
    let right = first_significant(
        after.chars().chain(
            runs.get(run_index + 1..)
                .unwrap_or_default()
                .iter()
                .flat_map(|r| r.text.chars()),
        ),
    );
    flank_is_boundary(left, rule) && flank_is_boundary(right, rule)
}

/// The quad over every glyph whose text span overlaps `start..end`, not only
/// those whose start falls inside it: one glyph may cover several characters
/// (a ligature) and one character several glyphs.
fn hit_quad(run: &TextRun, start: usize, end: usize) -> Option<pdfcer_annot::style::Quad> {
    let matched: Vec<_> = run
        .glyphs
        .iter()
        .filter(|g| {
            let gs = g.text_start as usize;
            let ge = gs + g.text_len.max(1) as usize;
            gs < end && start < ge
        })
        .collect();
    if matched.is_empty() {
        return None;
    }
    match_quad(&matched)
}
