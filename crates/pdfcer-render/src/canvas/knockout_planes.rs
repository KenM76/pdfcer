//! The part of a knockout group its elements reached, and the page-sized
//! planes reused from one group to the next.
//!
//! A text object is a knockout group (ISO 32000-1 §9.3.8) and there may be
//! thousands on a page, so a group must cost what it marks rather than what
//! the page holds.

use std::cell::RefCell;

use tiny_skia::{Mask, Pixmap, PremultipliedColorU8};

use super::knockout::KnockoutTarget;
use super::{LayerPaint, clear_region, layer_blend, mask_pixel};

/// Device pixels `(x0, y0, x1, y1)`, right and bottom exclusive.
pub(super) type Region = (u32, u32, u32, u32);

/// A knockout group's working storage.
pub(super) struct Planes {
    /// Any content; a group reads only what it copied in.
    accum: Pixmap,
    /// Any content; each element clears what it reads.
    scratch: Pixmap,
    /// Zero throughout.
    group_alpha: Vec<f32>,
}

thread_local! {
    static SPARE: RefCell<Option<Planes>> = const { RefCell::new(None) };
}

/// Free the spare planes. Called when a page is finished, so an idle thread
/// does not hold three page-sized buffers.
pub(crate) fn release_spare() {
    SPARE.with_borrow_mut(|s| *s = None);
}

fn take_planes(w: u32, h: u32) -> Option<Planes> {
    let spare = SPARE.with_borrow_mut(Option::take);
    if let Some(p) = spare.filter(|p| p.accum.width() == w && p.accum.height() == h) {
        return Some(p);
    }
    Some(Planes {
        accum: Pixmap::new(w, h)?,
        scratch: Pixmap::new(w, h)?,
        group_alpha: vec![0.0; w as usize * h as usize],
    })
}

/// Row `y` of `region` as an index range into a `width`-wide plane.
fn row(y: u32, x0: u32, x1: u32, width: u32) -> std::ops::Range<usize> {
    let start = y as usize * width as usize;
    start + x0 as usize..start + x1.max(x0) as usize
}

impl KnockoutTarget {
    /// The state for a knockout group over `initial`, its initial backdrop.
    ///
    /// Hands `initial` back if a page-sized buffer cannot be allocated, so a
    /// caller that lent its own page gets it back and can fall back.
    pub(crate) fn new(initial: Pixmap) -> Result<Self, Pixmap> {
        match take_planes(initial.width(), initial.height()) {
            Some(Planes {
                accum,
                scratch,
                group_alpha,
            }) => Ok(Self {
                initial,
                accum,
                group_alpha,
                scratch,
                approximated: 0,
                touched: None,
            }),
            None => Err(initial),
        }
    }

    /// The whole target.
    pub(super) fn whole(&self) -> Region {
        (0, 0, self.accum.width(), self.accum.height())
    }

    /// Make `accum` valid over `region`, before anything there is read or
    /// written. Outside every region named so far `accum` holds no meaning,
    /// and the group has marked nothing.
    pub(super) fn touch(&mut self, (x0, y0, x1, y1): Region) {
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let old = self.touched;
        let (nx0, ny0, nx1, ny1) = old.map_or((x0, y0, x1, y1), |(a, b, c, d)| {
            (a.min(x0), b.min(y0), c.max(x1), d.max(y1))
        });
        let grown = (nx0, ny0, nx1, ny1);
        if old == Some(grown) {
            return;
        }
        let width = self.accum.width();
        let from = self.initial.pixels();
        let to = self.accum.pixels_mut();
        let mut copy = |y, a, b| {
            let span = row(y, a, b, width);
            if let (Some(d), Some(s)) = (to.get_mut(span.clone()), from.get(span)) {
                d.copy_from_slice(s);
            }
        };
        for y in ny0..ny1 {
            match old {
                Some((ox0, oy0, ox1, oy1)) if (oy0..oy1).contains(&y) => {
                    copy(y, nx0, ox0);
                    copy(y, ox1, nx1);
                }
                _ => copy(y, nx0, nx1),
            }
        }
        self.touched = Some(grown);
    }

    /// Composite this group's result onto its parent, by §11.4.4's element
    /// formula. `initial` is the group's initial backdrop, or `None` when
    /// that is `dest` itself, unpainted since group entry.
    pub(super) fn finish(
        &self,
        dest: &mut Pixmap,
        initial: Option<&Pixmap>,
        paint: LayerPaint,
        mask: Option<&Mask>,
    ) {
        use crate::compositor::{Pixel, composite_element};
        let Some((x0, y0, x1, y1)) = self.touched else {
            return;
        };
        let blend = layer_blend(paint);
        let opacity = paint.opacity.clamp(0.0, 1.0);
        let width = self.accum.width();
        let dest = dest.pixels_mut();
        for idx in (y0..y1).flat_map(|y| row(y, x0, x1, width)) {
            let Some(dst) = dest.get_mut(idx) else {
                continue;
            };
            let start = match initial {
                Some(p) => p.pixels().get(idx).copied(),
                None => Some(*dst),
            };
            let Some(mut px) = start.and_then(|s| self.result_at(idx, s)) else {
                continue;
            };
            if let Some(&m) = mask.and_then(|m| m.data().get(idx)) {
                px = mask_pixel(px, m);
            }
            let g = Pixel::from_premultiplied(px);
            if g.a <= 0.0 {
                continue;
            }
            let source = Pixel {
                c: g.c,
                a: g.a * opacity,
            };
            let backdrop = Pixel::from_premultiplied(*dst);
            if let Some(px) = composite_element(backdrop, source, blend).to_premultiplied() {
                *dst = px;
            }
        }
    }

    /// The group's **result** as a plain pixmap: colour after §11.4.4's
    /// backdrop removal, alpha `α_gn`.
    pub(super) fn result_pixmap(&self, initial: &Pixmap) -> Option<Pixmap> {
        let (w, h) = (self.accum.width(), self.accum.height());
        let mut out = Pixmap::new(w, h)?;
        let Some((x0, y0, x1, y1)) = self.touched else {
            return Some(out);
        };
        let (from, to) = (initial.pixels(), out.pixels_mut());
        for idx in (y0..y1).flat_map(|y| row(y, x0, x1, w)) {
            if let (Some(&start), Some(slot)) = (from.get(idx), to.get_mut(idx))
                && let Some(px) = self.result_at(idx, start)
            {
                *slot = px;
            }
        }
        Some(out)
    }

    /// The group's result at one pixel whose initial backdrop is `initial`,
    /// or `None` where it marked nothing.
    ///
    /// Backdrop removal (§11.4.4) divides by `α_gn`, which is why
    /// `group_alpha` is a plane of its own and not the accumulator's alpha.
    /// For an isolated group `α_0 = 0` makes the removal the identity.
    fn result_at(&self, idx: usize, initial: PremultipliedColorU8) -> Option<PremultipliedColorU8> {
        use crate::compositor::{Pixel, remove_backdrop};
        let mut agn = *self.group_alpha.get(idx)?;
        if agn <= 0.0 && self.approximated == 0 {
            return None;
        }
        let over = *self.accum.pixels().get(idx)?;
        if agn <= 0.0 && over != initial {
            agn = direct_write_alpha(initial.alpha(), over.alpha());
        }
        if agn <= 0.0 {
            return None;
        }
        let initial = Pixel::from_premultiplied(initial);
        let c = remove_backdrop(Pixel::from_premultiplied(over), initial, agn);
        (Pixel { c, a: agn }).to_premultiplied()
    }

    /// Keep the planes for the thread's next knockout group.
    pub(super) fn recycle(mut self) {
        if let Some((x0, y0, x1, y1)) = self.touched {
            for y in y0..y1 {
                let span = row(y, x0, x1, self.accum.width());
                if let Some(a) = self.group_alpha.get_mut(span) {
                    a.fill(0.0);
                }
            }
        }
        let planes = Planes {
            accum: self.accum,
            scratch: self.scratch,
            group_alpha: self.group_alpha,
        };
        SPARE.with_borrow_mut(|s| *s = Some(planes));
    }

    /// Clear the scratch over `region`, all an element will read of it.
    pub(super) fn clear_scratch(&mut self, region: Region) {
        clear_region(&mut self.scratch, region);
    }
}

/// The group alpha `α_g` for a pixel only a destination-reading paint
/// (`Canvas::pixmap_mut`) changed, which therefore has no `α_g` of its own.
///
/// It is the value whose union with the initial alpha `α_0` gives the pixel's
/// accumulated alpha `α_n` (ISO 32000-2 §11.4.4, `α = Union(α_0, α_g)`). Over an opaque backdrop
/// any `α_g > 0` composites back to the accumulated colour, and `1` needs no
/// clamping in the backdrop removal, so that is the one taken there. The
/// paint then layers as in a non-knockout group, which is what the
/// `knockout_approximated` count already discloses, instead of vanishing.
fn direct_write_alpha(initial: u8, accum: u8) -> f32 {
    let (a0, an) = (f32::from(initial) / 255.0, f32::from(accum) / 255.0);
    if a0 >= 1.0 {
        1.0
    } else {
        ((an - a0) / (1.0 - a0)).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
#[path = "knockout_planes_tests.rs"]
mod knockout_planes_tests;
