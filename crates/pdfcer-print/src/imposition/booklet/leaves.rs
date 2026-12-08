//! Folded single-sided leaves ([`BandSides::SingleFolded`]): two
//! consecutive pages per leaf, folded with the print outside.

use super::*;

/// Pair the pages into single-sided folded leaves.
///
/// Each returned [`BookletSheet`] is one leaf: its `front` spread holds
/// the two pages printed side by side, its `back` is empty. Zero-based
/// leaf `k` carries document pages `2k + 1` and `2k + 2` (1-based); the
/// document pads to a multiple of TWO with a blank at the end.
///
/// # Placement
///
/// The leaf is folded along the split line with the print OUTSIDE, so the
/// fold becomes the finished leaf's edge OPPOSITE the binding and the two
/// cut edges meet at the binding. The page that becomes the leaf's front
/// is therefore the half whose outer edge is the binding edge:
///
/// | [`Binding`] | bound on | first half | second half |
/// |---|---|---|---|
/// | `Left` | left | left: `2k+1` | right: `2k+2` |
/// | `Right` | right | left: `2k+2` | right: `2k+1` |
/// | `LeftTall` | top | top: `2k+1` | bottom: `2k+2` |
/// | `RightTall` | bottom | top: `2k+2` | bottom: `2k+1` |
///
/// Four pages, `Left`: leaf 1 prints `1 | 2`, leaf 2 prints `3 | 4`. Fold
/// leaf 1 so page 2 goes behind page 1: the fold is page 1's right edge,
/// both cut edges are on the left, and turning the leaf over (about its
/// left edge, as a book page turns) shows page 2 upright. `LeftTall` is the
/// same turned a quarter: page 1 on top, the fold its bottom edge, the
/// leaf turning up over the bound top edge. No page is rotated: a fold
/// followed by a turn about a parallel edge leaves the back page upright.
///
/// # Errors
///
/// [`ImpositionError::NoPages`] for zero pages;
/// [`ImpositionError::BookletTooLarge`] past [`MAX_BOOKLET_SHEETS`] leaves.
///
/// # Examples
///
/// ```
/// use pdfcer_print::imposition::{Binding, leaf_pairing};
///
/// let leaves = leaf_pairing(3, Binding::Right)?;
/// assert_eq!((leaves[0].front.first, leaves[0].front.second), (Some(1), Some(0)));
/// assert_eq!((leaves[1].front.first, leaves[1].front.second), (None, Some(2)));
/// # Ok::<(), pdfcer_print::imposition::ImpositionError>(())
/// ```
pub fn leaf_pairing(
    page_count: usize,
    binding: Binding,
) -> Result<Vec<BookletSheet>, ImpositionError> {
    if page_count == 0 {
        return Err(ImpositionError::NoPages);
    }
    let leaves = page_count.div_ceil(2);
    if leaves > MAX_BOOKLET_SHEETS {
        return Err(ImpositionError::BookletTooLarge {
            pages: page_count,
            limit: MAX_BOOKLET_SHEETS,
        });
    }
    let source = |index: usize| (index < page_count).then_some(index);
    Ok((0..leaves)
        .map(|k| {
            let (front, back) = (source(2 * k), source(2 * k + 1));
            let (first, second) = if binding.is_mirrored() {
                (back, front)
            } else {
                (front, back)
            };
            BookletSheet {
                number: k + 1,
                front: BookletSpread { first, second },
                back: BookletSpread::default(),
            }
        })
        .collect())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    const LETTER: (f64, f64) = (612.0, 792.0);

    fn spec(per_sheet: usize, order: BandOrder, binding: Binding) -> BookletSpec {
        BookletSpec {
            binding,
            auto_rotate: true,
            bands: BookletBands {
                per_sheet,
                order,
                sides: BandSides::SingleFolded,
                ..BookletBands::default()
            },
            ..BookletSpec::default()
        }
    }

    fn plan(pages: usize, spec: &BookletSpec) -> BookletLayout {
        plan_booklet(LETTER, &vec![LETTER; pages], spec).expect("plans")
    }

    /// `(band, half, cell, source)` for every slot.
    fn placed(layout: &BookletLayout) -> Vec<(usize, SheetHalf, Rect, Option<usize>)> {
        layout
            .slots
            .iter()
            .map(|s| (s.band, s.half, s.cell, s.source))
            .collect()
    }

    /// `(printed sheet, band, leaf)` once per band.
    fn leaves(layout: &BookletLayout) -> Vec<(usize, usize, usize)> {
        let mut v: Vec<_> = layout
            .slots
            .iter()
            .map(|s| (s.printed_sheet, s.band, s.sheet))
            .collect();
        v.dedup();
        v
    }

    /// Left binding: leaf 1 prints `1 | 2` in the top band, leaf 2 prints
    /// `3 | 4` below it; the left half becomes each leaf's front.
    #[test]
    fn four_pages_two_per_sheet_left_binding() {
        let layout = plan(4, &spec(2, BandOrder::CutAndStack, Binding::Left));
        assert_eq!((layout.grid, layout.printed_sheets), ((2, 1), 1));
        assert!(layout.slots.iter().all(|s| s.side == BookletSide::Front));
        assert!(layout.slots.iter().all(|s| s.face == BookletSide::Front));
        assert_eq!(
            placed(&layout),
            vec![
                (
                    0,
                    SheetHalf::Left,
                    Rect::new(0.0, 0.0, 306.0, 396.0),
                    Some(0)
                ),
                (
                    0,
                    SheetHalf::Right,
                    Rect::new(306.0, 0.0, 306.0, 396.0),
                    Some(1)
                ),
                (
                    1,
                    SheetHalf::Left,
                    Rect::new(0.0, 396.0, 306.0, 396.0),
                    Some(2)
                ),
                (
                    1,
                    SheetHalf::Right,
                    Rect::new(306.0, 396.0, 306.0, 396.0),
                    Some(3)
                ),
            ]
        );
        let note = layout
            .bands_note(&spec(2, BandOrder::CutAndStack, Binding::Left).bands)
            .expect("noted");
        assert!(note.contains("2 leaves per printed sheet"), "{note}");
        assert!(note.contains("print outside"), "{note}");
    }

    /// Top binding (`LeftTall`): the halves stack, page 1 on top so the fold
    /// is its bottom edge; two columns win on portrait Letter.
    #[test]
    fn four_pages_two_per_sheet_top_binding() {
        let layout = plan(4, &spec(2, BandOrder::CutAndStack, Binding::LeftTall));
        assert_eq!((layout.grid, layout.printed_sheets), ((1, 2), 1));
        assert_eq!(
            placed(&layout),
            vec![
                (
                    0,
                    SheetHalf::Top,
                    Rect::new(0.0, 0.0, 306.0, 396.0),
                    Some(0)
                ),
                (
                    0,
                    SheetHalf::Bottom,
                    Rect::new(0.0, 396.0, 306.0, 396.0),
                    Some(1)
                ),
                (
                    1,
                    SheetHalf::Top,
                    Rect::new(306.0, 0.0, 306.0, 396.0),
                    Some(2)
                ),
                (
                    1,
                    SheetHalf::Bottom,
                    Rect::new(306.0, 396.0, 306.0, 396.0),
                    Some(3)
                ),
            ]
        );
    }

    #[test]
    fn a_mirrored_binding_puts_the_front_page_second() {
        for binding in [Binding::Right, Binding::RightTall] {
            let leaves = leaf_pairing(4, binding).unwrap();
            assert_eq!(leaves[0].front.first, Some(1));
            assert_eq!(leaves[0].front.second, Some(0));
            assert_eq!(leaves[1].front.second, Some(2));
            assert_eq!(leaves[1].back, BookletSpread::default());
        }
    }

    #[test]
    fn six_pages_pad_to_two_not_four() {
        let layout = plan(6, &spec(1, BandOrder::CutAndStack, Binding::Left));
        assert_eq!(layout.total_sheets, 3);
        assert_eq!((layout.padded_pages, layout.blank_positions), (6, 0));
        assert_eq!(layout.printed_sheets, 3);
        let five = plan(5, &spec(1, BandOrder::CutAndStack, Binding::Left));
        assert_eq!((five.padded_pages, five.blank_positions), (6, 1));
        assert_eq!(five.slots.last().map(|s| s.source), Some(None));
    }

    #[test]
    fn orders_count_leaves() {
        let stacked = plan(8, &spec(2, BandOrder::CutAndStack, Binding::Left));
        assert_eq!(
            leaves(&stacked),
            vec![(1, 0, 1), (1, 1, 3), (2, 0, 2), (2, 1, 4)]
        );
        let sequential = plan(8, &spec(2, BandOrder::Sequential, Binding::Left));
        assert_eq!(
            leaves(&sequential),
            vec![(1, 0, 1), (1, 1, 2), (2, 0, 3), (2, 1, 4)]
        );
        let note = sequential
            .bands_note(&spec(2, BandOrder::Sequential, Binding::Left).bands)
            .expect("noted");
        assert!(note.contains("sort the pieces by leaf"), "{note}");
    }

    #[test]
    fn repeat_prints_one_page_per_leaf() {
        let layout = plan(4, &spec(2, BandOrder::Repeat, Binding::Left));
        assert_eq!(layout.printed_sheets, 2);
        assert_eq!(
            leaves(&layout),
            vec![(1, 0, 1), (1, 1, 1), (2, 0, 2), (2, 1, 2)]
        );
    }

    #[test]
    fn a_one_pass_subset_is_refused_for_both_single_modes() {
        for sides in [BandSides::SinglePasted, BandSides::SingleFolded] {
            for subset in [BookletSubset::FrontOnly, BookletSubset::BackOnly] {
                let mut spec = spec(2, BandOrder::CutAndStack, Binding::Left);
                spec.bands.sides = sides;
                spec.subset = subset;
                assert_eq!(
                    plan_booklet(LETTER, &[LETTER; 4], &spec),
                    Err(ImpositionError::BookletSubsetWithSingleSided)
                );
            }
        }
    }

    #[test]
    fn the_sheet_range_counts_leaves() {
        let spec = BookletSpec {
            sheets: Some((2, 2)),
            ..spec(1, BandOrder::CutAndStack, Binding::Left)
        };
        let layout = plan(6, &spec);
        let sources: Vec<_> = layout.slots.iter().map(|s| s.source).collect();
        assert_eq!(sources, vec![Some(2), Some(3)]);
    }
}
