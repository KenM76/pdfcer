//! Reused storage for canvas-sized clip masks.
//!
//! A clip mask has to be canvas-sized (tiny-skia paints through it), but a
//! freshly allocated one is zeroed — and on most allocators faulted in page by
//! page — across the whole canvas, for a clip that usually covers a sliver of
//! it. A mask whose last outside holder is gone is handed back here instead,
//! and only the rectangle its previous fill could have written is zeroed, so
//! the reused mask is byte-identical to a new one before it is filled.

use std::sync::Arc;

use tiny_skia::Mask;

/// End-exclusive device rectangle `(x0, y0, x1, y1)` outside which a mask
/// is known to be zero.
pub(crate) type Dirty = (u32, u32, u32, u32);

/// Most masks the pool retains, and the most bytes it retains in total.
const MAX_MASKS: usize = 8;
const MAX_BYTES: usize = 64 << 20;

/// Masks last seen in a graphics state, with what each may hold non-zero.
#[derive(Default)]
pub(crate) struct MaskPool {
    held: Vec<(Arc<Mask>, Dirty)>,
}

impl MaskPool {
    /// An all-zero `width × height` mask: a released pooled one when there
    /// is one, else a new allocation.
    pub(crate) fn take(&mut self, width: u32, height: u32) -> Option<Mask> {
        let free = self.held.iter().position(|(m, _)| {
            Arc::strong_count(m) == 1 && m.width() == width && m.height() == height
        });
        if let Some(i) = free {
            let (arc, dirty) = self.held.swap_remove(i);
            match Arc::try_unwrap(arc) {
                Ok(mut mask) => {
                    clear(&mut mask, dirty);
                    return Some(mask);
                }
                Err(arc) => self.held.push((arc, dirty)),
            }
        }
        Mask::new(width, height)
    }

    /// Remember `mask`, whose non-zero samples all lie inside `dirty`, for
    /// reuse once every other holder has dropped it.
    pub(crate) fn keep(&mut self, mask: &Arc<Mask>, dirty: Dirty) {
        let bytes = mask.data().len();
        let cap = (MAX_BYTES / bytes.max(1)).min(MAX_MASKS);
        if cap == 0 {
            return;
        }
        if self.held.len() >= cap {
            self.held.remove(0);
        }
        self.held.push((Arc::clone(mask), dirty));
    }
}

/// Zero `mask` inside `dirty`.
pub(crate) fn clear(mask: &mut Mask, (x0, y0, x1, y1): Dirty) {
    let w = mask.width() as usize;
    let (x0, x1) = (x0 as usize, (x1 as usize).min(w));
    if x0 >= x1 {
        return;
    }
    for row in mask
        .data_mut()
        .chunks_exact_mut(w)
        .take(y1 as usize)
        .skip(y0 as usize)
    {
        if let Some(span) = row.get_mut(x0..x1) {
            span.fill(0);
        }
    }
}

/// Intersect `mask`, whose non-zero samples all lie inside `dirty`, with
/// `clip`. Outside `dirty` the product is the zero already there.
pub(crate) fn multiply(mask: &mut Mask, clip: &Mask, (x0, y0, x1, y1): Dirty) {
    let (w, clip_w) = (mask.width() as usize, clip.width() as usize);
    let (x0, x1) = (x0 as usize, x1 as usize);
    let rows = mask
        .data_mut()
        .chunks_exact_mut(w)
        .zip(clip.data().chunks_exact(clip_w));
    for (row, clip_row) in rows.take(y1 as usize).skip(y0 as usize) {
        let (Some(span), Some(clip_span)) = (row.get_mut(x0..x1), clip_row.get(x0..x1)) else {
            continue;
        };
        for (n, o) in span.iter_mut().zip(clip_span) {
            #[allow(clippy::cast_possible_truncation)] // at most 255
            let product = ((u16::from(*n) * u16::from(*o)) / 255) as u8;
            *n = product;
        }
    }
}

/// [`crate::profile::note_clip_phases`] from the instants before allocation, before fill
/// and before the multiply; the multiply ends now. No-op when any is `None`.
#[inline]
pub(crate) fn note_phases(
    t0: Option<std::time::Instant>,
    t1: Option<std::time::Instant>,
    t2: Option<std::time::Instant>,
) {
    if let (Some(t0), Some(t1), Some(t2)) = (t0, t1, t2) {
        let t3 = std::time::Instant::now();
        #[allow(clippy::cast_possible_truncation)] // nanoseconds of one clip
        crate::profile::note_clip_phases(
            (t1 - t0).as_nanos() as u64,
            (t2 - t1).as_nanos() as u64,
            (t3 - t2).as_nanos() as u64,
        );
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use crate::device_clip::FitMask;
    use tiny_skia::{FillRule, PathBuilder, Transform};

    /// A deterministic spread of triangles: inside, straddling the edge,
    /// sub-pixel, and off-canvas, with fractional corners.
    fn shapes() -> Vec<tiny_skia::Path> {
        let mut seed = 0x2545_f491_u32;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            (seed % 4000) as f32 / 10.0 - 100.0
        };
        (0..200)
            .map(|_| {
                let mut pb = PathBuilder::new();
                pb.move_to(next(), next());
                pb.line_to(next(), next());
                pb.line_to(next(), next());
                pb.close();
                pb.finish().unwrap()
            })
            .collect()
    }

    /// The pooled path builds every mask byte-identical to a fresh one.
    #[test]
    fn a_reused_mask_matches_a_fresh_one_byte_for_byte() {
        let (w, h) = (211, 173);
        let mut pool = MaskPool::default();
        let mut reused = 0;
        for (i, path) in shapes().iter().enumerate() {
            let aa = i % 3 != 0;
            let ts = Transform::from_row(0.9, 0.1, -0.05, 1.1, 3.25, -2.5);
            let mut fresh = Mask::new(w, h).unwrap();
            fresh.fill_path_fit(path, FillRule::Winding, aa, ts);
            let was_free = pool.held.iter().any(|(m, _)| Arc::strong_count(m) == 1);
            let mut pooled = pool.take(w, h).unwrap();
            reused += usize::from(was_free);
            let dirty = pooled.fill_path_fit(path, FillRule::Winding, aa, ts);
            assert!(fresh.data() == pooled.data(), "shape {i} differs");
            let arc = Arc::new(pooled);
            pool.keep(&arc, dirty);
        }
        assert!(reused > 100, "the pool was exercised ({reused} reuses)");
    }

    /// Multiplying inside the written rectangle equals multiplying everywhere.
    #[test]
    fn a_bounded_multiply_matches_the_whole_canvas() {
        let (w, h) = (211, 173);
        let mut clip = Mask::new(w, h).unwrap();
        for (i, c) in clip.data_mut().iter_mut().enumerate() {
            *c = (i * 7 % 256) as u8;
        }
        for (i, path) in shapes().iter().enumerate() {
            let mut mask = Mask::new(w, h).unwrap();
            let dirty =
                mask.fill_path_fit(path, FillRule::Winding, i % 2 == 0, Transform::identity());
            let whole: Vec<u8> = (mask.data().iter().zip(clip.data()))
                .map(|(&a, &b)| (u16::from(a) * u16::from(b) / 255) as u8)
                .collect();
            multiply(&mut mask, &clip, dirty);
            assert!(mask.data() == whole, "shape {i} differs");
        }
    }

    #[test]
    fn a_mask_still_held_elsewhere_is_never_handed_out() {
        let mut pool = MaskPool::default();
        let mut m = pool.take(8, 8).unwrap();
        m.data_mut().fill(7);
        let arc = Arc::new(m);
        pool.keep(&arc, (0, 0, 8, 8));
        let other = pool.take(8, 8).unwrap();
        assert!(other.data().iter().all(|&v| v == 0));
        assert!(arc.data().iter().all(|&v| v == 7));
    }
}
