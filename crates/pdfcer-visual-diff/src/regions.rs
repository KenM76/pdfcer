//! Changed-pixel grouping: changed pixels within a merge gap of each other
//! become one tight box, so one moved symbol is one box and not the whole
//! sheet.

use crate::diff::ChangedRegion;
use crate::pixels::PixelView;

/// A cell's changed-pixel bounds `(x0, y0, x1, y1)` and count.
type Cell = Option<(u32, u32, u32, u32, u64)>;

/// One group of changed pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Group {
    /// The group's tight bounding box.
    pub region: ChangedRegion,
    /// Changed pixels in the group.
    pub pixels: u64,
}

/// Group the pixels where `a` and `b` differ by more than `threshold` on any
/// channel. Both are read on a canvas the size of the larger, with white
/// wherever a view does not reach (pages anchored top-left). Pixels within
/// `gap` of each other share a group; groups with fewer than `min_pixels`
/// changed pixels are dropped. Largest group first.
#[must_use]
pub fn changed_groups(
    a: &PixelView<'_>,
    b: &PixelView<'_>,
    threshold: u8,
    gap: u32,
    min_pixels: u64,
) -> Vec<Group> {
    let (w, h) = (a.width().max(b.width()), a.height().max(b.height()));
    let c = gap.max(1);
    let (cw, ch) = (w.div_ceil(c) as usize, h.div_ceil(c) as usize);
    let mut cells: Vec<Cell> = vec![None; cw.saturating_mul(ch)];
    for y in 0..h {
        for x in 0..w {
            if delta(a.rgb_or_white(x, y), b.rgb_or_white(x, y)) <= threshold {
                continue;
            }
            let i = (y.checked_div(c).unwrap_or(0) as usize)
                .saturating_mul(cw)
                .saturating_add(x.checked_div(c).unwrap_or(0) as usize);
            if let Some(slot) = cells.get_mut(i) {
                *slot = Some(slot.map_or((x, y, x, y, 1), |(x0, y0, x1, y1, n)| {
                    (
                        x0.min(x),
                        y0.min(y),
                        x1.max(x),
                        y1.max(y),
                        n.saturating_add(1),
                    )
                }));
            }
        }
    }
    let mut seen = vec![false; cells.len()];
    let mut out = Vec::new();
    for start in 0..cells.len() {
        if seen.get(start).copied().unwrap_or(true) || cells.get(start).is_none_or(Option::is_none)
        {
            continue;
        }
        if let Some(g) = flood(&cells, &mut seen, start, cw, ch)
            && g.pixels >= min_pixels
        {
            out.push(g);
        }
    }
    out.sort_by_key(|g| std::cmp::Reverse(g.pixels));
    out
}

/// Union every changed cell 8-connected to `start`.
fn flood(cells: &[Cell], seen: &mut [bool], start: usize, cw: usize, ch: usize) -> Option<Group> {
    let mut stack = vec![start];
    let mut acc: Option<(u32, u32, u32, u32, u64)> = None;
    if let Some(s) = seen.get_mut(start) {
        *s = true;
    }
    while let Some(i) = stack.pop() {
        let Some(Some((x0, y0, x1, y1, n))) = cells.get(i).copied() else {
            continue;
        };
        acc = Some(acc.map_or((x0, y0, x1, y1, n), |(a0, b0, a1, b1, m)| {
            (
                a0.min(x0),
                b0.min(y0),
                a1.max(x1),
                b1.max(y1),
                m.saturating_add(n),
            )
        }));
        let (cx, cy) = (
            i.checked_rem(cw).unwrap_or(0),
            i.checked_div(cw).unwrap_or(0),
        );
        for ny in cy.saturating_sub(1)..=cy.saturating_add(1).min(ch.saturating_sub(1)) {
            for nx in cx.saturating_sub(1)..=cx.saturating_add(1).min(cw.saturating_sub(1)) {
                let j = ny.saturating_mul(cw).saturating_add(nx);
                let changed = cells.get(j).is_some_and(Option::is_some);
                if let Some(s) = seen.get_mut(j)
                    && changed
                    && !*s
                {
                    *s = true;
                    stack.push(j);
                }
            }
        }
    }
    acc.map(|(x0, y0, x1, y1, pixels)| Group {
        region: ChangedRegion {
            x: x0,
            y: y0,
            width: x1.saturating_sub(x0).saturating_add(1),
            height: y1.saturating_sub(y0).saturating_add(1),
        },
        pixels,
    })
}

fn delta(a: [u8; 3], b: [u8; 3]) -> u8 {
    let [r, g, bl] = [0, 1, 2].map(|i| {
        a.get(i)
            .copied()
            .unwrap_or(0)
            .abs_diff(b.get(i).copied().unwrap_or(0))
    });
    r.max(g).max(bl)
}

#[cfg(test)]
#[allow(clippy::indexing_slicing, clippy::arithmetic_side_effects)] // tests build their own buffers
mod tests {
    use super::*;

    /// A white `w` x `h` RGBA sheet with 4x4 black boxes at the given corners.
    fn sheet(w: u32, h: u32, boxes: &[(u32, u32)]) -> Vec<u8> {
        let mut d = vec![255_u8; (w * h * 4) as usize];
        for &(bx, by) in boxes {
            for y in by..by + 4 {
                for x in bx..bx + 4 {
                    let i = ((y * w + x) * 4) as usize;
                    d[i..i + 3].fill(0);
                }
            }
        }
        d
    }

    fn groups(
        (aw, ah, a): (u32, u32, &[u8]),
        (bw, bh, b): (u32, u32, &[u8]),
        gap: u32,
        min: u64,
    ) -> Vec<Group> {
        let (va, vb) = (
            PixelView::rgba8(aw, ah, a).unwrap_or(PixelView::empty()),
            PixelView::rgba8(bw, bh, b).unwrap_or(PixelView::empty()),
        );
        changed_groups(&va, &vb, 8, gap, min)
    }

    #[test]
    fn a_moved_box_is_two_tight_groups_not_the_sheet() {
        let a = sheet(200, 200, &[(10, 10), (100, 100)]);
        let b = sheet(200, 200, &[(10, 10), (160, 20)]);
        let g = groups((200, 200, &a), (200, 200, &b), 6, 1);
        assert_eq!(g.len(), 2, "{g:?}");
        assert!(
            g.iter()
                .all(|g| g.region.width == 4 && g.region.height == 4),
            "{g:?}"
        );
    }

    #[test]
    fn near_neighbours_merge_and_specks_drop() {
        let a = sheet(100, 100, &[]);
        let b = sheet(100, 100, &[(10, 10), (16, 10)]);
        let g = groups((100, 100, &a), (100, 100, &b), 6, 1);
        assert_eq!(g.len(), 1, "{g:?}");
        assert_eq!(g[0].region.width, 10);
        assert!(groups((100, 100, &a), (100, 100, &b), 6, 100).is_empty());
    }

    #[test]
    fn the_smaller_page_reads_white_beyond_its_edge() {
        let a = sheet(50, 50, &[]);
        let b = sheet(60, 50, &[(54, 10)]);
        let g = groups((50, 50, &a), (60, 50, &b), 6, 1);
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].region.x, 54);
    }
}
