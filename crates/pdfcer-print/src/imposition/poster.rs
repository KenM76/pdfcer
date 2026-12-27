//! Poster mode: one oversized page tiled across many sheets.

use super::*;

// ---------------------------------------------------------------------------
// Poster
// ---------------------------------------------------------------------------

/// The Poster mode's settings — one oversized page across many sheets.
///
/// The inverse problem from N-up, and materially more work than it, which
/// the RAG flags directly: poster tiling needs a shared coordinate
/// transform across N physical sheets plus overlap duplication, where
/// N-up is a composition into cells of one sheet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PosterSpec {
    /// Magnification applied to the whole poster BEFORE tiling, where
    /// `1.0` is 100%.
    ///
    /// Distinct from Size mode's Custom Scale (sourced): that fits ONE
    /// page to ONE printable area, this decides how big the assembled
    /// poster is and therefore how many sheets it takes.
    pub tile_scale: f64,
    /// Shared border, in points, duplicated onto adjacent tiles so the
    /// sheets can be aligned and taped without a gap at the seam.
    ///
    /// The RAG found no fixed Acrobat default — community sourcing
    /// suggests operators choose a low single-digit mm/inch value — so
    /// pdfcer does not invent one either; [`Default`] leaves it at zero and
    /// the shell asks.
    pub overlap_pt: f64,
    /// Cut marks: reserves a [`POSTER_MARK_BAND_PT`] band on the top and
    /// left of each sheet, and [`PosterLayout::cut_mark_segments`] returns
    /// the marks to stroke in it. The band can cost extra sheets.
    pub cut_marks: bool,
    /// Assembly labels: reserves the top band, and
    /// [`PosterLayout::label_rect`] / [`PosterLayout::tile_label`] give
    /// where and what to print in it.
    pub labels: bool,
    /// Tile only pages that exceed the printable area; pages that already
    /// fit print normally, untiled, in the same job.
    ///
    /// See [`Self::tiles_page`] for the predicate and for what the source
    /// does not settle.
    pub tile_only_large_pages: bool,
    /// Refuse a poster needing more tiles than this.
    ///
    /// A field rather than a constant because it is a policy an operator
    /// may legitimately override for a genuine wall-sized job, and a hard
    /// constant would make that impossible rather than deliberate.
    /// [`Default`] sets [`DEFAULT_MAX_TILES`].
    pub max_tiles: u32,
}

impl Default for PosterSpec {
    /// 100%, no overlap, no marks, no labels, tile everything, default
    /// ceiling.
    ///
    /// `tile_only_large_pages` defaults to **false** — do exactly what was
    /// asked. Acrobat's own default state for that checkbox is not in the
    /// source material, and defaulting it on would silently pass some
    /// pages through untiled in a mode the operator explicitly chose.
    fn default() -> Self {
        Self {
            tile_scale: 1.0,
            overlap_pt: 0.0,
            cut_marks: false,
            labels: false,
            tile_only_large_pages: false,
            max_tiles: DEFAULT_MAX_TILES,
        }
    }
}

impl PosterSpec {
    /// Whether this page should be tiled at all.
    ///
    /// # The measurement is taken AFTER the tile scale
    ///
    /// A 200-point page at 800% is a 1600-point poster, which is larger
    /// than any sheet — so it is a large page, even though its MediaBox is
    /// smaller than the paper. Measuring the unscaled page instead would
    /// pass it through untiled and print the top-left corner of a poster
    /// eight times too big, silently.
    ///
    /// # What the source does not settle
    ///
    /// The RAG records an explicit GAP: the exact behaviour when the
    /// checkbox is UNCHECKED and a job mixes oversized and normal pages.
    /// pdfcer's answer is the one that needs no special case — with it
    /// unchecked every page is tiled, and a page that fits simply produces
    /// a 1×1 grid. The observable result for that page is the same sheet
    /// it would have got untiled, except that the tile scale applies to
    /// it, which is what selecting Poster mode asked for.
    #[must_use]
    pub fn tiles_page(self, page_pt: (f64, f64), printable_pt: (f64, f64)) -> bool {
        if !self.tile_only_large_pages {
            return true;
        }
        let w = page_pt.0 * self.tile_scale;
        let h = page_pt.1 * self.tile_scale;
        w > printable_pt.0 + EDGE_EPS_PT || h > printable_pt.1 + EDGE_EPS_PT
    }
}

/// Depth, in points, of the band [`plan_poster`] reserves for cut marks and
/// labels: along the top edge when either flag is set, and along the left
/// edge when [`PosterSpec::cut_marks`] is set.
///
/// The band belongs to the imposition, not to the caller, so the CLI and
/// the GUI print the same poster from the same spec. 18 pt (a quarter
/// inch) holds a 12 pt label line with a 3 pt gap on each side.
pub const POSTER_MARK_BAND_PT: f64 = 18.0;

/// Gap, in points, between a mark or label and the edge it must not
/// touch, so a slightly misaligned cut never shows a sliver of ink.
pub const POSTER_MARK_GAP_PT: f64 = 3.0;

/// A straight mark on a sheet, in printable-area points (top-left origin,
/// `+y` down). The caller strokes it; this crate holds no drawing opinion.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MarkSegment {
    /// One end.
    pub from: (f64, f64),
    /// The other end.
    pub to: (f64, f64),
}

/// The assembly label for the tile at `row`, `column` (both zero-based) of
/// a `rows` × `columns` poster of `document`.
///
/// Row and column are reported 1-based and with their totals, because the
/// label's whole job is to tell somebody holding a sheet where it goes in
/// a pile of sheets, and "row 2" without "of 3" does not. A free function
/// so a caller holding one tile needs no [`PosterLayout`].
///
/// ```
/// use pdfcer_print::imposition::poster_tile_label;
/// assert_eq!(poster_tile_label(1, 0, 3, 2, "plan.pdf"), "plan.pdf — row 2 of 3, column 1 of 2");
/// ```
#[must_use]
pub fn poster_tile_label(
    row: usize,
    column: usize,
    rows: usize,
    columns: usize,
    document: &str,
) -> String {
    format!(
        "{document} — row {} of {rows}, column {} of {columns}",
        row + 1,
        column + 1
    )
}

/// One sheet of a poster.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PosterTile {
    /// Row in the tile grid, zero-based, counting down.
    pub row: usize,
    /// Column, zero-based, counting right.
    pub column: usize,
    /// The region of the SOURCE PAGE this tile shows, in the page's own
    /// points with a top-left origin and `+y` down.
    ///
    /// Already divided back through [`PosterSpec::tile_scale`], so a
    /// caller renders this rectangle of the page at
    /// `tile_scale × device-scale` and needs to know nothing about the
    /// poster's coordinate space. The rectangle is CLIPPED to the page, so
    /// a trailing tile that runs past the edge asks for only the part that
    /// exists rather than for pixels the page does not have.
    pub source_pt: Rect,
    /// Where that content lands on this sheet, in printable-area points.
    ///
    /// Anchored at the printable origin (inside the mark band, when one is
    /// reserved — see [`PosterLayout::mark_band_pt`]), NOT centred. A partial trailing
    /// tile therefore has its content in the top-left corner and blank
    /// paper to the right and below. Centring it is the plausible
    /// alternative and is wrong for assembly: the tiles are taped together
    /// on a grid, and a centred partial tile shifts its content away from
    /// the seam it has to meet. Not sourced either way; chosen from what
    /// the assembled poster needs.
    pub sheet_pt: Rect,
    /// The part of [`Self::sheet_pt`] to KEEP when trimming — the overlap
    /// band is removed from the LEADING edges only.
    ///
    /// The band shared by tiles `c` and `c+1` is the trailing overlap of
    /// `c` and the leading overlap of `c+1`; exactly one copy must go.
    /// Trimming the leading edge means the first tile of each row and
    /// column keeps its full margin, which is what you want at the outside
    /// of the poster. With no overlap this equals `sheet_pt`, and cut
    /// marks have nothing to mark.
    pub trim_pt: Rect,
}

/// A complete poster imposition for ONE source page.
#[derive(Debug, Clone, PartialEq)]
pub struct PosterLayout {
    /// Tile rows.
    pub rows: usize,
    /// Tile columns.
    pub columns: usize,
    /// The assembled poster's size in points, after the tile scale.
    pub poster_pt: (f64, f64),
    /// The overlap actually used, echoed so a caller drawing cut marks
    /// does not have to carry the spec alongside the layout.
    pub overlap_pt: f64,
    /// Whether to draw [`Self::cut_mark_segments`].
    pub cut_marks: bool,
    /// Whether to print [`Self::tile_label`] on each sheet.
    pub labels: bool,
    /// The tiles, row-major: all of row 0 left to right, then row 1.
    pub tiles: Vec<PosterTile>,
}

impl PosterLayout {
    /// The assembly label for one tile; see [`poster_tile_label`].
    ///
    /// Sourced as "filename + tile position". The filename is the
    /// caller's — this crate has never seen a file — so it is a parameter
    /// rather than a field, which also keeps [`PosterSpec`] free of an
    /// owned `String` and therefore `Copy`.
    #[must_use]
    pub fn tile_label(&self, tile: &PosterTile, document: &str) -> String {
        poster_tile_label(tile.row, tile.column, self.rows, self.columns, document)
    }

    /// The band [`plan_poster`] reserved, as `(left, top)` in points:
    /// [`POSTER_MARK_BAND_PT`] on the top when marks or labels are on, on
    /// the left when cut marks are on, otherwise zero. Every tile's
    /// [`PosterTile::sheet_pt`] already starts inside it.
    #[must_use]
    pub fn mark_band_pt(&self) -> (f64, f64) {
        mark_band(self.cut_marks, self.labels)
    }

    /// The cut marks for one tile, empty when [`Self::cut_marks`] is off.
    ///
    /// One mark per cut line, collinear with it and lying wholly in the
    /// reserved band, so no mark covers the drawing:
    ///
    /// - the TOP edge of [`PosterTile::trim_pt`], marked in the left band;
    /// - the LEFT edge, marked in the top band.
    ///
    /// Only leading edges are cut: a tile's trailing overlap is covered by
    /// the next tile, so its right and bottom edges are never cut. One mark
    /// per line suffices because every cut line is parallel to a paper edge.
    #[must_use]
    pub fn cut_mark_segments(&self, tile: &PosterTile) -> Vec<MarkSegment> {
        if !self.cut_marks {
            return Vec::new();
        }
        let (left, top) = self.mark_band_pt();
        let t = tile.trim_pt;
        vec![
            MarkSegment {
                from: (0.0, t.y),
                to: (left - POSTER_MARK_GAP_PT, t.y),
            },
            MarkSegment {
                from: (t.x, 0.0),
                to: (t.x, top - POSTER_MARK_GAP_PT),
            },
        ]
    }

    /// Where to print one tile's label, `None` when [`Self::labels`] is off.
    ///
    /// A box in the top band, [`POSTER_MARK_GAP_PT`] clear of the band's
    /// edges and of the left cut mark, running to the right edge of the
    /// tile's content. Its height (12 pt at the default band) is the label's
    /// font size. The band continues to the printable area's right edge, so
    /// a label wider than a narrow trailing tile may run past the box.
    #[must_use]
    pub fn label_rect(&self, tile: &PosterTile) -> Option<Rect> {
        if !self.labels {
            return None;
        }
        let (_, top) = self.mark_band_pt();
        let x = tile.trim_pt.x + POSTER_MARK_GAP_PT;
        Some(Rect::new(
            x,
            POSTER_MARK_GAP_PT,
            (tile.sheet_pt.right() - x).max(0.0),
            top - 2.0 * POSTER_MARK_GAP_PT,
        ))
    }
}

/// `(left, top)` band depths for the given flags; see
/// [`PosterLayout::mark_band_pt`].
fn mark_band(cut_marks: bool, labels: bool) -> (f64, f64) {
    let left = if cut_marks { POSTER_MARK_BAND_PT } else { 0.0 };
    let top = if cut_marks || labels {
        POSTER_MARK_BAND_PT
    } else {
        0.0
    };
    (left, top)
}

/// Tile one page across sheets.
///
/// # Errors
///
/// - [`ImpositionError::EmptySheet`] when the printable area, less any
///   mark band ([`PosterLayout::mark_band_pt`]), has no positive extent;
///   the error reports the size left after the band.
/// - [`ImpositionError::DegeneratePage`] when the page has none. Unlike
///   N-up, poster mode cannot degrade this gracefully — a zero-extent
///   poster has no tiles at all, and returning zero sheets for a page the
///   operator asked to print would look like success.
/// - [`ImpositionError::InvalidTileScale`] for a non-finite or
///   non-positive magnification.
/// - [`ImpositionError::NegativeOverlap`] — a negative overlap describes a
///   GAP between tiles, i.e. content that lands on no sheet.
/// - [`ImpositionError::OverlapExceedsSheet`] when the overlap is not
///   smaller than the printable extent, which makes the stride zero or
///   negative and the tiling infinite.
/// - [`ImpositionError::TooManyTiles`] past [`PosterSpec::max_tiles`].
///
/// Callers honouring [`PosterSpec::tile_only_large_pages`] should ask
/// [`PosterSpec::tiles_page`] first and print the page normally when it
/// answers false; this function tiles whatever it is given.
pub fn plan_poster(
    printable_pt: (f64, f64),
    page_pt: (f64, f64),
    spec: &PosterSpec,
) -> Result<PosterLayout, ImpositionError> {
    let (band_left, band_top) = mark_band(spec.cut_marks, spec.labels);
    let sheet_w = printable_pt.0 - band_left;
    let sheet_h = printable_pt.1 - band_top;
    if !Rect::new(0.0, 0.0, sheet_w, sheet_h).is_positive() {
        return Err(ImpositionError::EmptySheet {
            width_pt: sheet_w,
            height_pt: sheet_h,
        });
    }
    if !Rect::new(0.0, 0.0, page_pt.0, page_pt.1).is_positive() {
        return Err(ImpositionError::DegeneratePage {
            width_pt: page_pt.0,
            height_pt: page_pt.1,
        });
    }
    validate_poster_spec(spec, sheet_w, sheet_h)?;

    let poster_w = page_pt.0 * spec.tile_scale;
    let poster_h = page_pt.1 * spec.tile_scale;
    let stride_x = sheet_w - spec.overlap_pt;
    let stride_y = sheet_h - spec.overlap_pt;

    let columns = tile_count(poster_w, spec.overlap_pt, stride_x);
    let rows = tile_count(poster_h, spec.overlap_pt, stride_y);
    let total = (rows as u64).saturating_mul(columns as u64);
    if total == 0 || total > u64::from(spec.max_tiles) {
        return Err(ImpositionError::TooManyTiles {
            tiles: total,
            limit: spec.max_tiles,
        });
    }

    let mut tiles = Vec::with_capacity(rows * columns);
    for row in 0..rows {
        for column in 0..columns {
            let x = column as f64 * stride_x;
            let y = row as f64 * stride_y;
            // Clip the trailing tile to the poster: asking a renderer for
            // page content past the page's own edge is asking for pixels
            // that do not exist, and different renderers invent different
            // things there.
            let w = (poster_w - x).min(sheet_w).max(0.0);
            let h = (poster_h - y).min(sheet_h).max(0.0);
            let lead_x = if column > 0 { spec.overlap_pt } else { 0.0 };
            let lead_y = if row > 0 { spec.overlap_pt } else { 0.0 };
            tiles.push(PosterTile {
                row,
                column,
                source_pt: Rect::new(
                    x / spec.tile_scale,
                    y / spec.tile_scale,
                    w / spec.tile_scale,
                    h / spec.tile_scale,
                ),
                sheet_pt: Rect::new(band_left, band_top, w, h),
                trim_pt: Rect::new(
                    band_left + lead_x,
                    band_top + lead_y,
                    (w - lead_x).max(0.0),
                    (h - lead_y).max(0.0),
                ),
            });
        }
    }

    Ok(PosterLayout {
        rows,
        columns,
        poster_pt: (poster_w, poster_h),
        overlap_pt: spec.overlap_pt,
        cut_marks: spec.cut_marks,
        labels: spec.labels,
        tiles,
    })
}

/// The `spec` checks `plan_poster` makes once the usable sheet is known.
fn validate_poster_spec(
    spec: &PosterSpec,
    sheet_w: f64,
    sheet_h: f64,
) -> Result<(), ImpositionError> {
    if !spec.tile_scale.is_finite() || spec.tile_scale <= 0.0 {
        return Err(ImpositionError::InvalidTileScale(spec.tile_scale));
    }
    if !spec.overlap_pt.is_finite() || spec.overlap_pt < 0.0 {
        return Err(ImpositionError::NegativeOverlap(spec.overlap_pt));
    }
    // Checked against BOTH axes even when the poster is one tile wide.
    // An overlap wider than the sheet is nonsense whether or not this
    // particular poster happens to hide it, and letting it through on the
    // narrow case means the same setting works on one document and refuses
    // on the next — which reads as a pdfcer bug rather than as bad input.
    if spec.overlap_pt >= sheet_w {
        return Err(ImpositionError::OverlapExceedsSheet {
            overlap_pt: spec.overlap_pt,
            sheet_pt: sheet_w,
        });
    }
    if spec.overlap_pt >= sheet_h {
        return Err(ImpositionError::OverlapExceedsSheet {
            overlap_pt: spec.overlap_pt,
            sheet_pt: sheet_h,
        });
    }
    Ok(())
}

/// How many tiles cover `poster` points when each tile spans
/// `stride + overlap` and advances by `stride`.
///
/// # The derivation, because an off-by-one here costs a sheet per row
///
/// Tile `i` covers `[i·stride, i·stride + sheet)`. The last tile must
/// reach the poster's far edge, so `(n−1)·stride + sheet ≥ poster`, i.e.
/// `n ≥ (poster − overlap) / stride` once `sheet = stride + overlap` is
/// substituted. Hence the ceiling of that ratio, floored at one.
///
/// [`EDGE_EPS_PT`] is subtracted before the ceiling for the same reason
/// [`crate::place_page`] tolerates half a point: an exact fit that lands a
/// float's-breadth over the boundary would otherwise add a whole extra
/// sheet carrying a sliver of content nobody can see. A tolerance in the
/// tile count is worth more than one in a placement — the cost of being
/// wrong is a sheet of paper, not a rounding error.
fn tile_count(poster: f64, overlap: f64, stride: f64) -> usize {
    // `stride.is_finite() && stride > 0.0` rather than `!(stride > 0.0)`:
    // the negated form also catches NaN, but clippy rejects negated
    // comparisons on partially-ordered types for exactly the reason that
    // makes them tempting here — a reader cannot tell whether the NaN case
    // was intended or overlooked. Spelling both conditions out says it.
    if !stride.is_finite() || stride <= 0.0 || !poster.is_finite() {
        // Unreachable from `plan_poster`, which validates the stride
        // first. Returning one rather than panicking keeps this module's
        // "never panic on caller input" property true of every function in
        // it, not just the public ones.
        return 1;
    }
    let raw = (poster - overlap - EDGE_EPS_PT) / stride;
    if !raw.is_finite() {
        return 1;
    }
    let n = raw.ceil();
    if n <= 1.0 {
        1
    } else if n >= u32::MAX as f64 {
        // Saturate rather than wrap through an `as` cast. The caller's
        // `max_tiles` check refuses it immediately afterwards; what must
        // not happen is a huge count becoming a small one on the way.
        u32::MAX as usize
    } else {
        n as usize
    }
}
