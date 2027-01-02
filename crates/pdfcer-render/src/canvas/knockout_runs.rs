//! A knockout group's per-pixel formulas over rows of pixels.
//!
//! Each result depends only on the values at its own pixel, so equal pixels
//! side by side (glyph interiors over flat paper) have one answer, and a
//! block of them is filled at once.

use std::ops::Range;

use tiny_skia::{Pixmap, PremultipliedColorU8};

use crate::compositor::{Blend, Pixel, composite_element, composite_element_knockout};
use crate::pixel_runs::{RUN, flat};

use super::knockout::KnockoutTarget;
use super::knockout_planes::{Region, result_of, row};
use super::{LayerPaint, layer_blend, mask_pixel};

/// The last answer given, for the next pixel with the same inputs.
struct Last<K, T>(Option<(K, T)>);

impl<K: PartialEq, T: Copy> Last<K, T> {
    #[inline]
    fn get(&mut self, key: K, compute: impl FnOnce() -> T) -> T {
        if let Some((seen, answer)) = &self.0
            && *seen == key
        {
            return *answer;
        }
        let answer = compute();
        self.0 = Some((key, answer));
        answer
    }
}

/// [`flat`] for a plane of numbers, by bits.
#[inline]
fn flat_alpha(from: &[f32], at: &Range<usize>) -> Option<f32> {
    let block: &[f32; RUN] = from.get(at.clone())?.try_into().ok()?;
    let first = block[0].to_bits();
    let differs = |acc, v: &f32| acc | (v.to_bits() ^ first);
    (block.iter().fold(0, differs) == 0).then_some(block[0])
}

/// The rows of `region` cut into blocks of [`RUN`], the last of a row shorter.
fn blocks((x0, y0, x1, y1): Region, width: u32) -> impl Iterator<Item = Range<usize>> {
    (y0..y1).flat_map(move |y| {
        let all = row(y, x0, x1, width);
        let end = all.end;
        all.step_by(RUN).map(move |at| at..end.min(at + RUN))
    })
}

/// What one element paints, beyond its pixels.
#[derive(Clone, Copy)]
pub(super) struct Element {
    /// Constant opacity, `q_s`.
    pub(super) opacity: f32,
    pub(super) blend: Blend,
}

/// §11.4.8 for one pixel: the accumulated pixel and the group alpha.
#[inline]
fn knock(
    how: Element,
    (source, initial, accum): (
        PremultipliedColorU8,
        PremultipliedColorU8,
        PremultipliedColorU8,
    ),
    group_alpha: f32,
) -> (Option<PremultipliedColorU8>, f32) {
    let s = Pixel::from_premultiplied(source);
    let (out, ag) = composite_element_knockout(
        Pixel::from_premultiplied(initial),
        Pixel::from_premultiplied(accum),
        Pixel {
            c: s.c,
            a: s.a * how.opacity,
        },
        s.a,
        group_alpha,
        how.blend,
    );
    (out.to_premultiplied(), ag)
}

/// Accumulate `source`'s pixels in `region` as one element whose shape is
/// their alpha (§11.4.8). `accum` must already be valid there.
pub(super) fn accumulate(
    source: &Pixmap,
    initial: &Pixmap,
    (accum, group_alpha): (&mut Pixmap, &mut [f32]),
    region: Region,
    how: Element,
) {
    let mut last = Last(None);
    for span in blocks(region, accum.width()) {
        let whole = flat(source, &span);
        if whole.is_some_and(|p| p.alpha() == 0) {
            continue;
        }
        if let Some(s) = whole
            && let (Some(i), Some(a)) = (flat(initial, &span), flat(accum, &span))
            && let Some(ag) = flat_alpha(group_alpha, &span)
        {
            let (px, ag) = last.get((s, i, a, ag.to_bits()), || knock(how, (s, i, a), ag));
            if let (Some(px), Some(to)) = (px, accum.pixels_mut().get_mut(span.clone())) {
                to.fill(px);
            }
            if let Some(to) = group_alpha.get_mut(span) {
                to.fill(ag);
            }
            continue;
        }
        let (Some(from), Some(under)) = (
            source.pixels().get(span.clone()),
            initial.pixels().get(span.clone()),
        ) else {
            continue;
        };
        let (Some(to), Some(alphas)) = (
            accum.pixels_mut().get_mut(span.clone()),
            group_alpha.get_mut(span),
        ) else {
            continue;
        };
        for (((&s, &i), to), alpha) in from.iter().zip(under).zip(to).zip(alphas) {
            if s.alpha() == 0 {
                continue;
            }
            let key = (s, i, *to, alpha.to_bits());
            let (px, ag) = last.get(key, || knock(how, (s, i, *to), *alpha));
            *to = px.unwrap_or(*to);
            *alpha = ag;
        }
    }
}

impl KnockoutTarget {
    /// Composite this group's result onto its parent, by §11.4.4's element
    /// formula. `initial` is the group's initial backdrop, or `None` when
    /// that is `dest` itself, unpainted since group entry.
    pub(super) fn finish(
        &self,
        dest: &mut Pixmap,
        initial: Option<&Pixmap>,
        paint: LayerPaint,
        mask: Option<&tiny_skia::Mask>,
    ) {
        let Some(region) = self.touched else {
            return;
        };
        let blend = layer_blend(paint);
        let opacity = paint.opacity.clamp(0.0, 1.0);
        let direct = self.approximated != 0;
        let compute = |dst, start, over, agn, m: Option<u8>| {
            let px = result_of(agn, over, start, direct)?;
            let g = Pixel::from_premultiplied(m.map_or(px, |m| mask_pixel(px, m)));
            if g.a <= 0.0 {
                return None;
            }
            let source = Pixel {
                c: g.c,
                a: g.a * opacity,
            };
            composite_element(Pixel::from_premultiplied(dst), source, blend).to_premultiplied()
        };
        let mut last = Last(None);
        for span in blocks(region, self.accum.width()) {
            let agn = flat_alpha(&self.group_alpha, &span);
            if !direct && agn.is_some_and(|a| a <= 0.0) {
                continue;
            }
            if mask.is_none()
                && let (Some(agn), Some(over)) = (agn, flat(&self.accum, &span))
                && let Some(dst) = flat(dest, &span)
                && let Some(start) = initial.map_or(Some(dst), |p| flat(p, &span))
            {
                let key = (dst, start, over, agn.to_bits(), None);
                if let Some(px) = last.get(key, || compute(dst, start, over, agn, None))
                    && let Some(to) = dest.pixels_mut().get_mut(span)
                {
                    to.fill(px);
                }
                continue;
            }
            for idx in span {
                let Some(to) = dest.pixels_mut().get_mut(idx) else {
                    continue;
                };
                let dst = *to;
                let start = initial.map_or(Some(dst), |p| p.pixels().get(idx).copied());
                let (Some(start), Some(&over), Some(&agn)) = (
                    start,
                    self.accum.pixels().get(idx),
                    self.group_alpha.get(idx),
                ) else {
                    continue;
                };
                let m = mask.and_then(|m| m.data().get(idx).copied());
                let key = (dst, start, over, agn.to_bits(), m);
                if let Some(px) = last.get(key, || compute(dst, start, over, agn, m)) {
                    *to = px;
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "knockout_runs_tests.rs"]
mod tests;
