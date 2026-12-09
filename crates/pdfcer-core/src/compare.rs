//! Compare the text of two PDFs. The diff is `pdfcer-compare`'s; marking a
//! [`CompareReport`] onto an [`EditSession`](crate::edit::EditSession) as
//! annotations is core's (`edit/compare_marks`).

pub use crate::edit::compare_marks::{
    ComparisonMarks, DELETED_COLOR, FORMATTING_COLOR, INSERTED_COLOR, MarkComparisonError,
    REPLACED_COLOR, RegionKind, RegionMark, RegionReport, ResultError, ResultOptions, ResultReport,
    Unmarked, mark_changes, mark_comparison, mark_regions,
};
pub use pdfcer_compare::*;
