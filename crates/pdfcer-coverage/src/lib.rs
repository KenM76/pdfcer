//! # pdfcer-coverage — exact-area coverage masks from outlines
//!
//! An outline of straight lines, quadratic and cubic Bézier curves becomes
//! an 8-bit anti-aliased coverage mask: each byte is `round(255 · a)` where
//! `a` is the area of that pixel the outline covers.
//!
//! ## Contract
//!
//! - Coordinates are mask pixels: x grows right, y grows down, pixel
//!   `(i, j)` is the square `[i, i+1) × [j, j+1)`. Geometry outside the mask
//!   is clipped exactly; nothing needs to fit.
//! - An [`Accumulator`] is reusable: [`Accumulator::begin`] sizes and clears
//!   it, the segment methods add contours, [`Accumulator::finish`] writes
//!   the mask. Keeping one per thread avoids an allocation per mask.
//! - Every contour is closed, by [`Accumulator::close`], by the next
//!   [`Accumulator::move_to`] or by `finish`.
//! - Curves are flattened to chords that stay within the tolerance given to
//!   `begin`, in pixels. Chords lie inside a convex arc, so a coarse
//!   tolerance thins shapes; [`DEFAULT_TOLERANCE`] keeps that to about 0.1%
//!   of a glyph's ink.
//! - A non-finite coordinate, or one beyond [`COORDINATE_LIMIT`], refuses
//!   the whole mask ([`CoverageError`]); no partial mask is written.
//!
//! ## Fill rule
//!
//! The mask is `min(1, |Σ winding · area|)` per pixel. That is the nonzero
//! winding rule wherever a pixel's covered part has one winding number:
//! interiors, holes, and the edges of contours that do not cross inside the
//! pixel. In an edge pixel shared by contours of differing winding (two
//! overlapping strokes of one glyph, say) it is the clamped signed sum, not
//! the union: same-direction overlaps read up to twice their area, opposite
//! ones cancel. The even-odd rule is not offered.
//!
//! ## Method
//!
//! Each edge adds, per scanline it crosses, the signed pixel area lying to
//! its right as differences along x; a running sum over the row then gives
//! every pixel's coverage. The cost is linear in edge length plus mask area.

#![forbid(unsafe_code)]
// Panic-free: outlines come from fonts in untrusted files.
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented
)]

mod edge;

/// Flattening tolerance, in pixels, for text: a chord strays at most 4
/// coverage levels (of 255) from its arc in one pixel, and the ink of a
/// glyph stays within about 0.1% of its true area at 8 px and above. A
/// finer tolerance costs chords and gains nothing a mask can show.
pub const DEFAULT_TOLERANCE: f32 = 1.0 / 64.0;

/// Largest coordinate magnitude accepted: past 2²⁴ an `f32` no longer
/// resolves fractions of a pixel. It also bounds a mask's width and height.
pub const COORDINATE_LIMIT: f32 = 16_777_216.0;

/// Chords one curve is cut into at most, whatever the tolerance asks for.
const MAX_CHORDS: f32 = 1024.0;

/// Why a mask was refused. Nothing is written to the output in any case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CoverageError {
    /// The mask's width or height is zero.
    EmptyMask,
    /// The mask is wider or taller than [`COORDINATE_LIMIT`], its pixel
    /// count overflows, or its buffer could not be allocated.
    TooLarge,
    /// The flattening tolerance is not a positive finite number.
    BadTolerance,
    /// A coordinate was NaN or infinite.
    NonFinite,
    /// A coordinate's magnitude was beyond [`COORDINATE_LIMIT`].
    OutOfRange,
    /// The output slice is not `width · height` bytes long.
    OutputSize,
    /// A segment or `finish` came before a successful `begin`.
    NotBegun,
}

impl std::fmt::Display for CoverageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::EmptyMask => "the coverage mask has zero width or height",
            Self::TooLarge => "the coverage mask is too large",
            Self::BadTolerance => "the flattening tolerance is not a positive finite number",
            Self::NonFinite => "an outline coordinate is not finite",
            Self::OutOfRange => "an outline coordinate is out of range",
            Self::OutputSize => "the output is not width x height bytes",
            Self::NotBegun => "the accumulator was not begun",
        })
    }
}

impl std::error::Error for CoverageError {}

type Point = (f32, f32);

/// The signed-area buffer one mask is accumulated in.
///
/// ```
/// use pdfcer_coverage::{Accumulator, DEFAULT_TOLERANCE};
///
/// let mut acc = Accumulator::new();
/// acc.begin(3, 1, DEFAULT_TOLERANCE)?;
/// acc.move_to(0.5, 0.0);
/// acc.line_to(2.0, 0.0);
/// acc.line_to(2.0, 1.0);
/// acc.line_to(0.5, 1.0);
/// let mut mask = [0u8; 3];
/// acc.finish(&mut mask)?;
/// assert_eq!(mask, [128, 255, 0]);
/// # Ok::<(), pdfcer_coverage::CoverageError>(())
/// ```
#[derive(Debug, Clone)]
pub struct Accumulator {
    width: usize,
    height: usize,
    /// Row-major differences of signed coverage along x.
    cells: Vec<f32>,
    tolerance: f32,
    start: Point,
    last: Point,
    state: Result<(), CoverageError>,
}

impl Default for Accumulator {
    fn default() -> Self {
        Self::new()
    }
}

impl Accumulator {
    /// An accumulator holding no buffer; [`Self::begin`] sizes it.
    #[must_use]
    pub fn new() -> Self {
        Self {
            width: 0,
            height: 0,
            cells: Vec::new(),
            tolerance: DEFAULT_TOLERANCE,
            start: (0.0, 0.0),
            last: (0.0, 0.0),
            state: Err(CoverageError::NotBegun),
        }
    }

    /// Starts a `width × height` mask, discarding anything accumulated, with
    /// curves flattened to within `tolerance` pixels. The buffer's
    /// allocation is kept when it is already large enough.
    ///
    /// # Errors
    ///
    /// [`CoverageError::EmptyMask`], [`CoverageError::TooLarge`] or
    /// [`CoverageError::BadTolerance`]; the accumulator then refuses
    /// segments and `finish` until a `begin` succeeds.
    pub fn begin(
        &mut self,
        width: usize,
        height: usize,
        tolerance: f32,
    ) -> Result<(), CoverageError> {
        self.state = self.size(width, height, tolerance);
        self.start = (0.0, 0.0);
        self.last = (0.0, 0.0);
        self.state
    }

    #[allow(clippy::cast_precision_loss)] // compared against 2^24, exact there
    fn size(&mut self, width: usize, height: usize, tolerance: f32) -> Result<(), CoverageError> {
        if width == 0 || height == 0 {
            return Err(CoverageError::EmptyMask);
        }
        if !(tolerance.is_finite() && tolerance > 0.0) {
            return Err(CoverageError::BadTolerance);
        }
        let fits = |side: usize| side as f32 <= COORDINATE_LIMIT;
        let len = width
            .checked_mul(height)
            .filter(|_| fits(width) && fits(height))
            .ok_or(CoverageError::TooLarge)?;
        self.cells.clear();
        self.cells
            .try_reserve(len)
            .map_err(|_| CoverageError::TooLarge)?;
        self.cells.resize(len, 0.0);
        (self.width, self.height, self.tolerance) = (width, height, tolerance);
        Ok(())
    }

    /// The mask width given to the last successful [`Self::begin`].
    #[must_use]
    pub fn width(&self) -> usize {
        self.width
    }

    /// The mask height given to the last successful [`Self::begin`].
    #[must_use]
    pub fn height(&self) -> usize {
        self.height
    }

    /// Closes the open contour and starts a new one at `(x, y)`.
    pub fn move_to(&mut self, x: f32, y: f32) {
        self.close();
        if let Some(p) = self.point(x, y) {
            (self.start, self.last) = (p, p);
        }
    }

    /// A straight edge from the current point to `(x, y)`. Without a
    /// preceding `move_to` the contour starts at the origin.
    pub fn line_to(&mut self, x: f32, y: f32) {
        if let Some(p) = self.point(x, y) {
            self.edge(self.last, p);
            self.last = p;
        }
    }

    /// A quadratic Bézier from the current point through control point
    /// `(cx, cy)` to `(x, y)`.
    pub fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let (Some(c), Some(p)) = (self.point(cx, cy), self.point(x, y)) else {
            return;
        };
        let a = self.last;
        // Chord error of a quadratic over a parameter step h is |B''|·h²/8
        // and B'' = 2·(a − 2c + p).
        let bend = length((a.0 - 2.0 * c.0 + p.0, a.1 - 2.0 * c.1 + p.1));
        let n = chords(bend / (4.0 * self.tolerance));
        self.chords(n, p, |t| {
            let u = 1.0 - t;
            let at = |a: f32, c: f32, p: f32| u * u * a + 2.0 * u * t * c + t * t * p;
            (at(a.0, c.0, p.0), at(a.1, c.1, p.1))
        });
    }

    /// A cubic Bézier from the current point through control points
    /// `(c1x, c1y)` and `(c2x, c2y)` to `(x, y)`.
    pub fn cubic_to(&mut self, c1x: f32, c1y: f32, c2x: f32, c2y: f32, x: f32, y: f32) {
        let (Some(c1), Some(c2), Some(p)) =
            (self.point(c1x, c1y), self.point(c2x, c2y), self.point(x, y))
        else {
            return;
        };
        let a = self.last;
        // |B''| ≤ 6·max(|a − 2c1 + c2|, |c1 − 2c2 + p|); chord error is
        // |B''|·h²/8.
        let bend = length((a.0 - 2.0 * c1.0 + c2.0, a.1 - 2.0 * c1.1 + c2.1))
            .max(length((c1.0 - 2.0 * c2.0 + p.0, c1.1 - 2.0 * c2.1 + p.1)));
        let n = chords(0.75 * bend / self.tolerance);
        self.chords(n, p, |t| {
            let u = 1.0 - t;
            let (w0, w1, w2, w3) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            (
                w0 * a.0 + w1 * c1.0 + w2 * c2.0 + w3 * p.0,
                w0 * a.1 + w1 * c1.1 + w2 * c2.1 + w3 * p.1,
            )
        });
    }

    /// Adds `n` chords from the current point along `curve` (parameter in
    /// `(0, 1)`), the last ending exactly at `end`.
    #[allow(clippy::cast_precision_loss)] // n is at most MAX_CHORDS
    fn chords(&mut self, n: u16, end: Point, curve: impl Fn(f32) -> Point) {
        let step = 1.0 / f32::from(n);
        let mut from = self.last;
        for k in 1..n {
            let to = curve(f32::from(k) * step);
            self.edge(from, to);
            from = to;
        }
        self.edge(from, end);
        self.last = end;
    }

    /// Closes the open contour with a straight edge back to its start.
    pub fn close(&mut self) {
        if self.state.is_ok() && self.last != self.start {
            self.edge(self.last, self.start);
            self.last = self.start;
        }
    }

    /// Closes the open contour and writes the mask, row-major from the top
    /// left, one byte per pixel. The accumulator then needs a new
    /// [`Self::begin`].
    ///
    /// # Errors
    ///
    /// The refusal recorded since `begin` (a coordinate that was
    /// [`CoverageError::NonFinite`] or [`CoverageError::OutOfRange`], or
    /// `begin`'s own error), [`CoverageError::NotBegun`], or
    /// [`CoverageError::OutputSize`] when `out` is not `width · height`
    /// bytes. `out` is untouched on error.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped to [0.5, 255.5]
    pub fn finish(&mut self, out: &mut [u8]) -> Result<(), CoverageError> {
        self.close();
        std::mem::replace(&mut self.state, Err(CoverageError::NotBegun))?;
        if out.len() != self.cells.len() {
            return Err(CoverageError::OutputSize);
        }
        let rows = out
            .chunks_exact_mut(self.width)
            .zip(self.cells.chunks_exact(self.width));
        for (out_row, cells) in rows {
            let mut sum = 0.0f32;
            for (o, c) in out_row.iter_mut().zip(cells) {
                sum += c;
                *o = (sum.abs().min(1.0) * 255.0 + 0.5) as u8;
            }
        }
        Ok(())
    }

    /// `(x, y)` when the accumulator is live and both are in range;
    /// otherwise records the refusal.
    fn point(&mut self, x: f32, y: f32) -> Option<Point> {
        if self.state.is_err() {
            return None;
        }
        if x.abs() <= COORDINATE_LIMIT && y.abs() <= COORDINATE_LIMIT {
            return Some((x, y));
        }
        self.state = Err(if x.is_finite() && y.is_finite() {
            CoverageError::OutOfRange
        } else {
            CoverageError::NonFinite
        });
        None
    }

    #[inline]
    fn edge(&mut self, from: Point, to: Point) {
        edge::accumulate(&mut self.cells, self.width, from, to);
    }
}

fn length(v: Point) -> f32 {
    (v.0 * v.0 + v.1 * v.1).sqrt()
}

/// The chord count whose square is at least `squared`, within
/// `1..=MAX_CHORDS`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped
fn chords(squared: f32) -> u16 {
    squared.sqrt().ceil().clamp(1.0, MAX_CHORDS) as u16
}
