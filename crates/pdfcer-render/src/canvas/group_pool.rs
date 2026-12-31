//! Spare transparency-group buffers, so a page drawing many groups reuses
//! one page-sized buffer instead of faulting in a fresh one per group.

use std::cell::RefCell;

use tiny_skia::{IntRect, Pixmap};

use super::composite::painted_extent;

/// Buffers kept per thread, and the bytes they may hold in all.
const MAX_SPARE: usize = 4;
const MAX_SPARE_BYTES: usize = 128 << 20;

thread_local! {
    /// Every buffer here is transparent throughout.
    static SPARE: RefCell<Vec<Pixmap>> = const { RefCell::new(Vec::new()) };
}

/// A transparent `w` × `h` buffer, reused when one is spare.
pub(super) fn take(w: u32, h: u32) -> Option<Pixmap> {
    let spare = SPARE.with(|s| {
        let mut s = s.borrow_mut();
        let i = s.iter().position(|p| p.width() == w && p.height() == h)?;
        Some(s.swap_remove(i))
    });
    spare.or_else(|| Pixmap::new(w, h))
}

/// A finished group buffer and the rectangle holding all its ink.
pub(super) struct Inked {
    pub(super) pixmap: Pixmap,
    /// `None` when nothing was painted.
    pub(super) extent: Option<IntRect>,
}

impl Inked {
    /// Measure `pixmap`'s ink over the whole buffer.
    pub(super) fn new(pixmap: Pixmap) -> Self {
        let extent = painted_extent(&pixmap, None);
        Self { pixmap, extent }
    }

    /// Clear the ink and keep the buffer for the next [`take`].
    pub(super) fn recycle(self) {
        let Self { mut pixmap, extent } = self;
        if let Some(r) = extent {
            let at = |v: i32| usize::try_from(v).unwrap_or(0);
            let stride = pixmap.width() as usize * 4;
            let (x0, x1) = (at(r.left()) * 4, at(r.right()) * 4);
            let data = pixmap.data_mut();
            for y in at(r.top())..at(r.bottom()) {
                if let Some(span) = data.get_mut(y * stride + x0..y * stride + x1) {
                    span.fill(0);
                }
            }
        }
        SPARE.with(|s| {
            let mut s = s.borrow_mut();
            let held: usize = s.iter().map(|p| p.data().len()).sum();
            if s.len() < MAX_SPARE && held + pixmap.data().len() <= MAX_SPARE_BYTES {
                s.push(pixmap);
            }
        });
    }
}
