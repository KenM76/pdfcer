//! One straight edge's signed area, deposited as differences along x.
//!
//! The fast cases (an edge inside one row, a piece inside one pixel) are
//! inlined into the caller; the general cases are kept out of line so the
//! common path saves no registers.

type Point = (f32, f32);

/// The smaller of two numbers, and `b` when `a` is NaN: one instruction,
/// where `f32::min` costs five.
#[inline]
fn lower(a: f32, b: f32) -> f32 {
    if a < b { a } else { b }
}

/// The larger of two numbers, and `b` when `a` is NaN.
#[inline]
fn upper(a: f32, b: f32) -> f32 {
    if a > b { a } else { b }
}

/// Row `index` of a buffer `width` cells wide, when it has one.
#[inline]
fn row_of(cells: &mut [f32], width: usize, index: u32) -> Option<&mut [f32]> {
    let start = usize::try_from(index).ok()?.checked_mul(width)?;
    cells.get_mut(start..start.checked_add(width)?)
}

/// Adds the edge `from` to `to` to `cells`, rows of `width` difference
/// cells.
///
/// Within each row the edge crosses, every pixel gains the signed area
/// between the edge and the pixel's right side: height crossed, positive
/// going down, times the mean width to the right. Rows outside the buffer
/// are dropped, area left of column 0 lands in column 0, and area right of
/// the last column is dropped.
///
/// The coordinates are finite and within `COORDINATE_LIMIT`.
#[inline]
// a row index is below 2^24, exact both ways
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
pub(crate) fn accumulate(cells: &mut [f32], width: usize, from: Point, to: Point) {
    let (dir, (x0, y0), (x1, y1)) = if from.1 <= to.1 {
        (1.0f32, from, to)
    } else {
        (-1.0, to, from)
    };
    let top = upper(y0, 0.0);
    if top >= y1 {
        return;
    }
    let first = top as u32;
    // Most chords of a flattened curve stay inside one row, where the ends
    // are the crossing points and no slope is needed.
    if y0 >= 0.0 && y1 <= first as f32 + 1.0 {
        if let Some(row) = row_of(cells, width, first) {
            deposit(row, lower(x0, x1), upper(x0, x1), dir * (y1 - y0));
        }
        return;
    }
    rows(cells, width, dir, (x0, y0), (x1, y1));
}

/// [`accumulate`] for an edge that crosses a row boundary or starts above
/// the buffer; the first point is the upper one.
#[inline(never)]
// a row index is below 2^24, exact both ways
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
fn rows(cells: &mut [f32], width: usize, dir: f32, (x0, y0): Point, (x1, y1): Point) {
    let top = upper(y0, 0.0);
    let slope = (x1 - x0) / (y1 - y0);
    let (lo, hi) = (lower(x0, x1), upper(x0, x1));
    // A NaN from an overflowing slope becomes `lo`.
    let x_at = |y: f32| lower(upper(x0 + (y - y0) * slope, lo), hi);
    let (mut index, mut ya, mut xa) = (top as u32, top, x_at(top));
    while let Some(row) = row_of(cells, width, index) {
        let row_bottom = index as f32 + 1.0;
        let yb = lower(y1, row_bottom);
        let xb = x_at(yb);
        deposit(row, lower(xa, xb), upper(xa, xb), dir * (yb - ya));
        if row_bottom >= y1 {
            break;
        }
        (index, ya, xa) = (index.saturating_add(1), yb, xb);
    }
}

/// Adds to one row a piece of signed height `d` whose x runs linearly over
/// `left..=right`.
#[inline]
// a column index is below 2^24, exact both ways
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
fn deposit(row: &mut [f32], left: f32, right: f32, d: f32) {
    let first = left as u32;
    let base = first as f32;
    if left >= 0.0 && right <= base + 1.0 {
        // The piece stays in one pixel: a trapezoid of mean offset `m`.
        let m = (left + right) * 0.5 - base;
        let first = first as usize;
        if let Some(cell) = row.get_mut(first) {
            *cell += d * (1.0 - m);
        }
        if let Some(cell) = row.get_mut(first.saturating_add(1)) {
            *cell += d * m;
        }
        return;
    }
    spread(row, left, right, d);
}

/// [`deposit`] for a piece that crosses a pixel boundary or starts left of
/// the row.
#[inline(never)]
// cell indices are clamped to the row
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
fn spread(row: &mut [f32], left: f32, right: f32, d: f32) {
    let width = row.len();
    if left >= width as f32 {
        return;
    }
    let mut add = |i: usize, v: f32| {
        if let Some(cell) = row.get_mut(i) {
            *cell += v;
        }
    };
    if right <= 0.0 {
        add(0, d);
        return;
    }
    let first = upper(left, 0.0) as usize;
    // The integral of the height crossed left of `x`: zero up to `left`, a
    // parabola up to `right`, then a line of slope `d`.
    let half_rate = 0.5 * d / (right - left);
    let integral = |x: f32| {
        if x <= left {
            0.0
        } else if x >= right {
            d * ((right - left) * 0.5 + (x - right))
        } else {
            (x - left) * (x - left) * half_rate
        }
    };
    let last = (right as usize).min(width.saturating_sub(1));
    let (mut before, mut gained) = (integral(first as f32), 0.0f32);
    for i in first..=last {
        let after = integral(i.saturating_add(1) as f32);
        let here = after - before;
        add(i, here - gained);
        (before, gained) = (after, here);
    }
    add(last.saturating_add(1), d - gained);
}
