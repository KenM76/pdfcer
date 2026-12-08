//! The booklets-per-sheet flags, shared by `print` and `impose`.

use pdfcer_print::imposition::{BandOrder, BandSides, BookletBands, MAX_BOOKLETS_PER_SHEET};

/// Several booklet sheet faces on one printed sheet.
#[derive(Clone, Debug, clap::Args)]
#[group(requires = "booklet", conflicts_with_all = ["n_up", "poster"])]
pub(crate) struct BookletBandsArg {
    /// Booklet sheet faces per printed sheet, from 1 to 16.
    ///
    /// Each face is laid out as a whole booklet sheet would be, in a grid
    /// chosen to print the pages as large as possible. Cut the printed
    /// stack apart along the band edges and fold each pile.
    #[arg(
        long,
        value_name = "N",
        default_value_t = 1,
        value_parser = clap::value_parser!(u64).range(1..=MAX_BOOKLETS_PER_SHEET as u64)
    )]
    pub booklets_per_sheet: u64,
    /// Which booklet sheet goes in which band: `cut-and-stack` (cut the
    /// stack once; each pile is a run of consecutive sheets, the first
    /// band's outermost), `sequential` (consecutive sheets share a printed
    /// sheet) or `repeat` (every band the same sheet, one copy per band).
    #[arg(long, default_value = "cut-and-stack", value_parser = ["cut-and-stack", "sequential", "repeat"])]
    pub booklet_order: String,
    /// Print on both sides of the paper (`double`, needs duplex) or on one
    /// (`single`: each face in its own band, pasted back to back once cut).
    #[arg(long, default_value = "double", value_parser = ["double", "single"])]
    pub booklet_sides: String,
    /// Draw cut lines between the bands, on the front faces only.
    #[arg(long)]
    pub booklet_cut_marks: bool,
}

impl BookletBandsArg {
    /// The planner setting.
    pub(crate) fn to_bands(&self) -> BookletBands {
        BookletBands {
            per_sheet: usize::try_from(self.booklets_per_sheet).unwrap_or(usize::MAX),
            order: match self.booklet_order.as_str() {
                "sequential" => BandOrder::Sequential,
                "repeat" => BandOrder::Repeat,
                _ => BandOrder::CutAndStack,
            },
            sides: match self.booklet_sides.as_str() {
                "single" => BandSides::Single,
                _ => BandSides::Double,
            },
            cut_marks: self.booklet_cut_marks,
        }
    }
}
