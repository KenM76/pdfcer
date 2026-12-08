//! Booklet imposition: the fold pairing and its placement on sheets.

use super::*;

mod leaves;
pub use leaves::*;

/// Upper bound on sheets a booklet may produce.
///
/// Purely an allocation guard. [`plan_booklet`]'s page count comes from a
/// real slice and cannot realistically reach this, but
/// [`booklet_pairing`] takes a bare count and is public, so a caller can
/// hand it `usize::MAX`.
pub const MAX_BOOKLET_SHEETS: usize = 100_000;

/// Which edge the finished booklet is bound on, and therefore how a sheet
/// is split.
///
/// # What the source does and does not say
///
/// Sourced: the four values exist, `Left` is the documented default
/// (book-style, for left-to-right reading text), and the "(Tall)" variants
/// "handle landscape-oriented source pages differently from the plain
/// Left/Right pair". Explicitly recorded as a **GAP**: the exact geometric
/// difference between `Left` and `Left (Tall)`.
///
/// # The interpretation this module implements
///
/// The four values decompose into two independent bits, which is what
/// makes four values rather than three or five:
///
/// - **Split axis** — plain `Left`/`Right` divide the sheet down the
///   middle into two side-by-side halves (a vertical fold line, the
///   ordinary book). The `Tall` variants divide it across the middle into
///   two stacked halves (a horizontal fold line), which is what a
///   landscape source page needs to end up upright in the finished
///   booklet.
/// - **Binding side** — `Left` puts the reader's first page in the half
///   that is second along the split axis (the RIGHT half, or the BOTTOM
///   half when stacked); `Right` mirrors it.
///
/// The pairing ARITHMETIC is identical for `Left` and `LeftTall` — only
/// the axis differs. That is the assumption most consistent with the
/// sourced statement that the Tall variants are about page *orientation*
/// rather than about page *order*, and it is isolated in
/// [`Binding::split`] so a correction touches one function.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Binding {
    /// Fold down the middle; first page on the right. Acrobat's default.
    #[default]
    Left,
    /// Fold down the middle; first page on the left (right-to-left
    /// reading).
    Right,
    /// Fold across the middle; first page in the lower half.
    LeftTall,
    /// Fold across the middle; first page in the upper half.
    RightTall,
}

/// Which physical half of a sheet side a page occupies.
///
/// Named by position rather than by role (`Leading`/`Trailing`) because
/// the consumer of this is a renderer placing a rectangle, and "left" is
/// something it can check against the rectangle it was given. A role name
/// would have to be decoded through [`Binding`] at every call site.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SheetHalf {
    /// Left half of a side-by-side split.
    Left,
    /// Right half of a side-by-side split.
    Right,
    /// Upper half of a stacked split.
    Top,
    /// Lower half of a stacked split.
    Bottom,
}

impl Binding {
    /// Whether this binding stacks the two halves instead of placing them
    /// side by side.
    #[must_use]
    pub fn is_stacked(self) -> bool {
        matches!(self, Self::LeftTall | Self::RightTall)
    }

    /// Whether this binding mirrors the spread — i.e. puts the reader's
    /// first page in the FIRST half along the split axis rather than the
    /// second.
    #[must_use]
    pub fn is_mirrored(self) -> bool {
        matches!(self, Self::Right | Self::RightTall)
    }

    /// The two halves of a sheet side, in `(first, second)` order along
    /// the split axis, together with their names.
    ///
    /// `first` is the left half of a side-by-side split, or the upper half
    /// of a stacked one. The pairing in [`booklet_pairing`] is expressed
    /// in these same terms, so the two never need to agree about anything
    /// except which is first.
    #[must_use]
    pub fn split(self, printable_pt: (f64, f64)) -> ((SheetHalf, Rect), (SheetHalf, Rect)) {
        let (w, h) = printable_pt;
        if self.is_stacked() {
            (
                (SheetHalf::Top, Rect::new(0.0, 0.0, w, h / 2.0)),
                (SheetHalf::Bottom, Rect::new(0.0, h / 2.0, w, h / 2.0)),
            )
        } else {
            (
                (SheetHalf::Left, Rect::new(0.0, 0.0, w / 2.0, h)),
                (SheetHalf::Right, Rect::new(w / 2.0, 0.0, w / 2.0, h)),
            )
        }
    }
}

/// Which sides of the imposed sheets actually print.
///
/// The manual-duplex workflow: print [`Self::FrontOnly`], physically flip
/// the stack, print [`Self::BackOnly`] over the same paper. The RAG
/// records a well-documented real failure mode here — operators
/// mis-ordering or mis-flipping the stack between the two passes, giving
/// upside-down or out-of-sequence pages — and notes that disclosing the
/// exact flip instruction on screen is a cheap way to beat Acrobat at it.
/// That disclosure is a shell's job; this enum is what it keys off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BookletSubset {
    /// Both sides, in front-back-front-back order. Needs a duplex printer.
    #[default]
    BothSides,
    /// Front sides only — the first pass of a manual duplex job.
    FrontOnly,
    /// Back sides only — the second pass, after the stack is flipped.
    BackOnly,
}

/// Which side of a physical sheet a slot is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BookletSide {
    /// The side printed first.
    Front,
    /// The reverse.
    Back,
}

/// The Booklet mode's settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BookletSpec {
    /// Binding edge and split axis.
    pub binding: Binding,
    /// Which sides print.
    pub subset: BookletSubset,
    /// A 1-based, inclusive range of PHYSICAL SHEETS, or `None` for all.
    ///
    /// Sourced, and the sourced part is the trap: this is a count of
    /// sheets of the IMPOSED booklet, **not** a range of document pages.
    /// "Sheets 1 to 1" of a 40-page booklet prints the outermost sheet,
    /// which carries document pages 40, 1, 2 and 39 — which is exactly the
    /// point (a different paper stock for the cover), and exactly what a
    /// document-page reading would get wrong while looking right.
    ///
    /// Modelled as an `Option<(usize, usize)>` rather than a pair of
    /// sentinel zeros so that "all sheets" is a value rather than a
    /// convention someone has to know.
    ///
    /// With [`Self::bands`] above 1 the range still counts booklet sheets;
    /// the selected sheets are then shared out over the bands
    /// ([`plan_booklet`]).
    pub sheets: Option<(usize, usize)>,
    /// Turn a page a quarter turn inside its half when that makes it
    /// bigger.
    ///
    /// Not sourced for booklet — Acrobat documents auto-rotate as an N-up
    /// sub-option. It is offered here because a booklet half is the most
    /// aggressively non-square cell this module produces (half a portrait
    /// sheet is 1:2.9), so a portrait page placed upright in one lands at
    /// roughly half the size it reaches turned. Left to the caller rather
    /// than forced, and flagged as pdfcer's own addition.
    pub auto_rotate: bool,
    /// How many booklet sheet faces share one printed sheet, in what
    /// order, and whether cut lines separate them.
    pub bands: BookletBands,
}

/// The two pages on one side of one sheet, in split-axis order.
///
/// `None` is a genuine blank — a position the fold requires and the
/// document does not fill. It is represented rather than omitted because
/// a blank half still consumes paper, still needs its cell known (a caller
/// may want to stamp it), and above all because a *missing* entry and a
/// *blank* entry would be indistinguishable to a caller counting slots.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BookletSpread {
    /// The left half (side-by-side split) or upper half (stacked split).
    pub first: Option<usize>,
    /// The right half, or lower half.
    pub second: Option<usize>,
}

/// One physical sheet of an imposed booklet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BookletSheet {
    /// 1-based sheet number, matching the operator-facing "Sheets from /
    /// to" control.
    pub number: usize,
    /// The side printed first.
    pub front: BookletSpread,
    /// The reverse of that sheet.
    pub back: BookletSpread,
}

/// Compute the page-to-sheet pairing for a saddle-stitched booklet.
///
/// Returned as its own function, separate from any geometry, because the
/// pairing is the only genuinely non-obvious arithmetic in this module and
/// deserves to be checkable without constructing rectangles.
///
/// # The rule
///
/// A booklet is a stack of sheets folded together, so **each sheet carries
/// four pages: two from the front of the document and two from the back.**
/// Pad the document to a multiple of four with blanks at the END (so the
/// blanks land at the back of the finished booklet, where a reader expects
/// them), then for zero-based sheet `s` of `N` padded pages, in 1-based
/// page numbers:
///
/// ```text
/// front:  outer = N − 2s        inner = 2s + 1
/// back:   inner = 2s + 2        outer = N − 2s − 1
/// ```
///
/// For `N = 8` that is sheet 1 → front `8 | 1`, back `2 | 7`; sheet 2 →
/// front `6 | 3`, back `4 | 5`. Fold the stack and the pages read 1
/// through 8.
///
/// # Why the front and back put the outer page on opposite halves
///
/// This is the part that gets written wrong. On the front side the outer
/// page (`8`) is on the LEFT and the inner page (`1`) on the right. Turn
/// that same sheet over about its vertical axis and left becomes right, so
/// on the back the page behind `1` — page `2` — is now on the LEFT and the
/// page behind `8` — page `7` — is on the right.
///
/// The naive version keeps the outer page on the same side for both faces.
/// It produces a booklet that is right on the front of every sheet and
/// transposed on every back, which reads correctly for the first two pages
/// and then alternates — the sort of wrong that survives a quick glance at
/// sheet one.
///
/// # Non-multiples of four
///
/// Padding is the whole answer, and it must be at the end. A 5-page
/// document pads to 8, so pages 6, 7 and 8 are blank: sheet 1 front is
/// `blank | 1`, back is `2 | blank`; sheet 2 front is `blank | 3`, back is
/// `4 | 5`. The blanks are scattered across both sheets — they are *not*
/// all on the last sheet — which is correct, because the fold interleaves
/// the front and back of the document. An implementation that grouped the
/// blanks onto the final sheet would produce a booklet that reads 1, 2, 3,
/// 4, 5 and then has a blank leaf in the middle.
///
/// # Errors
///
/// - [`ImpositionError::NoPages`] for a zero-page booklet. A booklet of
///   nothing has no sheets, and returning an empty sheet list would be
///   indistinguishable from success.
/// - [`ImpositionError::BookletTooLarge`] past [`MAX_BOOKLET_SHEETS`], or
///   if padding the count would overflow. This function takes a bare
///   count, so it is reachable with `usize::MAX`.
pub fn booklet_pairing(
    page_count: usize,
    binding: Binding,
) -> Result<Vec<BookletSheet>, ImpositionError> {
    if page_count == 0 {
        return Err(ImpositionError::NoPages);
    }
    let Some(padded) = page_count.div_ceil(4).checked_mul(4) else {
        return Err(ImpositionError::BookletTooLarge {
            pages: page_count,
            limit: MAX_BOOKLET_SHEETS,
        });
    };
    let sheet_count = padded / 4;
    if sheet_count > MAX_BOOKLET_SHEETS {
        return Err(ImpositionError::BookletTooLarge {
            pages: page_count,
            limit: MAX_BOOKLET_SHEETS,
        });
    }

    // 1-based page number -> zero-based index, or None if it is one of the
    // pad positions. The single place the blank rule lives.
    let source = |number: usize| -> Option<usize> {
        if number >= 1 && number <= page_count {
            Some(number - 1)
        } else {
            None
        }
    };

    let mirrored = binding.is_mirrored();
    // Assemble a spread from its (outer, inner) pair in READING terms and
    // let the binding decide which physical half each lands in. Doing the
    // mirror once, here, is what keeps `Right` from being a second copy of
    // the whole arithmetic — and a second copy is how the two bindings
    // drift apart.
    let spread = |left: usize, right: usize| -> BookletSpread {
        if mirrored {
            BookletSpread {
                first: source(right),
                second: source(left),
            }
        } else {
            BookletSpread {
                first: source(left),
                second: source(right),
            }
        }
    };

    let sheets = (0..sheet_count)
        .map(|s| BookletSheet {
            number: s + 1,
            // Front: outer page on the left, inner page on the right.
            front: spread(padded - 2 * s, 2 * s + 1),
            // Back: the flip swaps them — see this function's docs.
            back: spread(2 * s + 2, padded - 2 * s - 1),
        })
        .collect();
    Ok(sheets)
}

/// One page position on one side of one sheet of an imposed booklet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BookletSlot {
    /// 1-based BOOKLET sheet number, matching [`BookletSpec::sheets`]; the
    /// leaf number with [`BandSides::SingleFolded`].
    pub sheet: usize,
    /// 1-based printed sheet within this job. Equal to [`Self::sheet`]
    /// for a whole booklet at one face per printed sheet; group faces by
    /// this, not by `sheet`, once [`BookletSpec::bands`] is above 1.
    pub printed_sheet: usize,
    /// Zero-based band of the printed sheet, in reading order of the FRONT
    /// face; always 0 at one face per printed sheet.
    pub band: usize,
    /// Which side of the PRINTED sheet: always [`BookletSide::Front`]
    /// when [`BandSides::is_single`].
    pub side: BookletSide,
    /// Which face of the BOOKLET sheet this spread is. Equal to
    /// [`Self::side`] except with [`BandSides::SinglePasted`], where an
    /// inner face is printed on the front of the paper; always
    /// [`BookletSide::Front`] for a folded leaf.
    pub face: BookletSide,
    /// Which physical half of that face's band.
    pub half: SheetHalf,
    /// The half's rectangle in printable coordinates. Present even for a
    /// blank, because a blank half still occupies paper a caller may want
    /// to mark.
    pub cell: Rect,
    /// The page placed here, as an index into `page_sizes`, or `None` for
    /// a fold-mandated blank.
    pub source: Option<usize>,
    /// Where that page lands in the half. `None` exactly when
    /// [`Self::source`] is.
    pub fit: Option<CellFit>,
}

/// A complete booklet imposition.
#[derive(Debug, Clone, PartialEq)]
pub struct BookletLayout {
    /// Sheets the whole booklet needs, BEFORE [`BookletSpec::sheets`]
    /// narrows the job. Reported separately from `slots` so a shell can
    /// say "sheets 1–2 of 7" rather than only what it is about to print.
    pub total_sheets: usize,
    /// Pages after padding: to a multiple of four, or of two for folded
    /// leaves.
    pub padded_pages: usize,
    /// Blank positions the fold required. Worth surfacing: three blanks in
    /// a five-page booklet is correct and looks like a bug to an operator
    /// who has not thought about folding.
    pub blank_positions: usize,
    /// Printed sheets this job feeds: the selected booklet sheets spread
    /// over [`BookletSpec::bands`].
    pub printed_sheets: usize,
    /// The band grid as (rows, columns); (1, 1) at one face per sheet.
    pub grid: (usize, usize),
    /// Cut lines between bands in printable coordinates, for FRONT faces
    /// only; empty unless [`BookletBands::cut_marks`] is set.
    pub cut_marks: Vec<MarkSegment>,
    /// The line to print on every printed FRONT, below the bands, when
    /// [`BookletBands::instructions`] is [`BookletInstructions::Margin`].
    pub margin_instruction: Option<InstructionLine>,
    /// The slots that will actually print, in printed-sheet order and,
    /// within a printed sheet, front side before back, band by band.
    pub slots: Vec<BookletSlot>,
}

/// Impose a booklet: pair the pages, choose the band grid, split each band,
/// place each page.
///
/// [`BookletSpec::sheets`] selects booklet sheets FIRST; the selected
/// sheets are then distributed over the bands by [`BookletBands::order`].
/// "Sheets 2 to 5" at two per printed sheet therefore prints booklet
/// sheets 2–5 on two printed sheets, which every range and count can do.
/// With [`BandSides::SingleFolded`] the pages pair into leaves
/// ([`leaf_pairing`]) and the range counts leaves. With margin
/// instructions the bands are planned above a strip of
/// [`INSTRUCTION_STRIP_PT`].
///
/// # Errors
///
/// - [`ImpositionError::NoPages`] for an empty document.
/// - [`ImpositionError::EmptySheet`] when the printable area has no
///   positive extent.
/// - [`ImpositionError::BookletBandsOutOfRange`] for a band count of zero
///   or above [`MAX_BOOKLETS_PER_SHEET`].
/// - [`ImpositionError::BookletSubsetWithSingleSided`] for a front-only or
///   back-only subset with either single-sided [`BandSides`] mode.
/// - [`ImpositionError::BookletTooLarge`] past [`MAX_BOOKLET_SHEETS`].
/// - [`ImpositionError::SheetRangeEmpty`] when [`BookletSpec::sheets`]
///   selects nothing — `from` of zero (the control is 1-based) or `from`
///   after `to`.
/// - [`ImpositionError::SheetRangeBeyondBooklet`] when the range starts
///   past the last sheet.
///
/// A range whose END overruns the booklet is CLAMPED rather than refused:
/// "sheets 3 to 99" of a five-sheet booklet is an operator asking for
/// everything from the third sheet on, and there is exactly one thing they
/// can mean. A range that *starts* past the end has no such reading — it
/// would print nothing — so it is refused.
pub fn plan_booklet(
    printable_pt: (f64, f64),
    page_sizes: &[(f64, f64)],
    spec: &BookletSpec,
) -> Result<BookletLayout, ImpositionError> {
    let (area, margin_instruction) = spec.band_area(printable_pt);
    if !area.is_positive() {
        return Err(ImpositionError::EmptySheet {
            width_pt: printable_pt.0,
            height_pt: printable_pt.1,
        });
    }
    spec.bands.check()?;
    if spec.bands.sides.is_single() && spec.subset != BookletSubset::BothSides {
        return Err(ImpositionError::BookletSubsetWithSingleSided);
    }
    let folded = spec.bands.sides == BandSides::SingleFolded;
    let sheets = if folded {
        leaf_pairing(page_sizes.len(), spec.binding)?
    } else {
        booklet_pairing(page_sizes.len(), spec.binding)?
    };
    let total_sheets = sheets.len();
    let (from, to) = selected_range(spec.sheets, total_sheets)?;
    let selected = sheets.get(from.saturating_sub(1)..to).unwrap_or_default();
    let grid = band_grid((area.width, area.height), page_sizes, spec, selected);
    let units = print_units(selected, spec.bands.sides);
    let printed_sheets = spec.bands.printed_sheets(units.len());
    let mut slots = Vec::new();
    for printed in 0..printed_sheets {
        for &side in &printed_sides(spec) {
            let side_area = side_area(area, printable_pt, side, spec.binding);
            for band in 0..spec.bands.per_sheet {
                let Some(&(sheet, face)) = spec
                    .bands
                    .booklet_sheet_at(units.len(), printed, band)
                    .and_then(|i| units.get(i))
                else {
                    continue;
                };
                let r = band_rect((area.width, area.height), grid, band, side, spec.binding);
                let at = SpreadAt {
                    printed_sheet: printed + 1,
                    band,
                    side,
                    face: face.unwrap_or(side),
                    rect: Rect::new(side_area.x + r.x, side_area.y + r.y, r.width, r.height),
                };
                slots.extend(place_spread(sheet, &at, page_sizes, spec));
            }
        }
    }
    let padded_pages = total_sheets * if folded { 2 } else { 4 };
    Ok(BookletLayout {
        total_sheets,
        padded_pages,
        blank_positions: padded_pages.saturating_sub(page_sizes.len()),
        printed_sheets,
        grid,
        cut_marks: band_cut_marks(area, grid, &spec.bands),
        margin_instruction,
        slots,
    })
}

/// What fills one band, in band-stream order: a booklet sheet (both faces,
/// `None`), one face of one (pasted), or a leaf's single face (folded).
fn print_units(
    selected: &[BookletSheet],
    sides: BandSides,
) -> Vec<(&BookletSheet, Option<BookletSide>)> {
    match sides {
        BandSides::Double => selected.iter().map(|s| (s, None)).collect(),
        BandSides::SinglePasted => selected
            .iter()
            .flat_map(|s| [(s, Some(BookletSide::Front)), (s, Some(BookletSide::Back))])
            .collect(),
        BandSides::SingleFolded => selected
            .iter()
            .map(|s| (s, Some(BookletSide::Front)))
            .collect(),
    }
}

/// The sides of the paper that print: the subset's, or the front alone
/// for single-sided bands.
fn printed_sides(spec: &BookletSpec) -> Vec<BookletSide> {
    if spec.bands.sides.is_single() {
        return vec![BookletSide::Front];
    }
    [BookletSide::Front, BookletSide::Back]
        .into_iter()
        .filter(|side| match spec.subset {
            BookletSubset::BothSides => true,
            BookletSubset::FrontOnly => *side == BookletSide::Front,
            BookletSubset::BackOnly => *side == BookletSide::Back,
        })
        .collect()
}

/// The 1-based inclusive booklet sheet range `sheets` selects, end clamped.
fn selected_range(
    sheets: Option<(usize, usize)>,
    total_sheets: usize,
) -> Result<(usize, usize), ImpositionError> {
    let Some((from, to)) = sheets else {
        return Ok((1, total_sheets));
    };
    if from == 0 || from > to {
        return Err(ImpositionError::SheetRangeEmpty { from, to });
    }
    if from > total_sheets {
        return Err(ImpositionError::SheetRangeBeyondBooklet {
            from,
            sheets: total_sheets,
        });
    }
    Ok((from, to.min(total_sheets)))
}

/// Where one spread lands: its printed sheet, band, face and band rectangle.
struct SpreadAt {
    printed_sheet: usize,
    band: usize,
    side: BookletSide,
    face: BookletSide,
    rect: Rect,
}

/// One face of `sheet` placed in `at.rect`, split by the binding. Written
/// once for both faces so the rotation rule has one home.
fn place_spread(
    sheet: &BookletSheet,
    at: &SpreadAt,
    page_sizes: &[(f64, f64)],
    spec: &BookletSpec,
) -> [BookletSlot; 2] {
    let spread = match at.face {
        BookletSide::Front => sheet.front,
        BookletSide::Back => sheet.back,
    };
    let ((first_half, a), (second_half, b)) = spec.binding.split((at.rect.width, at.rect.height));
    let shift = |r: Rect| Rect::new(at.rect.x + r.x, at.rect.y + r.y, r.width, r.height);
    [
        (first_half, shift(a), spread.first),
        (second_half, shift(b), spread.second),
    ]
    .map(|(half, cell, source)| BookletSlot {
        sheet: sheet.number,
        printed_sheet: at.printed_sheet,
        band: at.band,
        side: at.side,
        face: at.face,
        half,
        cell,
        source,
        fit: source
            .and_then(|i| page_sizes.get(i).copied())
            .map(|size| fit_into_cell(size, cell, spec.auto_rotate)),
    })
}
