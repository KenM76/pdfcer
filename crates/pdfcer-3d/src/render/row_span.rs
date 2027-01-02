//! The pixel columns of one row that a screen triangle's three edges can
//! reach, so a fill tests those centres and not its whole bounding box.

use crate::render::raster::at;
use std::ops::Range;

/// Corner coordinates beyond this many pixels are not trusted: the
/// triangle's rows are scanned whole.
const TRUSTED: f64 = 1_099_511_627_776.0;

/// A triangle whose box is fewer columns wide than this is scanned whole:
/// testing its few centres costs less than bounding them.
const MIN_COLUMNS: u32 = 8;

/// Rounding allowance, in units of `f64::EPSILON`, on an edge value's
/// magnitude bound. The evaluation in [`crate::render::raster::edge`] has
/// two subtractions, two products and one more subtraction, about four
/// half-epsilons of the sum of the two terms' magnitudes; this is eight
/// times that.
const ERR_UNITS: f64 = 32.0;

/// One edge as a bound on a row's columns.
struct Side {
    /// The edge's lower corner in the order [`crate::render::raster::edge`]
    /// evaluates it (x, then y), and its run per unit of y.
    ax: f64,
    ay: f64,
    slope: f64,
    /// Whether the triangle is on the larger-x side of the edge's crossing.
    rising: bool,
    /// The largest `|x - ax|` a tested centre can have, plus one.
    reach: f64,
    /// The allowance for a weight that underflows to zero, in pixels.
    tiny: f64,
}

/// The columns each row of a triangle can cover; built once per triangle.
pub(crate) struct RowSpans {
    /// `None` when every row is whole.
    sides: Option<[Option<Side>; 3]>,
    x0: u32,
    x1: u32,
}

impl RowSpans {
    /// The spans of the triangle with screen corners `t` (x, y, anything)
    /// and twice signed area `area`, within columns `x0..=x1`. Each edge
    /// bounds a row from the side the triangle lies on; the bound is
    /// widened by the rounding of the edge evaluation and one pixel, so a
    /// centre the fill's own test accepts is never outside it. A corner
    /// that is not finite, or beyond [`TRUSTED`], or a box under
    /// [`MIN_COLUMNS`] wide, leaves every row whole.
    #[inline]
    pub(crate) fn new(t: &[[f64; 3]; 3], area: f64, x0: u32, x1: u32) -> Self {
        let sides = if x1.saturating_sub(x0) < MIN_COLUMNS - 1 {
            None
        } else {
            Side::all(t, area, (x0, x1))
        };
        Self { sides, x0, x1 }
    }

    /// The columns of row `y` whose centres can lie inside every edge:
    /// empty when none can. Half-open: an inclusive range's end flag slows
    /// a fill of pixel-sized triangles.
    #[inline]
    pub(crate) fn columns(&self, y: u32) -> Range<u32> {
        match &self.sides {
            Some(sides) => self.bounded(sides, y),
            None => self.x0..self.x1.saturating_add(1),
        }
    }

    fn bounded(&self, sides: &[Option<Side>; 3], y: u32) -> Range<u32> {
        let py = f64::from(y) + 0.5;
        let (mut lo, mut hi) = (f64::from(self.x0), f64::from(self.x1));
        for s in sides.iter().flatten() {
            let run = s.slope * (py - s.ay);
            let x = s.ax + run;
            let m = 1.0
                + ERR_UNITS * f64::EPSILON * (run.abs() + s.reach)
                + 1e-12 * (x.abs() + s.ax.abs())
                + s.tiny;
            if !(x.is_finite() && m.is_finite()) {
                continue;
            }
            // A centre is at column + 0.5; round outward.
            if s.rising {
                lo = lo.max((x - m - 0.5).floor());
            } else {
                hi = hi.min((x + m - 0.5).ceil());
            }
        }
        if lo > hi {
            return 0..0;
        }
        lo as u32..(hi as u32).saturating_add(1)
    }
}

impl Side {
    /// The three edges' bounds, or `None` when a corner or the area cannot
    /// be trusted.
    fn all(t: &[[f64; 3]; 3], area: f64, columns: (u32, u32)) -> Option<[Option<Self>; 3]> {
        let trusted = area.is_finite()
            && area != 0.0
            && t.iter()
                .all(|c| [at(*c, 0), at(*c, 1)].iter().all(|v| v.abs() <= TRUSTED));
        let [a, b, c] = *t;
        trusted.then(|| [(b, c), (c, a), (a, b)].map(|(p, q)| Self::of(p, q, area, columns)))
    }

    /// Edge `p` to `q`, or `None` when it is level (its value does not
    /// depend on x, so it bounds no row).
    fn of(p: [f64; 3], q: [f64; 3], area: f64, (x0, x1): (u32, u32)) -> Option<Self> {
        // The canonical order `edge` evaluates in; reversed it is negated.
        let (lo, hi, flip) = if (at(p, 0), at(p, 1)) > (at(q, 0), at(q, 1)) {
            (q, p, -1.0)
        } else {
            (p, q, 1.0)
        };
        let (dx, dy) = (at(hi, 0) - at(lo, 0), at(hi, 1) - at(lo, 1));
        if dy == 0.0 {
            return None;
        }
        let ax = at(lo, 0);
        Some(Self {
            ax,
            ay: at(lo, 1),
            slope: dx / dy,
            // w = flip * e / area, e falling in x where dy > 0.
            rising: flip * area.signum() * dy < 0.0,
            reach: (f64::from(x0) - ax).abs().max((f64::from(x1) - ax).abs()) + 1.0,
            tiny: (area.abs() * 1e-300 + 1e-300) / dy.abs(),
        })
    }
}
