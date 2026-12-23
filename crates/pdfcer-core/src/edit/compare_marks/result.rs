//! The annotated comparison result (Pass 645.1): marks a [`CompareReport`]'s
//! changes onto the NEW document as review annotations.
//!
//! Palette and annotation shapes are decision 199: inserted words get a blue
//! highlight, replaced words an orange highlight, formatting changes a purple
//! underline (all `/Highlight` or `/Underline`, §12.5.6.10, with a baked
//! `/AP`), and a deleted stretch a red `/Caret` (§12.5.6.11) where the words
//! used to be. Each mark carries a note: the old text, or what changed.

use crate::annot_author::{CaretSpec, Color, MarkupSpec, Quad, TextMarkupKind};
use crate::edit::{CommandKind, EditError, EditSession, MarkupNote, MarkupOptions};
use crate::pageops::InsertPosition;
use crate::text_edit::{PageTemplate, PlaceTextError, PlaceTextReport};

use crate::compare::marks::{by_page, caret_rect, note_text, summary_text};
use crate::compare::{Change, ChangeKind, CompareReport, Place, Side};
pub use pdfcer_compare::marks::{ResultOptions, Unmarked};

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

/// Why [`mark_changes`] failed as a whole.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ResultError {
    /// The session's page tree could not be read.
    #[error("the document's pages could not be read: {0}")]
    Pages(#[source] EditError),
    /// The summary page could not be placed. Every mark is already in the
    /// session.
    #[error("the summary page could not be placed: {0}")]
    Summary(#[source] PlaceTextError),
}

/// Mark `report`'s changes on `session`, which must hold the NEW document
/// the report was computed against (page indices are taken as they are).
///
/// Everything this call authors, the summary page included, is ONE undo
/// entry of kind [`CommandKind::MarkComparison`]; nothing authored, no entry.
/// A change that cannot be marked is listed in [`ResultReport::unmarked`] rather than
/// failing the rest.
///
/// # Errors
///
/// [`ResultError::Pages`] when the page tree cannot be read, before
/// anything is authored; [`ResultError::Summary`] when the summary page
/// fails, after the marks.
pub fn mark_changes(
    session: &mut EditSession,
    report: &CompareReport,
    options: &ResultOptions,
) -> Result<ResultReport, ResultError> {
    session.grouped(CommandKind::MarkComparison, |s| {
        mark_changes_ungrouped(s, report, options)
    })
}

fn mark_changes_ungrouped(
    session: &mut EditSession,
    report: &CompareReport,
    options: &ResultOptions,
) -> Result<ResultReport, ResultError> {
    let page_count = session
        .pages()
        .map_err(|e| ResultError::Pages(EditError::PageTree(e)))?
        .len();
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
                out.annotations += n;
                out.changes_marked += 1;
            }
            Err(reason) => out.unmarked.push(Unmarked::new(i, reason)),
        }
    }
    if options.summary_page {
        let text = summary_text(report, options);
        let placed = session
            .text_mut()
            .place_text(&text, &PageTemplate::new(), InsertPosition::Start)
            .map_err(ResultError::Summary)?;
        out.summary = Some(placed);
    }
    Ok(out)
}

/// Author one change's marks; returns how many.
fn mark_one(
    session: &mut EditSession,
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
            Err(format!("page {} is outside the document", p.page + 1))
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
            .annotations_mut()
            .add_caret_annotation(at.page, &spec, &opts)
            .map_err(|e| e.to_string())?;
        return Ok(1);
    }
    let (kind, color) = match change.kind {
        ChangeKind::Inserted => (TextMarkupKind::Highlight, INSERTED_COLOR),
        ChangeKind::Formatting => (TextMarkupKind::Underline, FORMATTING_COLOR),
        _ => (TextMarkupKind::Highlight, REPLACED_COLOR),
    };
    let mut made = 0;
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
            .annotations_mut()
            .add_markup_with(page, &spec, &opts)
            .map_err(|e| e.to_string())?;
        made += 1;
    }
    Ok(made)
}
