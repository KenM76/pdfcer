//! Marking a [`crate::compare::CompareReport`] onto an edit session as
//! annotations: the verbs are `pdfcer_compare::annotate`'s, over this
//! session's [`CompareMarkHost`] impl.

use super::{CommandKind, EditError, EditSession};
use crate::compare::CompareReport;
use crate::text_edit::{PageTemplate, PlaceTextError, PlaceTextReport};
use pdfcer_compare::annotate::{self, CompareMarkHost};
use pdfcer_forms::annot_author::{CaretSpec, MarkupSpec};
use pdfcer_pageops::InsertPosition;
use pdfcer_vector::markup_options::MarkupOptions;

pub use annotate::{
    ComparisonMarks, DELETED_COLOR, FORMATTING_COLOR, INSERTED_COLOR, REPLACED_COLOR, RegionKind,
    RegionMark, RegionReport, ResultOptions, ResultReport, Unmarked,
};

/// Why [`mark_changes`] failed as a whole.
pub type ResultError = annotate::ResultError<EditError>;

/// Why [`mark_comparison`] failed, and what it had already authored.
pub type MarkComparisonError = annotate::MarkComparisonError<EditError>;

impl CompareMarkHost for EditSession {
    type Error = EditError;

    fn page_count(&self) -> Result<usize, EditError> {
        self.pages().map(|p| p.len()).map_err(EditError::PageTree)
    }

    fn mark_group<R>(&mut self, body: impl FnOnce(&mut Self) -> R) -> R {
        crate::edit::undo_group::grouped(self, CommandKind::MarkComparison, body)
    }

    fn add_caret(
        &mut self,
        page: usize,
        spec: &CaretSpec,
        options: &MarkupOptions,
    ) -> Result<(), EditError> {
        self.annotations_mut()
            .add_caret_annotation(page, spec, options)
            .map(|_| ())
    }

    fn add_markup(
        &mut self,
        page: usize,
        spec: &MarkupSpec,
        options: &MarkupOptions,
    ) -> Result<(), EditError> {
        self.annotations_mut()
            .add_markup_with(page, spec, options)
            .map(|_| ())
    }

    fn place_summary(&mut self, text: &str) -> Result<PlaceTextReport, PlaceTextError> {
        self.text_mut()
            .place_text(text, &PageTemplate::new(), InsertPosition::Start)
    }

    fn undo_top_serial(&self) -> u64 {
        crate::edit::undo_group::undo_top_serial(self)
    }
}

/// Mark `report`'s changes on `session`, which must hold the NEW document
/// the report was computed against.
///
/// Everything authored, the summary page included, is ONE undo entry of kind
/// [`CommandKind::MarkComparison`]; nothing authored, no entry. A change that
/// cannot be marked is listed in [`ResultReport::unmarked`].
///
/// # Errors
///
/// [`ResultError::Pages`] when the page tree cannot be read, before anything
/// is authored; [`ResultError::Summary`] when the summary page fails, after
/// the marks.
pub fn mark_changes(
    session: &mut EditSession,
    report: &CompareReport,
    options: &ResultOptions,
) -> Result<ResultReport, ResultError> {
    annotate::mark_changes(session, report, options)
}

/// Author `marks` on `session` as orange revision clouds and blue page
/// frames, as ONE undo entry of kind [`CommandKind::MarkComparison`]. Uses
/// [`ResultOptions::author`]; the summary page option is ignored here.
///
/// Call it before [`mark_changes`] when that inserts a summary page, which
/// shifts every page index by one. A mark that cannot be authored is listed
/// in [`RegionReport::unmarked`].
///
/// # Errors
///
/// [`ResultError::Pages`] when the page tree cannot be read, before anything
/// is authored.
pub fn mark_regions(
    session: &mut EditSession,
    marks: &[RegionMark],
    options: &ResultOptions,
) -> Result<RegionReport, ResultError> {
    annotate::mark_regions(session, marks, options)
}

/// [`mark_regions`] with `regions` (when given), then [`mark_changes`] with
/// `report` — the order the summary page needs — as ONE undo entry of kind
/// [`CommandKind::MarkComparison`].
///
/// # Errors
///
/// [`MarkComparisonError`] (boxed: it carries a report) carrying the
/// [`ResultError`] from either stage, the region report when that stage had
/// completed, and whether anything was authored; whatever was authored stays
/// in the session as one undo entry.
pub fn mark_comparison(
    session: &mut EditSession,
    regions: Option<&[RegionMark]>,
    report: &CompareReport,
    options: &ResultOptions,
) -> Result<ComparisonMarks, Box<MarkComparisonError>> {
    annotate::mark_comparison(session, regions, report, options)
}
