//! Overprinting a flat paint into the buffer.

use super::*;

impl CmykBuffer {
    /// Overprint a paint into `region` (`x0, y0, x1, y1`, clamped to the
    /// buffer) with per-component `rules` (ISO 32000-1 §8.6.7 Table 149):
    /// process tints `source`, spot tints `spots` (`None` keeps the
    /// backdrop's plane), scaled by `coverage` (sized to the buffer) times
    /// `alpha`. Returns how many pixels changed.
    pub fn composite_overprint(
        &mut self,
        coverage: &Mask,
        region: (u32, u32, u32, u32),
        rules: [pdfcer_ink::overprint::ComponentRule; 4],
        source: [Chan; 4],
        spots: [Option<Chan>; crate::compositor::MAX_SPOTS],
        alpha: Chan,
    ) -> u32 {
        debug_assert_eq!(
            (coverage.width(), coverage.height()),
            (self.width, self.height)
        );
        let cov = coverage.data();
        let (x0, y0, x1, y1) = region;
        let x1 = x1.min(self.width);
        let y1 = y1.min(self.height);
        let alpha = alpha.clamp(0.0, 1.0);
        mark_dirty(self, (x0, y0, x1, y1));
        let mut changed = 0_u32;
        for span in blocks((x0, y0, x1, y1), self.width) {
            let whole = flat_byte(cov, &span);
            if whole == Some(0) {
                continue;
            }
            let paint = |before: &PixelCmyk, t: Chan| {
                pdfcer_ink::pixel::overprint_pixel(*before, rules, source, spots, t)
            };
            if let Some(byte) = whole
                && let Some(n) = map_flat(self, &span, |px| {
                    paint(px, Chan::from(byte) / 255.0 * alpha)
                })
            {
                changed = changed.saturating_add(n);
                continue;
            }
            for idx in span {
                let c = Chan::from(cov.get(idx).copied().unwrap_or(0)) / 255.0;
                if c <= 0.0 {
                    continue;
                }
                if let Some(moved) =
                    self.overprint_in_knockout(idx, rules, (source, spots), c, alpha)
                {
                    changed = changed.saturating_add(u32::from(moved));
                    continue;
                }
                let t = c * alpha;
                let before = self.pixel(idx);
                // Table 149's spot rule: §11.7.3 has every object paint every
                // spot plane, at 0.0 where it states no tint; under `OP true`
                // that 0.0 is replaced by the backdrop, so `None` keeps it.
                let after = paint(&before, t);
                if after != before {
                    changed = changed.saturating_add(1);
                }
                self.set_pixel(idx, after);
            }
        }
        changed
    }
}
