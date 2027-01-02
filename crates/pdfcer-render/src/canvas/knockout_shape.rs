//! A knockout-group element given as separate colour and shape rasters.

use tiny_skia::Pixmap;

use super::Canvas;
use super::knockout::KnockoutTarget;
use crate::compositor::{Blend, Pixel};

impl Canvas<'_> {
    /// The knockout group this canvas paints into, when it is one.
    pub(crate) fn knockout_mut(&mut self) -> Option<&mut KnockoutTarget> {
        match self {
            Self::Knockout(k) => Some(k),
            _ => None,
        }
    }
}

impl KnockoutTarget {
    /// Composite one element over `region` from two rasters of it:
    /// `colour`, premultiplied, whose alpha is `α = f·q`, and `shape`, whose
    /// alpha is the shape `f` alone. Each pixel knocks out by `f_s = f` at
    /// opacity `q_s = q · α / f` (§11.4.6, §11.4.8).
    pub(crate) fn element_with_shape(
        &mut self,
        (x0, y0, x1, y1): (u32, u32, u32, u32),
        (colour, shape): (&Pixmap, &Pixmap),
        q: f32,
        blend: Blend,
    ) {
        self.touch((x0, y0, x1, y1));
        let width = self.accum.width();
        for y in y0..y1 {
            for x in x0..x1 {
                let idx = (y * width + x) as usize;
                let (Some(&c), Some(&s)) = (colour.pixels().get(idx), shape.pixels().get(idx))
                else {
                    continue;
                };
                let f_s = f32::from(s.alpha()) / 255.0;
                if f_s <= 0.0 {
                    continue;
                }
                let px = Pixel::from_premultiplied(c);
                let q_s = (q * px.a / f_s).clamp(0.0, 1.0);
                self.accumulate_one(idx, px.c, f_s, q_s, blend);
            }
        }
    }
}
