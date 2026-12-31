//! Tiling-pattern cells already rendered during one render, so a pattern
//! reached twice under the same cell plan runs its content once
//! (ARCHITECTURE.md §10.1).
//!
//! Patterns whose cells each paint two patterns of the next level are `2^n`
//! cell renders without this; with it, `2n`. Below a device pixel every
//! level's plan is the same, so deep nesting collapses onto a few entries.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use pdfcer_model::object::ObjId;
use tiny_skia::Pixmap;

use crate::gstate::Rgb;
use crate::tiling::CellPlan;

/// Cell bytes the memo holds before it stops taking entries.
pub(crate) const MAX_MEMO_BYTES: usize = 64 << 20;

/// What a folded cell depends on: the pattern stream, the resources it
/// falls back to (by address; null when it has its own), the raster plan,
/// the starting colour of an uncoloured pattern and whether the blending
/// space is subtractive.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct TileKey {
    pattern: ObjId,
    resources: usize,
    ctm: [u32; 6],
    rasters: [u32; 6],
    colour: Option<[u32; 3]>,
    subtractive: bool,
}

impl TileKey {
    /// The key for one cell; transforms and colours compare bit for bit.
    pub(crate) fn new(
        pattern: ObjId,
        resources: *const (),
        plan: &CellPlan,
        colour: Option<Rgb>,
        subtractive: bool,
    ) -> Self {
        // The content runs at the fine plan's transform when there is one.
        let t = plan.fine.as_deref().map_or(plan.bbox_ctm, |f| f.bbox_ctm);
        Self {
            pattern,
            resources: resources as usize,
            ctm: [t.sx, t.kx, t.ky, t.sy, t.tx, t.ty].map(f32::to_bits),
            rasters: [
                plan.cell.0,
                plan.cell.1,
                plan.bbox_px.0,
                plan.bbox_px.1,
                plan.copies.0,
                plan.copies.1,
            ],
            colour: colour.map(|c| [c.r, c.g, c.b].map(f32::to_bits)),
            subtractive,
        }
    }
}

/// The cells rendered so far in one render, up to [`MAX_MEMO_BYTES`].
#[derive(Debug, Default)]
pub(crate) struct TileMemo {
    cells: RefCell<HashMap<TileKey, Pixmap>>,
    bytes: Cell<usize>,
}

impl TileMemo {
    /// A copy of the cell rendered for `key`, if one was kept.
    pub(crate) fn get(&self, key: &TileKey) -> Option<Pixmap> {
        self.cells.borrow().get(key).cloned()
    }

    /// Keep `cell` unless the memo is full.
    pub(crate) fn insert(&self, key: TileKey, cell: &Pixmap) {
        let bytes = self.bytes.get().saturating_add(cell.data().len());
        if bytes > MAX_MEMO_BYTES {
            return;
        }
        self.bytes.set(bytes);
        self.cells.borrow_mut().insert(key, cell.clone());
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::tiling::{PaintType, TilingPattern, plan};
    use tiny_skia::Transform;

    fn key(n: u32) -> TileKey {
        let pattern = TilingPattern {
            paint_type: PaintType::Coloured,
            bbox: [0.0, 0.0, 4.0, 4.0],
            step: (4.0, 4.0),
            matrix: Transform::identity(),
        };
        let p = plan(&pattern, Transform::identity()).unwrap();
        TileKey::new(ObjId::new(n, 0), std::ptr::null(), &p, None, false)
    }

    #[test]
    fn a_stored_cell_is_returned_for_its_key_only() {
        let memo = TileMemo::default();
        memo.insert(key(1), &Pixmap::new(4, 4).unwrap());
        assert_eq!(memo.get(&key(1)).map(|c| c.width()), Some(4));
        assert!(memo.get(&key(2)).is_none());
    }

    #[test]
    fn the_memo_stops_taking_cells_when_full() {
        let memo = TileMemo::default();
        memo.bytes.set(MAX_MEMO_BYTES - 8);
        memo.insert(key(1), &Pixmap::new(4, 4).unwrap());
        assert!(memo.get(&key(1)).is_none());
    }
}
