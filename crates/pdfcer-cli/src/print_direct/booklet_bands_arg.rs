//! The booklets-per-sheet flags, shared by `print` and `impose`.

use pdfcer_print::imposition::{BandOrder, BookletBands, MAX_BOOKLETS_PER_SHEET};

/// `--booklet-order`.
#[derive(Copy, Clone, Debug, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum BookletOrderArg {
    /// Cut the printed stack once; each pile is a run of consecutive
    /// booklet sheets, the first band's pile outermost.
    CutAndStack,
    /// Consecutive booklet sheets share a printed sheet.
    Sequential,
    /// Every band carries the same booklet sheet: one copy per band.
    Repeat,
}

/// Several booklet sheet faces on one printed sheet.
#[derive(Copy, Clone, Debug, clap::Args)]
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
    /// Which booklet sheet goes in which band of each printed sheet.
    #[arg(long, value_enum, default_value_t = BookletOrderArg::CutAndStack)]
    pub booklet_order: BookletOrderArg,
    /// Draw cut lines between the bands, on the front faces only.
    #[arg(long)]
    pub booklet_cut_marks: bool,
}

impl BookletBandsArg {
    /// The planner setting.
    pub(crate) fn to_bands(self) -> BookletBands {
        BookletBands {
            per_sheet: usize::try_from(self.booklets_per_sheet).unwrap_or(usize::MAX),
            order: match self.booklet_order {
                BookletOrderArg::CutAndStack => BandOrder::CutAndStack,
                BookletOrderArg::Sequential => BandOrder::Sequential,
                BookletOrderArg::Repeat => BandOrder::Repeat,
            },
            cut_marks: self.booklet_cut_marks,
        }
    }
}
