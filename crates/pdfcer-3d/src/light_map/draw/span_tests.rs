//! `fill_figure` scans only the columns [`RowSpans`] allows; the map must be
//! the one a scan of the whole box draws. `reference_figure` is the box scan.

use super::*;
use crate::render::fill_cases_tests::{Fill, KINDS, Kind, compare};
use crate::{BandBlend, LuxBand};

/// Bands across the figures the generated corners carry, −0.5 to 1.5.
fn bands(blend: BandBlend) -> LuxBands {
    let band = |from, colour| LuxBand { from, colour };
    LuxBands::new(
        vec![
            band(0.0, [250, 10, 90]),
            band(0.4, [20, 200, 60]),
            band(1.0, [70, 30, 240]),
        ],
        blend,
    )
    .expect("the bounds rise")
}

/// Scenes of `kind` that drew something, both fills agreeing on all.
fn drew(kind: Kind, seed: u64, scenes: usize, wide: bool) -> usize {
    [BandBlend::Stepped, BandBlend::Graded]
        .into_iter()
        .map(|blend| {
            let bands = bands(blend);
            let old: Fill = &|t, v, c, _, _| t.reference_figure(v, c, &bands);
            let new: Fill = &|t, v, c, _, _| t.fill_figure(v, c, &bands);
            compare((kind, seed), scenes, wide, (old, new)).0
        })
        .sum()
}

#[test]
fn a_light_map_is_the_one_a_box_scan_draws() {
    for (n, kind) in KINDS.into_iter().enumerate() {
        let drew = drew(kind, 0x11_6877 + n as u64, 200, false);
        let floor = match kind {
            Kind::Degenerate | Kind::Far => 0,
            Kind::Hostile => 1,
            Kind::Sliver => 20,
            _ => 130,
        };
        assert!(drew >= floor, "{kind:?}: only {drew} scenes drew");
    }
    assert!(drew(Kind::Loose, 0x31DE, 30, true) > 4);
}

/// `Target::fill_figure` as it scanned every pixel of the triangle's box.
impl Target<'_> {
    fn reference_figure(&mut self, view: &View, corners: [Corner; 3], bands: &LuxBands) {
        let [a, b, c] = corners;
        let area = edge(a.at, b.at, c.at);
        if !area.is_finite() || area.abs() < 1e-12 {
            return;
        }
        let Some((x0, x1, y0, y1)) = self.bounds(&corners) else {
            return;
        };
        let q = corners.map(|k| view.uv_weight(&k));
        let owned = owned_edges(&corners, area);
        let z = |k: &Corner| k.at.get(2).copied().unwrap_or(0.0);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let p = [f64::from(x) + 0.5, f64::from(y) + 0.5, 0.0];
                let w = [
                    edge(b.at, c.at, p),
                    edge(c.at, a.at, p),
                    edge(a.at, b.at, p),
                ]
                .map(|e| e / area);
                if !covers(w, owned) {
                    continue;
                }
                let key: f64 = w.iter().zip(&corners).map(|(k, c)| k * z(c)).sum();
                let i = (y - self.top) as usize * self.width as usize + x as usize;
                if self.depth.get(i).is_none_or(|&d| key <= d) {
                    continue;
                }
                let qw: f64 = w.iter().zip(q).map(|(k, q)| k * q).sum();
                let f: f64 = w
                    .iter()
                    .zip(&corners)
                    .zip(q)
                    .map(|((k, c), q)| k * q * c.uv.first().copied().unwrap_or(0.0))
                    .sum::<f64>()
                    / qw;
                let [r, g, bl] = bands.colour(f);
                self.blend(i, key, [r, g, bl, 255]);
            }
        }
    }
}
