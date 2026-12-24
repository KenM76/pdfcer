//! One gesture that marks a visual comparison's regions and a text
//! comparison's changes, as one undo entry.

use super::CompareMarkHost;
use super::region::{RegionMark, RegionReport, mark_regions};
use super::result::{ResultError, ResultOptions, ResultReport, mark_changes};
use crate::CompareReport;

/// What [`mark_comparison`] did.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct ComparisonMarks {
    /// The region marks' report; `None` when no regions were given.
    pub regions: Option<RegionReport>,
    /// The change marks' report, including the summary page.
    pub changes: ResultReport,
}

/// Why [`mark_comparison`] failed, and what it had already authored.
///
/// [`ResultError::Pages`] from the second stage comes after the region marks
/// are in the session, so the error alone cannot say whether anything was
/// authored; this does.
#[derive(Debug)]
#[non_exhaustive]
pub struct MarkComparisonError<E: std::error::Error + 'static> {
    /// What failed.
    pub error: ResultError<E>,
    /// The region marks' report when that stage completed before the
    /// failure; `None` when no regions were given or that stage failed.
    pub regions: Option<RegionReport>,
    /// Whether anything was authored. When `true` it is in the session as
    /// ONE undo entry of kind `CommandKind::MarkComparison`.
    pub authored: bool,
}

impl<E: std::error::Error + 'static> std::fmt::Display for MarkComparisonError<E> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.error.fmt(f)
    }
}

impl<E: std::error::Error + 'static> std::error::Error for MarkComparisonError<E> {
    // Display already is `error`'s message, so the chain continues at its
    // source rather than repeating it.
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        std::error::Error::source(&self.error)
    }
}

/// [`mark_regions`] with `regions` (when given), then [`mark_changes`] with
/// `report`, on the NEW document's session — the order the summary page
/// needs. Everything authored is ONE undo entry of kind
/// `CommandKind::MarkComparison`, so one Undo takes the whole marking back.
///
/// # Errors
///
/// [`MarkComparisonError`] (boxed: it carries a report) carrying the [`ResultError`] from either stage,
/// the region report when that stage had completed, and whether anything
/// was authored. Whatever was authored stays in the session as one undo
/// entry.
pub fn mark_comparison<H: CompareMarkHost>(
    session: &mut H,
    regions: Option<&[RegionMark]>,
    report: &CompareReport,
    options: &ResultOptions,
) -> Result<ComparisonMarks, Box<MarkComparisonError<H::Error>>> {
    let before = session.undo_top_serial();
    let mut marked = None;
    let out = session.mark_group(|s| {
        if let Some(r) = regions {
            marked = Some(mark_regions(s, r, options)?);
        }
        mark_changes(s, report, options)
    });
    conclude(session, before, marked, out)
}

/// `before` is the undo top serial taken before the gesture; serials only
/// grow, so any change means something committed.
fn conclude<H: CompareMarkHost>(
    session: &H,
    before: u64,
    regions: Option<RegionReport>,
    out: Result<ResultReport, ResultError<H::Error>>,
) -> Result<ComparisonMarks, Box<MarkComparisonError<H::Error>>> {
    match out {
        Ok(changes) => Ok(ComparisonMarks { regions, changes }),
        Err(error) => Err(Box::new(MarkComparisonError {
            error,
            regions,
            authored: session.undo_top_serial() != before,
        })),
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)] // a test failing on a stub's refusal is the point
mod tests {
    use super::*;
    use pdfcer_forms::annot_author::{CaretSpec, MarkupSpec};
    use pdfcer_text_edit::placetext::{PlaceTextError, PlaceTextReport};
    use pdfcer_vector::markup_options::MarkupOptions;
    use std::cell::Cell;

    #[derive(Debug, thiserror::Error)]
    #[error("stub")]
    struct Stub;

    /// A host whose undo serial a test moves by hand.
    struct Host(Cell<u64>);

    impl CompareMarkHost for Host {
        type Error = Stub;
        fn page_count(&self) -> Result<usize, Stub> {
            Ok(0)
        }
        fn mark_group<R>(&mut self, body: impl FnOnce(&mut Self) -> R) -> R {
            body(self)
        }
        fn add_caret(&mut self, _: usize, _: &CaretSpec, _: &MarkupOptions) -> Result<(), Stub> {
            Ok(())
        }
        fn add_markup(&mut self, _: usize, _: &MarkupSpec, _: &MarkupOptions) -> Result<(), Stub> {
            Ok(())
        }
        fn place_summary(&mut self, _: &str) -> Result<PlaceTextReport, PlaceTextError> {
            Err(PlaceTextError::EmptyText)
        }
        fn undo_top_serial(&self) -> u64 {
            self.0.get()
        }
    }

    fn failed() -> Result<ResultReport, ResultError<Stub>> {
        Err(ResultError::Summary(PlaceTextError::EmptyText))
    }

    #[test]
    fn a_failure_after_a_commit_says_it_authored() {
        let h = Host(Cell::new(1));
        let err = conclude(&h, 0, None, failed()).expect_err("fails");
        assert!(err.authored);
    }

    #[test]
    fn a_failure_with_nothing_committed_says_so() {
        let h = Host(Cell::new(1));
        let err = conclude(&h, 1, None, failed()).expect_err("fails");
        assert!(!err.authored);
        assert_eq!(err.to_string(), err.error.to_string());
    }
}
