//! The annotated comparison result: marks a [`CompareReport`]'s
//! changes onto the NEW document as review annotations.
//!
//! Palette and annotation shapes are decision 199: inserted words get a blue
//! highlight, replaced words an orange highlight, formatting changes a purple
//! underline (all `/Highlight` or `/Underline`, §12.5.6.10, with a baked
//! `/AP`), and a deleted stretch a red `/Caret` (§12.5.6.11) where the words
//! used to be. Each mark carries a note: the old text, or what changed.

use pdfcer_annot::markup_note::MarkupNote;
use pdfcer_annot::style::Quad;
use pdfcer_forms::annot_author::{CaretSpec, Color, MarkupSpec, TextMarkupKind};
use pdfcer_text_edit::placetext::{PlaceTextError, PlaceTextReport};
use pdfcer_vector::markup_options::MarkupOptions;

use super::CompareMarkHost;
pub use crate::marks::{ResultOptions, Unmarked};
use crate::marks::{by_page, caret_rect, note_text, summary_text};
use crate::{Change, ChangeKind, CompareReport, Place, Side};

/// Highlight colour of an inserted stretch.
pub const INSERTED_COLOR: Color = Color::Rgb(0.25, 0.55, 1.0);
/// Highlight colour of a replaced stretch.
pub const REPLACED_COLOR: Color = Color::Rgb(1.0, 0.6, 0.1);
/// Caret colour of a deletion.
pub const DELETED_COLOR: Color = Color::Rgb(0.9, 0.1, 0.1);
/// Underline colour of a formatting change.
pub const FORMATTING_COLOR: Color = Color::Rgb(0.6, 0.2, 0.8);

/// What [`mark_changes`] did.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct ResultReport {
    /// Annotations authored (one per change per page it touches).
    pub annotations: usize,
    /// Changes that received at least one mark.
    pub changes_marked: usize,
    /// Changes left unmarked: no place on the new side, or the author verb
    /// refused. The comparison report still lists them.
    pub unmarked: Vec<Unmarked>,
    /// The summary page's placement report, when one was inserted. Its
    /// disclosures (substituted characters and the like) belong in the
    /// caller's output.
    pub summary: Option<PlaceTextReport>,
}

/// Why [`mark_changes`] failed as a whole; `E` is the host's refusal type.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ResultError<E: std::error::Error + 'static> {
    /// The session's page tree could not be read.
    #[error("the document's pages could not be read: {0}")]
    Pages(#[source] E),
    /// The summary page could not be placed. Every mark is already in the
    /// session.
    #[error("the summary page could not be placed: {0}")]
    Summary(#[source] PlaceTextError),
}

/// Mark `report`'s changes on `host`, which must hold the NEW document
/// the report was computed against (page indices are taken as they are).
///
/// Everything this call authors, the summary page included, is ONE undo
/// entry of kind `CommandKind::MarkComparison`; nothing authored, no entry.
/// A change that cannot be marked is listed in [`ResultReport::unmarked`] rather than
/// failing the rest.
///
/// # Errors
///
/// [`ResultError::Pages`] when the page tree cannot be read, before
/// anything is authored; [`ResultError::Summary`] when the summary page
/// fails, after the marks.
pub fn mark_changes<H: CompareMarkHost>(
    host: &mut H,
    report: &CompareReport,
    options: &ResultOptions,
) -> Result<ResultReport, ResultError<H::Error>> {
    host.mark_group(|h| mark_changes_ungrouped(h, report, options))
}

fn mark_changes_ungrouped<H: CompareMarkHost>(
    session: &mut H,
    report: &CompareReport,
    options: &ResultOptions,
) -> Result<ResultReport, ResultError<H::Error>> {
    let page_count = session.page_count().map_err(ResultError::Pages)?;
    let mut out = ResultReport {
        annotations: 0,
        changes_marked: 0,
        unmarked: Vec::new(),
        summary: None,
    };
    for (i, change) in report.changes.iter().enumerate() {
        match mark_one(session, change, options, page_count) {
            Ok(0) => out.unmarked.push(Unmarked::new(
                i,
                "it has no position in the new document".to_owned(),
            )),
            Ok(n) => {
                out.annotations = out.annotations.saturating_add(n);
                out.changes_marked = out.changes_marked.saturating_add(1);
            }
            Err(reason) => out.unmarked.push(Unmarked::new(i, reason)),
        }
    }
    if options.summary_page {
        let text = summary_text(report, options);
        let placed = session.place_summary(&text).map_err(ResultError::Summary)?;
        out.summary = Some(placed);
    }
    Ok(out)
}

/// Author one change's marks; returns how many.
fn mark_one<H: CompareMarkHost>(
    session: &mut H,
    change: &Change,
    options: &ResultOptions,
    page_count: usize,
) -> Result<usize, String> {
    let mut note = MarkupNote::new(note_text(change));
    if let Some(a) = &options.author {
        note = note.by(a.clone());
    }
    let opts = MarkupOptions {
        note: Some(note),
        ..MarkupOptions::default()
    };
    let in_range = |p: &Place| {
        if p.page < page_count {
            Ok(())
        } else {
            Err(format!(
                "page {} is outside the document",
                p.page.saturating_add(1)
            ))
        }
    };
    if change.kind == ChangeKind::Deleted {
        let Some((Side::New, at)) = change.anchor else {
            return Ok(0);
        };
        in_range(&at)?;
        let mut spec = CaretSpec::new(caret_rect(at.rect));
        spec.color = DELETED_COLOR;
        session
            .add_caret(at.page, &spec, &opts)
            .map_err(|e| e.to_string())?;
        return Ok(1);
    }
    let (kind, color) = match change.kind {
        ChangeKind::Inserted => (TextMarkupKind::Highlight, INSERTED_COLOR),
        ChangeKind::Formatting => (TextMarkupKind::Underline, FORMATTING_COLOR),
        _ => (TextMarkupKind::Highlight, REPLACED_COLOR),
    };
    let mut made = 0_usize;
    for (page, places) in by_page(&change.new_places) {
        if let Some(first) = places.first() {
            in_range(first)?;
        }
        let spec = MarkupSpec::TextMarkup {
            kind,
            quads: places.iter().map(|p| Quad::from_rect(p.rect)).collect(),
            color,
        };
        session
            .add_markup(page, &spec, &opts)
            .map_err(|e| e.to_string())?;
        made = made.saturating_add(1);
    }
    Ok(made)
}
