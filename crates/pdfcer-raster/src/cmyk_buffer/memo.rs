//! Remembered results of the per-pixel formulas.
//!
//! Both formulas are pure functions, so a result may stand for the formula
//! whenever every input bit matches. Keys compare bits, not values: `0.0`
//! and `-0.0` are different keys.

use super::{Blend, Chan, PixelCmyk, SpotSource};
use pdfcer_color::color::{CmykIntent, cmyk_to_srgb_with};

/// The last element composite outside a knockout group. Flat artwork
/// repeats one (backdrop, source) pair for whole runs of pixels.
#[derive(Debug, Clone, Default)]
pub(super) struct LastComposite(Option<Entry>);

#[derive(Debug, Clone)]
struct Entry {
    before: PixelCmyk,
    source: PixelCmyk,
    how: (Blend, SpotSource),
    after: PixelCmyk,
}

/// Bitwise equality of every component.
fn same_bits(a: &PixelCmyk, b: &PixelCmyk) -> bool {
    let differs = |x: &[Chan; 4], y: &[Chan; 4]| {
        x.iter()
            .zip(y)
            .fold(0, |acc, (x, y)| acc | (x.to_bits() ^ y.to_bits()))
    };
    differs(&a.c, &b.c) | differs(&a.s, &b.s) | (a.a.to_bits() ^ b.a.to_bits()) == 0
}

impl LastComposite {
    /// `compute()`, or its remembered answer for these exact inputs.
    #[inline]
    pub(super) fn get(
        &mut self,
        before: &PixelCmyk,
        source: &PixelCmyk,
        how: (Blend, SpotSource),
        compute: impl FnOnce() -> PixelCmyk,
    ) -> PixelCmyk {
        if let Some(last) = &self.0
            && last.how == how
            && same_bits(&last.before, before)
            && same_bits(&last.source, source)
        {
            return last.after;
        }
        let after = compute();
        self.0 = Some(Entry {
            before: *before,
            source: *source,
            how,
            after,
        });
        after
    }
}

/// Slots in [`SrgbMemo`]; a power of two.
const SLOTS: usize = 1024;

/// Process ink to sRGB under one intent, remembering recent inks.
pub(super) struct SrgbMemo {
    intent: CmykIntent,
    slots: Vec<([u32; 4], [f32; 3])>,
}

impl SrgbMemo {
    /// An empty memo for `intent`, which every later lookup converts under.
    pub(super) fn new(intent: CmykIntent) -> Self {
        // Every slot starts as a true entry (no ink), so none needs a flag.
        let none = ([0; 4], cmyk_to_srgb_with(intent, 0.0, 0.0, 0.0, 0.0));
        Self {
            intent,
            slots: vec![none; SLOTS],
        }
    }

    /// [`cmyk_to_srgb_with`] of `ink`.
    #[inline]
    pub(super) fn convert(&mut self, ink: [Chan; 4]) -> [f32; 3] {
        let key = ink.map(f32::to_bits);
        let hash = key.iter().fold(0_u32, |h, k| {
            (h.rotate_left(5) ^ k).wrapping_mul(0x9E37_79B1)
        });
        let compute = || cmyk_to_srgb_with(self.intent, ink[0], ink[1], ink[2], ink[3]);
        let Some(slot) = self.slots.get_mut((hash >> 22) as usize) else {
            return compute();
        };
        if slot.0 != key {
            *slot = (key, compute());
        }
        slot.1
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn px(c: f32, s: f32, a: f32) -> PixelCmyk {
        PixelCmyk {
            c: [c, 0.25, 0.5, 0.0],
            s: [s, 0.0, 0.0, 0.0],
            a,
        }
    }

    #[test]
    fn a_composite_is_reused_only_for_identical_inputs() {
        let mut memo = LastComposite::default();
        let base = (px(0.1, 0.2, 1.0), px(0.3, 0.4, 0.5));
        let how = (Blend::Normal, SpotSource::Paint);
        let first = px(0.9, 0.9, 0.9);
        assert_eq!(memo.get(&base.0, &base.1, how, || first), first);
        assert_eq!(memo.get(&base.0, &base.1, how, || px(0.0, 0.0, 0.0)), first);

        // Every single change of an input must compute again.
        let other = px(0.7, 0.7, 0.7);
        for (before, source, how) in [
            (px(0.11, 0.2, 1.0), base.1, how),
            (px(0.1, 0.21, 1.0), base.1, how),
            (px(0.1, 0.2, 0.9), base.1, how),
            (base.0, px(0.31, 0.4, 0.5), how),
            (base.0, px(0.3, 0.41, 0.5), how),
            (base.0, px(0.3, 0.4, 0.51), how),
            (base.0, base.1, (Blend::Multiply, SpotSource::Paint)),
            (base.0, base.1, (Blend::Normal, SpotSource::Preserve)),
        ] {
            memo.get(&base.0, &base.1, (Blend::Normal, SpotSource::Paint), || {
                first
            });
            assert_eq!(memo.get(&before, &source, how, || other), other);
        }
    }

    #[test]
    fn a_remembered_conversion_equals_a_fresh_one() {
        for intent in [CmykIntent::Calibrated, CmykIntent::NeutralBlack] {
            let mut memo = SrgbMemo::new(intent);
            // More inks than slots, twice over, so slots are both hit and
            // replaced.
            for i in (0..6_000_u16).chain(0..6_000) {
                let t = |k: u16| f32::from(i.wrapping_mul(k) % 256) / 255.0;
                let ink = [t(1), t(7), t(31), t(101)];
                let want = cmyk_to_srgb_with(intent, ink[0], ink[1], ink[2], ink[3]);
                assert_eq!(memo.convert(ink), want);
                assert_eq!(memo.convert(ink), want);
            }
            let want = cmyk_to_srgb_with(intent, 0.0, 0.0, 0.0, 0.0);
            assert_eq!(memo.convert([0.0; 4]), want);
        }
    }
}
