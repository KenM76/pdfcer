//! Over-limit pixels grouped into regions: 8-connected components of
//! eighth-inch cells, each bounded by its exact over-limit pixels.

use pdfcer_model::page_tree::{Page, Rect};
use pdfcer_preflight::{TacMeasurement, TacRegion, TacRequest};

use super::TacPlane;

/// Per-cell tallies of over-limit pixels.
#[derive(Debug, Clone, Copy, Default)]
struct Cell {
    over: u64,
    max: u16,
    bounds: Option<[u32; 4]>,
}

impl Cell {
    fn add(&mut self, x: u32, y: u32, t: u16) {
        self.over = self.over.saturating_add(1);
        self.max = self.max.max(t);
        self.bounds = Some(match self.bounds {
            Some([x0, y0, x1, y1]) => [x0.min(x), y0.min(y), x1.max(x), y1.max(y)],
            None => [x, y, x, y],
        });
    }

    fn merge(&mut self, other: &Self) {
        self.over = self.over.saturating_add(other.over);
        self.max = self.max.max(other.max);
        self.bounds = match (self.bounds, other.bounds) {
            (Some([a, b, c, d]), Some([e, f, g, h])) => {
                Some([a.min(e), b.min(f), c.max(g), d.max(h)])
            }
            (a, b) => a.or(b),
        };
    }
}

/// `plane` measured against `request`; `s` is device pixels per default
/// user-space unit (scale × `UserUnit`).
pub(super) fn measure(
    plane: &TacPlane<'_>,
    page: &Page,
    s: f64,
    request: &TacRequest,
) -> TacMeasurement {
    let limit = request.limit_percent * 10.0;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // ppi ≤ 600
    let side = ((request.ppi / 8.0).round() as u32).max(1);
    let (cw, ch) = (plane.width.div_ceil(side), plane.height.div_ceil(side));
    // At most one cell per pixel, so the data bounds the allocation.
    let mut cells = vec![Cell::default(); (cw as usize).saturating_mul(ch as usize)];
    let mut over = 0_u64;
    for (i, &t) in plane.tenths.iter().enumerate() {
        if f64::from(t) <= limit {
            continue;
        }
        over = over.saturating_add(1);
        let (x, y) = pixel_xy(i, plane.width);
        let at = div(y, side).saturating_mul(cw).saturating_add(div(x, side));
        if let Some(cell) = cells.get_mut(at as usize) {
            cell.add(x, y, t);
        }
    }
    let mut found = components(&cells, cw, ch);
    found.sort_by_key(|c| std::cmp::Reverse(c.over));
    let regions = fold(found, request.max_regions.max(1))
        .into_iter()
        .filter_map(|(cell, merged)| {
            let rect = to_page(page, s, cell.bounds?);
            Some(TacRegion::new(rect, percent(cell.max), cell.over).with_merged(merged))
        })
        .collect();
    let mut m = TacMeasurement::default();
    m.max_percent = percent(plane.max_tenths());
    m.pixels = u64::from(plane.width).saturating_mul(u64::from(plane.height));
    m.over_pixels = over;
    m.regions = regions;
    m
}

/// `a / b`, zero when `b` is.
fn div(a: u32, b: u32) -> u32 {
    a.checked_div(b).unwrap_or(0)
}

/// Pixel index `i` of a plane `width` across as `(x, y)`.
fn pixel_xy(i: usize, width: u32) -> (u32, u32) {
    let w = width as usize;
    let to_u32 = |v: usize| u32::try_from(v).unwrap_or(u32::MAX);
    (
        to_u32(i.checked_rem(w).unwrap_or(0)),
        to_u32(i.checked_div(w).unwrap_or(0)),
    )
}

fn percent(tenths: u16) -> f64 {
    f64::from(tenths) / 10.0
}

/// The 8-connected components of cells holding over-limit pixels.
fn components(cells: &[Cell], cw: u32, ch: u32) -> Vec<Cell> {
    let mut seen = vec![false; cells.len()];
    // Marks `i` seen and says whether it starts or joins a component.
    let mut claim = |i: usize| {
        let inked = cells.get(i).is_some_and(|c| c.over > 0);
        match seen.get_mut(i) {
            Some(s) if inked && !*s => {
                *s = true;
                true
            }
            _ => false,
        }
    };
    let mut out = Vec::new();
    let mut stack = Vec::new();
    for start in 0..cells.len() {
        if !claim(start) {
            continue;
        }
        stack.push(start);
        let mut total = Cell::default();
        while let Some(i) = stack.pop() {
            if let Some(c) = cells.get(i) {
                total.merge(c);
            }
            let (x, y) = pixel_xy(i, cw);
            for (nx, ny) in neighbours(x, y, cw, ch) {
                let j = (ny as usize)
                    .saturating_mul(cw as usize)
                    .saturating_add(nx as usize);
                if claim(j) {
                    stack.push(j);
                }
            }
        }
        out.push(total);
    }
    out
}

fn neighbours(x: u32, y: u32, cw: u32, ch: u32) -> impl Iterator<Item = (u32, u32)> {
    let xs = x.saturating_sub(1)..=x.saturating_add(1).min(cw.saturating_sub(1));
    xs.flat_map(move |nx| {
        (y.saturating_sub(1)..=y.saturating_add(1).min(ch.saturating_sub(1)))
            .map(move |ny| (nx, ny))
    })
    .filter(move |&p| p != (x, y))
}

/// At most `max` regions: the largest `max - 1` kept, the rest bounded
/// together in one, each with how many areas it stands for.
fn fold(found: Vec<Cell>, max: usize) -> Vec<(Cell, usize)> {
    if found.len() <= max {
        return found.into_iter().map(|c| (c, 1)).collect();
    }
    let kept = max.saturating_sub(1);
    let mut out: Vec<(Cell, usize)> = found.iter().take(kept).map(|&c| (c, 1)).collect();
    let mut rest = Cell::default();
    for c in found.iter().skip(kept) {
        rest.merge(c);
    }
    out.push((rest, found.len().saturating_sub(kept)));
    out
}

/// Pixel bounds `[x0, y0, x1, y1]` (inclusive) as a page-space rectangle:
/// the inverse of the render's crop-box and `/Rotate` mapping.
fn to_page(page: &Page, s: f64, [x0, y0, x1, y1]: [u32; 4]) -> Rect {
    let c = page.crop_box;
    let at = |px: u32, py: u32| {
        let (u, v) = (f64::from(px) / s, f64::from(py) / s);
        match page.rotate {
            90 => (c.llx + v, c.lly + u),
            180 => (c.urx - u, c.lly + v),
            270 => (c.urx - v, c.ury - u),
            _ => (c.llx + u, c.ury - v),
        }
    };
    let (ax, ay) = at(x0, y0);
    let (bx, by) = at(x1.saturating_add(1), y1.saturating_add(1));
    Rect::from_corners(ax, ay, bx, by)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::indexing_slicing)]
    use super::*;

    fn cell(over: u64, b: [u32; 4]) -> Cell {
        Cell {
            over,
            max: 4000,
            bounds: Some(b),
        }
    }

    #[test]
    fn folding_keeps_the_largest_and_bounds_the_rest() {
        let found = vec![
            cell(9, [0, 0, 2, 2]),
            cell(4, [10, 10, 11, 11]),
            cell(1, [20, 0, 20, 0]),
        ];
        let out = fold(found, 2);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].1, 1);
        assert_eq!(out[1].1, 2, "two areas folded into one");
        assert_eq!(out[1].0.over, 5);
        assert_eq!(out[1].0.bounds, Some([10, 0, 20, 11]));
    }

    #[test]
    fn diagonal_cells_join_and_separate_cells_do_not() {
        let mut cells = vec![Cell::default(); 9];
        cells[0] = cell(1, [0, 0, 0, 0]);
        cells[4] = cell(1, [1, 1, 1, 1]);
        cells[2] = Cell::default();
        let joined = components(&cells, 3, 3);
        assert_eq!(joined.len(), 1, "8-connected");
        cells[4] = Cell::default();
        cells[8] = cell(1, [2, 2, 2, 2]);
        assert_eq!(components(&cells, 3, 3).len(), 2);
    }
}
