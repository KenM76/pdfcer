//! Marking a [`CompareReport`](crate::CompareReport) onto an edit session as
//! annotations, over the [`CompareMarkHost`] the session implements.

mod all;
mod region;
mod result;

use pdfcer_forms::annot_author::{CaretSpec, MarkupSpec};
use pdfcer_text_edit::placetext::{PlaceTextError, PlaceTextReport};
use pdfcer_vector::markup_options::MarkupOptions;

pub use all::{ComparisonMarks, MarkComparisonError, mark_comparison};
pub use region::{RegionKind, RegionMark, RegionReport, mark_regions};
pub use result::{
    DELETED_COLOR, FORMATTING_COLOR, INSERTED_COLOR, REPLACED_COLOR, ResultError, ResultOptions,
    ResultReport, Unmarked, mark_changes,
};

/// What the marking verbs need of the session they annotate.
pub trait CompareMarkHost {
    /// The host's refusal type.
    type Error: std::error::Error + 'static;

    /// How many pages the document has.
    ///
    /// # Errors
    ///
    /// The page tree cannot be read.
    fn page_count(&self) -> Result<usize, Self::Error>;

    /// Run `body` so that everything it commits is one undo entry of kind
    /// `CommandKind::MarkComparison`.
    fn mark_group<R>(&mut self, body: impl FnOnce(&mut Self) -> R) -> R;

    /// Author a caret annotation on page `page`.
    ///
    /// # Errors
    ///
    /// The author verb's refusal.
    fn add_caret(
        &mut self,
        page: usize,
        spec: &CaretSpec,
        options: &MarkupOptions,
    ) -> Result<(), Self::Error>;

    /// Author a markup annotation on page `page`.
    ///
    /// # Errors
    ///
    /// The author verb's refusal.
    fn add_markup(
        &mut self,
        page: usize,
        spec: &MarkupSpec,
        options: &MarkupOptions,
    ) -> Result<(), Self::Error>;

    /// Insert a page holding `text` at the start of the document.
    ///
    /// # Errors
    ///
    /// The text cannot be placed.
    fn place_summary(&mut self, text: &str) -> Result<PlaceTextReport, PlaceTextError>;

    /// The serial of the newest undo entry; it only grows, so a change means
    /// something committed.
    fn undo_top_serial(&self) -> u64;
}
