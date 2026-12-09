//! Marking a [`crate::compare::CompareReport`] onto an edit session as
//! annotations: the session-driving half of document compare.

mod mark_all;
mod region_marks;
mod result;

pub use mark_all::{ComparisonMarks, MarkComparisonError, mark_comparison};
pub use region_marks::{RegionKind, RegionMark, RegionReport, mark_regions};
pub use result::{
    DELETED_COLOR, FORMATTING_COLOR, INSERTED_COLOR, REPLACED_COLOR, ResultError, ResultOptions,
    ResultReport, Unmarked, mark_changes,
};
