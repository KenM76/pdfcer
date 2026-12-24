//! Region marks for a visual comparison: each changed region
//! a renderer found becomes an orange revision cloud on the NEW document,
//! and a page with no counterpart a blue frame .
//!
//! The compare crate cannot render, so the regions arrive already placed in each page's
//! user space; this module only authors them.

use pdfcer_annot::markup_note::MarkupNote;
use pdfcer_forms::annot_author::{Color, MarkupSpec};
use pdfcer_model::page_tree::Rect;
use pdfcer_vector::markup_options::MarkupOptions;

pub use pdfcer_annot::region_mark::{RegionKind, RegionMark};

use super::CompareMarkHost;
use super::result::{INSERTED_COLOR, REPLACED_COLOR, ResultError, ResultOptions, Unmarked};
use crate::marks::grow;

/// Cloud intensity of a changed-region mark (`/BE /I`, §12.5.4).
const CLOUD: f64 = 1.0;
/// How far outside the changed pixels a cloud is drawn, points.
const MARGIN: f64 = 3.0;
/// How far inside the page edge an inserted page's frame is drawn, points.
const INSET: f64 = 4.0;

/// What [`mark_regions`] did.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct RegionReport {
    /// Annotations authored, one per mark.
    pub annotations: usize,
    /// Marks not authored (index into the slice given) and why.
    pub unmarked: Vec<Unmarked>,
}

/// Author `marks` on `session`. Uses [`ResultOptions::author`]; the summary
/// page option is ignored here.
///
/// Call it **before** [`mark_changes`](super::mark_changes) when that inserts a summary
/// page, because the summary page shifts every page index by one.
///
/// Every mark together is ONE undo entry of kind
/// `CommandKind::MarkComparison`. To mark regions and changes as one entry,
/// call [`mark_comparison`](super::mark_comparison). A mark that cannot be authored is
/// listed in [`RegionReport::unmarked`] rather than failing the rest.
///
/// # Errors
///
/// [`ResultError::Pages`] when the page tree cannot be read, before
/// anything is authored.
pub fn mark_regions<H: CompareMarkHost>(
    host: &mut H,
    marks: &[RegionMark],
    options: &ResultOptions,
) -> Result<RegionReport, ResultError<H::Error>> {
    host.mark_group(|h| mark_regions_ungrouped(h, marks, options))
}

fn mark_regions_ungrouped<H: CompareMarkHost>(
    session: &mut H,
    marks: &[RegionMark],
    options: &ResultOptions,
) -> Result<RegionReport, ResultError<H::Error>> {
    let count = session.page_count().map_err(ResultError::Pages)?;
    let mut out = RegionReport {
        annotations: 0,
        unmarked: Vec::new(),
    };
    for (i, m) in marks.iter().enumerate() {
        match mark_one(session, m, options, count) {
            Ok(()) => out.annotations = out.annotations.saturating_add(1),
            Err(reason) => out.unmarked.push(Unmarked::new(i, reason)),
        }
    }
    Ok(out)
}

fn mark_one<H: CompareMarkHost>(
    session: &mut H,
    m: &RegionMark,
    options: &ResultOptions,
    count: usize,
) -> Result<(), String> {
    if m.page >= count {
        return Err(format!(
            "page {} is outside the document",
            m.page.saturating_add(1)
        ));
    }
    let mut note = MarkupNote::new(m.note.clone());
    if let Some(a) = &options.author {
        note = note.by(a.clone());
    }
    let opts = MarkupOptions {
        note: Some(note),
        ..MarkupOptions::default()
    };
    let (rect, color, effect) = match m.kind {
        RegionKind::InsertedPage => (grow(m.rect, -INSET), INSERTED_COLOR, None),
        // `RegionKind` is non-exhaustive: any other kind is drawn as a change.
        _ => (grow(m.rect, MARGIN), REPLACED_COLOR, Some(CLOUD)),
    };
    let spec = square(rect, color, effect);
    session
        .add_markup(m.page, &spec, &opts)
        .map_err(|e| e.to_string())
}

fn square(rect: Rect, color: Color, border_effect: Option<f64>) -> MarkupSpec {
    MarkupSpec::Square {
        rect,
        border: Some(color),
        interior: None,
        border_width: 1.5,
        border_effect,
    }
}
