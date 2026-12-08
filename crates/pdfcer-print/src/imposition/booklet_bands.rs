//! Several booklet sheet faces on one printed sheet ("bands"), cut apart
//! after printing.
//!
//! The printable area is divided into a grid of equal bands; each band
//! receives one booklet sheet face, laid out exactly as a whole sheet would
//! be at that size. After the job prints, the stack is cut along the band
//! boundaries and each pile is folded as an ordinary booklet.
//!
//! The back of each band sits behind its front after the sheet is turned
//! over the same edge the pairing already assumes ([`booklet_pairing`]):
//! columns mirror for side-by-side bindings, rows for the `*Tall` ones. A
//! separate flip setting would contradict the page pairing inside every
//! spread, so none is offered.

use super::*;

mod instructions;
pub use instructions::*;

/// Upper bound on [`BookletBands::per_sheet`].
///
/// Sixteen booklet faces on a Letter sheet gives each page a cell about 77
/// by 99 points — already below legibility. The bound keeps the grid search
/// and a value passed straight from a text field small.
pub const MAX_BOOKLETS_PER_SHEET: usize = 16;

/// Which booklet sheet each band of each printed sheet carries.
///
/// `S` is the number of booklet sheets selected, `N` the bands per printed
/// sheet and `P` the printed sheets the job needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BandOrder {
    /// Band `k` of printed sheet `s` carries booklet sheet `k·P + s`, with
    /// `P = ⌈S/N⌉`. One cut through the whole stack leaves `N` piles that
    /// are each a consecutive run of booklet sheets: the first band's pile
    /// holds the outermost sheets, the next pile the ones nested inside
    /// them. Bands past the last booklet sheet are left blank.
    #[default]
    CutAndStack,
    /// Band `k` of printed sheet `s` carries booklet sheet `s·N + k`:
    /// consecutive booklet sheets share a printed sheet. Needs re-sorting
    /// after the cut; offered for jobs printed one sheet at a time.
    Sequential,
    /// Every band carries the same booklet sheet, so one job prints `N`
    /// copies of the booklet. `P = S`.
    Repeat,
}

/// Whether the bands print on both sides of the paper or on one, and how
/// single-sided pieces are assembled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BandSides {
    /// Each band carries one booklet sheet: its outer face on the front of
    /// the paper and its inner face behind it on the back. Needs duplex.
    #[default]
    Double,
    /// Every face prints on the front of the paper, each in a band of its
    /// own: the band stream is booklet sheet 1's outer face, its inner
    /// face, sheet 2's outer face, and so on, and [`BandOrder`] counts
    /// faces instead of sheets. After cutting, paste each outer face back
    /// to back with the inner face that follows it. For printers without
    /// duplex.
    SinglePasted,
    /// No saddle fold: each band carries one LEAF, two consecutive
    /// document pages side by side on one side of the paper. Fold each leaf
    /// in half with the print outside, stack the leaves in order and bind
    /// along the open edges (stab, staple or comb: a Japanese or French
    /// fold). [`BandOrder`] counts leaves, the document pads to a multiple
    /// of two, and [`BookletSpec::sheets`] counts leaves. Placement:
    /// [`leaf_pairing`].
    SingleFolded,
}

impl BandSides {
    /// Whether every piece prints on the front of the paper.
    #[must_use]
    pub fn is_single(self) -> bool {
        self != Self::Double
    }
}

/// Several booklet sheet faces per printed sheet: the
/// [`BookletSpec::bands`] setting.
///
/// The default (`per_sheet` 1) is the ordinary booklet, one face per
/// printed sheet, and plans identically to a spec without bands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BookletBands {
    /// Booklet sheet faces per printed sheet, `1..=`[`MAX_BOOKLETS_PER_SHEET`].
    pub per_sheet: usize,
    /// Which booklet sheet goes in which band.
    pub order: BandOrder,
    /// Both sides of the paper, or one.
    pub sides: BandSides,
    /// Whether the assembly steps are printed too; the on-screen note
    /// ([`BookletLayout::bands_note`]) is given either way.
    pub instructions: BookletInstructions,
    /// Full-width cut lines along the band boundaries, on front faces only.
    /// Printed on one face because a second set on the back shows as a
    /// double line wherever duplex registration drifts.
    pub cut_marks: bool,
}

impl Default for BookletBands {
    fn default() -> Self {
        Self {
            per_sheet: 1,
            order: BandOrder::CutAndStack,
            sides: BandSides::Double,
            instructions: BookletInstructions::None,
            cut_marks: false,
        }
    }
}

impl BookletBands {
    /// Refuse a count outside `1..=`[`MAX_BOOKLETS_PER_SHEET`].
    ///
    /// # Errors
    ///
    /// [`ImpositionError::BookletBandsOutOfRange`].
    pub fn check(&self) -> Result<(), ImpositionError> {
        if (1..=MAX_BOOKLETS_PER_SHEET).contains(&self.per_sheet) {
            Ok(())
        } else {
            Err(ImpositionError::BookletBandsOutOfRange {
                per_sheet: self.per_sheet,
                limit: MAX_BOOKLETS_PER_SHEET,
            })
        }
    }

    /// Printed sheets needed for `booklet_sheets` units: booklet sheets,
    /// booklet faces with [`BandSides::SinglePasted`], or leaves with
    /// [`BandSides::SingleFolded`].
    ///
    /// # Examples
    ///
    /// ```
    /// use pdfcer_print::imposition::{BandOrder, BookletBands};
    ///
    /// let bands = BookletBands { per_sheet: 3, ..BookletBands::default() };
    /// assert_eq!(bands.printed_sheets(7), 3);
    /// let copies = BookletBands { order: BandOrder::Repeat, ..bands };
    /// assert_eq!(copies.printed_sheets(7), 7);
    /// ```
    #[must_use]
    pub fn printed_sheets(&self, booklet_sheets: usize) -> usize {
        match self.order {
            BandOrder::Repeat => booklet_sheets,
            _ => booklet_sheets.div_ceil(self.per_sheet.max(1)),
        }
    }

    /// The booklet sheet (zero-based, among the selected ones) carried by
    /// `band` of printed sheet `printed` (both zero-based), or `None` for a
    /// blank band.
    #[must_use]
    pub fn booklet_sheet_at(
        &self,
        booklet_sheets: usize,
        printed: usize,
        band: usize,
    ) -> Option<usize> {
        let n = self.per_sheet.max(1);
        let index = match self.order {
            BandOrder::CutAndStack => band * self.printed_sheets(booklet_sheets) + printed,
            BandOrder::Sequential => printed * n + band,
            BandOrder::Repeat => printed,
        };
        (band < n && index < booklet_sheets).then_some(index)
    }

    /// Bands left blank across the whole job.
    #[must_use]
    pub fn blank_bands(&self, booklet_sheets: usize) -> usize {
        match self.order {
            BandOrder::Repeat => 0,
            _ => self.printed_sheets(booklet_sheets) * self.per_sheet.max(1) - booklet_sheets,
        }
    }
}

/// The band rectangle for `band` on `side`, in printable coordinates.
pub(super) fn band_rect(
    printable_pt: (f64, f64),
    grid: (usize, usize),
    band: usize,
    side: BookletSide,
    binding: Binding,
) -> Rect {
    let (rows, cols) = grid;
    let (mut row, mut col) = (band / cols, band % cols);
    if side == BookletSide::Back {
        if binding.is_stacked() {
            row = rows - 1 - row;
        } else {
            col = cols - 1 - col;
        }
    }
    let (w, h) = (printable_pt.0 / cols as f64, printable_pt.1 / rows as f64);
    Rect::new(col as f64 * w, row as f64 * h, w, h)
}

/// The grid (rows, columns) for `per_sheet` bands that places the selected
/// pages largest: candidates are every row count with the fewest columns
/// that hold the bands, scored by the smallest page scale. A near-tie goes
/// to fewer cells, then to fewer rows.
pub(super) fn band_grid(
    printable_pt: (f64, f64),
    page_sizes: &[(f64, f64)],
    spec: &BookletSpec,
    selected: &[BookletSheet],
) -> (usize, usize) {
    let n = spec.bands.per_sheet;
    let mut best: Option<((usize, usize), f64)> = None;
    for rows in 1..=n {
        let cols = n.div_ceil(rows);
        if n.div_ceil(cols) != rows {
            continue;
        }
        let band = (printable_pt.0 / cols as f64, printable_pt.1 / rows as f64);
        let score = smallest_scale(band, page_sizes, spec, selected);
        let better = best.is_none_or(|((r, c), s)| {
            score > s * (1.0 + SCORE_EPS) || (score >= s * (1.0 - SCORE_EPS) && rows * cols < r * c)
        });
        if better {
            best = Some(((rows, cols), score));
        }
    }
    best.map_or((1, 1), |(grid, _)| grid)
}

/// The smallest scale any selected page reaches in a band of `band_pt`.
fn smallest_scale(
    band_pt: (f64, f64),
    page_sizes: &[(f64, f64)],
    spec: &BookletSpec,
    selected: &[BookletSheet],
) -> f64 {
    let ((_, first), (_, second)) = spec.binding.split(band_pt);
    selected
        .iter()
        .flat_map(|s| [s.front.first, s.front.second, s.back.first, s.back.second])
        .zip([first, second].into_iter().cycle())
        .filter_map(|(source, cell)| {
            let size = page_sizes.get(source?)?;
            Some(fit_into_cell(*size, cell, spec.auto_rotate).scale)
        })
        .fold(f64::INFINITY, f64::min)
}

/// Full-length cut lines along the internal band boundaries of `area`,
/// plus one along its bottom edge when margin instructions sit below it,
/// or none when the spec does not ask for them.
pub(super) fn band_cut_marks(
    area: Rect,
    grid: (usize, usize),
    bands: &BookletBands,
) -> Vec<MarkSegment> {
    if !bands.cut_marks {
        return Vec::new();
    }
    let (rows, cols) = grid;
    let vertical = (1..cols).map(|c| {
        let x = area.x + area.width * c as f64 / cols as f64;
        MarkSegment {
            from: (x, area.y),
            to: (x, area.bottom()),
        }
    });
    let strip = usize::from(bands.instructions == BookletInstructions::Margin);
    let horizontal = (1..rows + strip).map(|r| {
        let y = area.y + area.height * r as f64 / rows as f64;
        MarkSegment {
            from: (area.x, y),
            to: (area.right(), y),
        }
    });
    vertical.chain(horizontal).collect()
}

impl BookletLayout {
    /// A short note for the operator when `bands` puts more than one
    /// booklet face on a printed sheet, or prints single-sided: the grid,
    /// any blank bands, and how to cut and assemble. `None` for an
    /// ordinary double-sided booklet at one face per sheet.
    #[must_use]
    pub fn bands_note(&self, bands: &BookletBands) -> Option<String> {
        let single = bands.sides.is_single();
        if bands.per_sheet < 2 && !single {
            return None;
        }
        let folded = bands.sides == BandSides::SingleFolded;
        let mut note = if bands.per_sheet < 2 {
            format!("Printed on one side, {} sheet(s).", self.printed_sheets)
        } else {
            let units = match bands.order {
                BandOrder::Repeat => self.printed_sheets,
                _ => self
                    .slots
                    .iter()
                    .map(|s| (s.sheet, single && s.face == BookletSide::Back))
                    .collect::<std::collections::BTreeSet<_>>()
                    .len(),
            };
            let blank = match bands.blank_bands(units) {
                0 => String::new(),
                n => format!(", {n} band(s) left blank"),
            };
            let (rows, cols) = self.grid;
            format!(
                "{} {} per printed sheet in a {rows}x{cols} grid on {} sheet(s){blank}.                  Cut along the band edges, then {}.",
                bands.per_sheet,
                if folded { "leaves" } else { "booklet faces" },
                self.printed_sheets,
                pile_assembly(bands.order, folded)
            )
        };
        note.push_str(match bands.sides {
            BandSides::Double => "",
            BandSides::SinglePasted => {
                " Single-sided: paste each outer face back to back with the inner face after it."
            }
            BandSides::SingleFolded => {
                " Single-sided leaves: fold each leaf in half with the print outside, stack                  them in order and bind along the open edges."
            }
        });
        Some(note)
    }
}

/// How the cut piles go back together.
fn pile_assembly(order: BandOrder, folded: bool) -> &'static str {
    match (order, folded) {
        (BandOrder::CutAndStack, false) => {
            "nest the piles in band order, the first band's pile outermost"
        }
        (BandOrder::CutAndStack, true) => "stack the piles in band order, the first band's on top",
        (BandOrder::Sequential, false) => "sort the pieces by booklet sheet before folding",
        (BandOrder::Sequential, true) => "sort the pieces by leaf",
        (BandOrder::Repeat, _) => "each pile is a complete copy of the booklet",
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod tests {
    use super::*;

    const LETTER: (f64, f64) = (612.0, 792.0);
    const PORTRAIT: (f64, f64) = (612.0, 792.0);

    fn spec(per_sheet: usize, order: BandOrder) -> BookletSpec {
        BookletSpec {
            auto_rotate: true,
            bands: BookletBands {
                per_sheet,
                order,
                sides: BandSides::Double,
                instructions: BookletInstructions::None,
                cut_marks: false,
            },
            ..BookletSpec::default()
        }
    }

    fn single(per_sheet: usize, order: BandOrder) -> BookletSpec {
        let mut spec = spec(per_sheet, order);
        spec.bands.sides = BandSides::SinglePasted;
        spec
    }

    /// `(printed sheet, band, booklet sheet, booklet face is the inner one)`
    /// for every printed spread.
    fn faces(layout: &BookletLayout) -> Vec<(usize, usize, usize, bool)> {
        let mut v: Vec<_> = layout
            .slots
            .iter()
            .map(|s| {
                (
                    s.printed_sheet,
                    s.band,
                    s.sheet,
                    s.face == BookletSide::Back,
                )
            })
            .collect();
        v.dedup();
        v
    }

    fn plan(pages: usize, spec: &BookletSpec) -> BookletLayout {
        plan_booklet(LETTER, &vec![PORTRAIT; pages], spec).expect("plans")
    }

    /// `(printed sheet, band, booklet sheet)` for every front face.
    fn fronts(layout: &BookletLayout) -> Vec<(usize, usize, usize)> {
        let mut v: Vec<_> = layout
            .slots
            .iter()
            .filter(|s| s.side == BookletSide::Front)
            .map(|s| (s.printed_sheet, s.band, s.sheet))
            .collect();
        v.dedup();
        v
    }

    /// The operator's example: four pages, two booklet faces per sheet.
    /// Two rows win on portrait Letter, the booklet sits in the top band
    /// at twice the scale of a 1×2 grid, and the bottom band is blank.
    #[test]
    fn four_pages_two_per_sheet_stack_in_two_rows() {
        let layout = plan(4, &spec(2, BandOrder::CutAndStack));
        assert_eq!(layout.grid, (2, 1));
        assert_eq!(layout.printed_sheets, 1);
        assert_eq!(fronts(&layout), vec![(1, 0, 1)]);
        let front: Vec<_> = layout.slots.iter().take(2).collect();
        assert_eq!(front[0].source, Some(3));
        assert_eq!(front[1].source, Some(0));
        assert_eq!(front[0].cell, Rect::new(0.0, 0.0, 306.0, 396.0));
        assert_eq!(front[1].cell, Rect::new(306.0, 0.0, 306.0, 396.0));
        assert!((front[0].fit.expect("placed").scale - 0.5).abs() < 1e-9);
        let back: Vec<_> = layout.slots.iter().skip(2).collect();
        assert_eq!((back[0].source, back[1].source), (Some(1), Some(2)));
        assert_eq!(back[0].side, BookletSide::Back);
        let note = layout
            .bands_note(&spec(2, BandOrder::CutAndStack).bands)
            .expect("noted");
        assert!(note.contains("2x1 grid") && note.contains("1 band(s) left blank"));
    }

    #[test]
    fn repeat_fills_every_band_with_the_same_sheet() {
        let layout = plan(4, &spec(2, BandOrder::Repeat));
        assert_eq!(fronts(&layout), vec![(1, 0, 1), (1, 1, 1)]);
        let lower = layout.slots.iter().find(|s| s.band == 1).expect("band 1");
        assert_eq!(lower.cell.y, 396.0);
        assert_eq!(lower.source, Some(3));
        let note = layout
            .bands_note(&spec(2, BandOrder::Repeat).bands)
            .expect("noted");
        assert!(!note.contains("blank"));
    }

    /// Sixteen pages are four booklet sheets; three bands need two printed
    /// sheets, and the third band of each is blank.
    #[test]
    fn three_per_sheet_leaves_the_trailing_bands_blank() {
        let layout = plan(16, &spec(3, BandOrder::CutAndStack));
        assert_eq!(layout.printed_sheets, 2);
        assert_eq!(
            fronts(&layout),
            vec![(1, 0, 1), (1, 1, 3), (2, 0, 2), (2, 1, 4)]
        );
        assert!(layout.slots.iter().all(|s| s.band < 2));
        assert_eq!(
            BookletBands {
                per_sheet: 3,
                ..BookletBands::default()
            }
            .blank_bands(4),
            2
        );
    }

    #[test]
    fn sequential_puts_consecutive_sheets_together() {
        let stacked = plan(16, &spec(2, BandOrder::CutAndStack));
        assert_eq!(
            fronts(&stacked),
            vec![(1, 0, 1), (1, 1, 3), (2, 0, 2), (2, 1, 4)]
        );
        let sequential = plan(16, &spec(2, BandOrder::Sequential));
        assert_eq!(
            fronts(&sequential),
            vec![(1, 0, 1), (1, 1, 2), (2, 0, 3), (2, 1, 4)]
        );
    }

    /// Each band's back lands behind its front once the sheet turns over the
    /// edge the pairing assumes: columns mirror for a side-by-side binding.
    #[test]
    fn back_faces_mirror_columns_for_a_side_binding() {
        let spec = BookletSpec {
            auto_rotate: false,
            ..spec(4, BandOrder::CutAndStack)
        };
        let layout = plan(16, &spec);
        assert_eq!(layout.grid, (2, 2));
        for band in 0..4 {
            let bbox = |side| {
                let cells: Vec<_> = layout
                    .slots
                    .iter()
                    .filter(|s| s.band == band && s.side == side)
                    .map(|s| s.cell)
                    .collect();
                let x = cells.iter().map(|c| c.x).fold(f64::INFINITY, f64::min);
                (x, cells[0].y)
            };
            let (fx, fy) = bbox(BookletSide::Front);
            let (bx, by) = bbox(BookletSide::Back);
            assert_eq!(by, fy, "band {band}");
            assert_eq!(bx, LETTER.0 - fx - 306.0, "band {band}");
        }
    }

    /// Rows mirror for a top-bound (`*Tall`) binding, columns stay.
    #[test]
    fn back_faces_mirror_rows_for_a_top_binding() {
        let front = band_rect(LETTER, (2, 2), 1, BookletSide::Front, Binding::LeftTall);
        let back = band_rect(LETTER, (2, 2), 1, BookletSide::Back, Binding::LeftTall);
        assert_eq!(front, Rect::new(306.0, 0.0, 306.0, 396.0));
        assert_eq!(back, Rect::new(306.0, 396.0, 306.0, 396.0));
        let side = band_rect(LETTER, (2, 2), 1, BookletSide::Back, Binding::Right);
        assert_eq!(side, Rect::new(0.0, 0.0, 306.0, 396.0));
    }

    #[test]
    fn a_count_of_zero_or_past_the_limit_is_refused() {
        for per_sheet in [0, MAX_BOOKLETS_PER_SHEET + 1] {
            assert_eq!(
                plan_booklet(
                    LETTER,
                    &[PORTRAIT; 4],
                    &spec(per_sheet, BandOrder::CutAndStack)
                ),
                Err(ImpositionError::BookletBandsOutOfRange {
                    per_sheet,
                    limit: MAX_BOOKLETS_PER_SHEET
                })
            );
        }
    }

    /// The range picks booklet sheets 2–4 first; they are then shared out
    /// over the bands.
    #[test]
    fn a_sheet_range_selects_booklet_sheets_before_banding() {
        let spec = BookletSpec {
            sheets: Some((2, 4)),
            ..spec(2, BandOrder::CutAndStack)
        };
        let layout = plan(16, &spec);
        assert_eq!(layout.total_sheets, 4);
        assert_eq!(layout.printed_sheets, 2);
        assert_eq!(fronts(&layout), vec![(1, 0, 2), (1, 1, 4), (2, 0, 3)]);
        let note = layout.bands_note(&spec.bands).expect("noted");
        assert!(note.contains("1 band(s) left blank"), "{note}");
    }

    #[test]
    fn front_only_subset_still_bands() {
        let spec = BookletSpec {
            subset: BookletSubset::FrontOnly,
            ..spec(2, BandOrder::CutAndStack)
        };
        let layout = plan(16, &spec);
        assert!(layout.slots.iter().all(|s| s.side == BookletSide::Front));
        assert_eq!(layout.slots.len(), 8);
    }

    #[test]
    fn cut_marks_run_along_band_boundaries() {
        let mut spec = spec(2, BandOrder::CutAndStack);
        assert!(plan(4, &spec).cut_marks.is_empty());
        spec.bands.cut_marks = true;
        assert_eq!(
            plan(4, &spec).cut_marks,
            vec![MarkSegment {
                from: (0.0, 396.0),
                to: (612.0, 396.0)
            }]
        );
    }

    #[test]
    fn one_per_sheet_plans_as_before() {
        let layout = plan(8, &spec(1, BandOrder::Repeat));
        assert_eq!((layout.grid, layout.printed_sheets), ((1, 1), 2));
        assert!(
            layout
                .slots
                .iter()
                .all(|s| s.sheet == s.printed_sheet && s.band == 0)
        );
        assert!(layout.cut_marks.is_empty());
        assert_eq!(layout.bands_note(&BookletBands::default()), None);
    }
    /// The operator's single-sided example: four pages, two per printed
    /// page, one side of the paper. The outer face (4, 1) fills the top
    /// band and the inner face (2, 3) the bottom one.
    #[test]
    fn single_sided_four_pages_put_both_faces_on_one_page() {
        let layout = plan(4, &single(2, BandOrder::CutAndStack));
        assert_eq!((layout.grid, layout.printed_sheets), ((2, 1), 1));
        assert!(layout.slots.iter().all(|s| s.side == BookletSide::Front));
        let placed: Vec<_> = layout.slots.iter().map(|s| (s.band, s.source)).collect();
        assert_eq!(
            placed,
            vec![(0, Some(3)), (0, Some(0)), (1, Some(1)), (1, Some(2))]
        );
        let lower = layout.slots.iter().find(|s| s.band == 1).expect("band 1");
        assert_eq!(lower.cell, Rect::new(0.0, 396.0, 306.0, 396.0));
        let note = layout
            .bands_note(&single(2, BandOrder::CutAndStack).bands)
            .expect("noted");
        assert!(note.contains("Single-sided") && !note.contains("left blank"));
    }

    #[test]
    fn single_sided_orders_count_faces() {
        let stacked = plan(8, &single(2, BandOrder::CutAndStack));
        assert_eq!(stacked.printed_sheets, 2);
        assert_eq!(
            faces(&stacked),
            vec![
                (1, 0, 1, false),
                (1, 1, 2, false),
                (2, 0, 1, true),
                (2, 1, 2, true)
            ]
        );
        let sequential = plan(8, &single(2, BandOrder::Sequential));
        assert_eq!(
            faces(&sequential),
            vec![
                (1, 0, 1, false),
                (1, 1, 1, true),
                (2, 0, 2, false),
                (2, 1, 2, true)
            ]
        );
    }

    #[test]
    fn single_sided_repeat_prints_one_page_per_face() {
        let layout = plan(4, &single(2, BandOrder::Repeat));
        assert_eq!(layout.printed_sheets, 2);
        assert_eq!(
            faces(&layout),
            vec![
                (1, 0, 1, false),
                (1, 1, 1, false),
                (2, 0, 1, true),
                (2, 1, 1, true)
            ]
        );
    }

    #[test]
    fn single_sided_refuses_a_one_pass_subset_and_notes_one_per_sheet() {
        let mut spec = single(2, BandOrder::CutAndStack);
        spec.subset = BookletSubset::FrontOnly;
        assert_eq!(
            plan_booklet(LETTER, &[PORTRAIT; 4], &spec),
            Err(ImpositionError::BookletSubsetWithSingleSided)
        );
        let one = single(1, BandOrder::CutAndStack);
        let layout = plan(4, &one);
        assert_eq!(layout.printed_sheets, 2);
        assert!(layout.bands_note(&one.bands).is_some());
    }
}
