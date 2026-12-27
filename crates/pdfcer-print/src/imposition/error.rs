//! Why an imposition plan is refused.

/// Why an imposition could not be laid out.
///
/// Every variant carries the offending value. An imposition failure is
/// almost always a number an operator typed, and "the overlap is too
/// large" without saying *how* large — or what it is too large for —
/// leaves them guessing at a field they can see.
///
/// Deliberately NOT `Eq`: several variants carry `f64`, and `f64` is not
/// totally ordered. `PartialEq` is enough for the assertions callers and
/// tests actually make.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ImpositionError {
    /// No pages to impose. Distinct from "a booklet of blanks": a job with
    /// nothing in it is never what was meant, and producing an empty sheet
    /// list would look like success.
    #[error("there are no pages to impose")]
    NoPages,

    /// The printable area has no positive extent, so it has no cells.
    #[error(
        "the sheet's printable area is {width_pt} × {height_pt} points, which has no room to \
         place anything — check the printer's reported margins"
    )]
    EmptySheet {
        /// Printable width in points, as given.
        width_pt: f64,
        /// Printable height in points, as given.
        height_pt: f64,
    },

    /// A page's own size has no positive extent.
    #[error(
        "a page measures {width_pt} × {height_pt} points, which cannot be scaled or tiled — \
         the page's MediaBox is likely malformed"
    )]
    DegeneratePage {
        /// Page width in points, as given.
        width_pt: f64,
        /// Page height in points, as given.
        height_pt: f64,
    },

    /// A grid with no cells: zero pages per sheet, or a zero row/column
    /// count.
    #[error("an N-up grid needs at least one cell; a grid of zero cells would place no pages")]
    ZeroCells,

    /// More cells per sheet than [`MAX_CELLS_PER_SHEET`](super::MAX_CELLS_PER_SHEET).
    #[error(
        "{requested} pages per sheet exceeds the ceiling of {limit}; at that density no page \
         would be legible and the sheet count is almost certainly a typo"
    )]
    TooManyCells {
        /// Cells the caller asked for.
        requested: u64,
        /// The ceiling that refused it.
        limit: u32,
    },

    /// A sheet range that selects nothing, e.g. `from` after `to`, or a
    /// `from` of zero (the control is 1-based).
    #[error(
        "sheets {from} to {to} selects no sheet; the range is 1-based and inclusive, so `from` \
         must be at least 1 and no greater than `to`"
    )]
    SheetRangeEmpty {
        /// First sheet requested.
        from: usize,
        /// Last sheet requested.
        to: usize,
    },

    /// A sheet range whose start is past the end of the imposed booklet.
    #[error(
        "sheets start at {from}, but this booklet only has {sheets} sheet(s) — nothing would \
         print"
    )]
    SheetRangeBeyondBooklet {
        /// First sheet requested.
        from: usize,
        /// Sheets the booklet actually has.
        sheets: usize,
    },

    /// A booklets-per-sheet count of zero or above
    /// [`MAX_BOOKLETS_PER_SHEET`](super::MAX_BOOKLETS_PER_SHEET).
    #[error("booklets per sheet must be between 1 and {limit}, not {per_sheet}")]
    BookletBandsOutOfRange {
        /// The count requested.
        per_sheet: usize,
        /// The ceiling.
        limit: usize,
    },

    /// A front-only or back-only subset with single-sided booklet bands,
    /// which print every face on one side of the paper and have no second
    /// pass to split off.
    #[error("a single-sided booklet prints every face on one side; it has no front or back pass")]
    BookletSubsetWithSingleSided,

    /// More booklet sheets than [`MAX_BOOKLET_SHEETS`](super::MAX_BOOKLET_SHEETS), or a page count
    /// whose padding overflows.
    #[error(
        "a booklet of {pages} pages needs more than {limit} sheets, which pdfcer will not lay out"
    )]
    BookletTooLarge {
        /// Pages requested.
        pages: usize,
        /// The ceiling that refused it.
        limit: usize,
    },

    /// A tile scale that is not a positive, finite multiplier.
    #[error(
        "a tile scale of {0} is not a usable magnification; it must be finite and greater than \
         zero (1.0 is 100%)"
    )]
    InvalidTileScale(f64),

    /// A negative overlap. Refused rather than clamped to zero, because a
    /// negative overlap describes a GAP between tiles — content that
    /// exists on the poster and lands on no sheet at all.
    #[error(
        "an overlap of {0} points is negative, which would leave a gap between tiles and lose \
         the content that falls in it"
    )]
    NegativeOverlap(f64),

    /// An overlap at least as large as the sheet, which makes the tile
    /// stride zero or negative — an infinite tiling.
    #[error(
        "an overlap of {overlap_pt} points is not smaller than the {sheet_pt}-point sheet, so \
         each tile would advance by nothing and the poster would never finish"
    )]
    OverlapExceedsSheet {
        /// The overlap requested.
        overlap_pt: f64,
        /// The printable extent it was measured against.
        sheet_pt: f64,
    },

    /// More tiles than [`PosterSpec::max_tiles`](super::PosterSpec::max_tiles) allows.
    #[error(
        "this poster needs {tiles} sheets, past the limit of {limit}; raise the limit \
         deliberately or reduce the tile scale"
    )]
    TooManyTiles {
        /// Tiles the geometry produced.
        tiles: u64,
        /// The ceiling that refused it.
        limit: u32,
    },
}
