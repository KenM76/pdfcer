//! `fill` scans only the columns [`RowSpans`] allows; the image must be the
//! one a scan of the whole box makes. `reference_fill` is the box scan.

use super::*;
use crate::render::fill_cases_tests::{Fill, KINDS, Kind, Rng, compare, positions};

const FILLS: (Fill, Fill) = (
    &|t, v, c, p, l| t.reference_fill(v, c, p, l),
    &|t, v, c, p, l| t.fill(v, c, p, l),
);

const SCENES: usize = 400;

#[test]
fn every_kind_of_triangle_draws_the_same_image_as_a_box_scan() {
    for (n, kind) in KINDS.into_iter().enumerate() {
        let (drew, bytes) = compare((kind, 0x9E37_79B9 + n as u64), SCENES, false, FILLS);
        assert!(bytes > 0);
        // Degenerate and hostile scenes mostly draw nothing; the rest must.
        let floor = match kind {
            Kind::Degenerate | Kind::Far => 0,
            Kind::Hostile => 1,
            Kind::Sliver => SCENES / 20,
            _ => SCENES / 3,
        };
        assert!(drew >= floor, "{kind:?}: only {drew} scenes drew");
    }
}

#[test]
fn very_wide_images_match_a_box_scan() {
    for (n, kind) in [Kind::Loose, Kind::Sliver, Kind::Lattice]
        .into_iter()
        .enumerate()
    {
        let (drew, _) = compare((kind, 0xABCD + n as u64), 60, true, FILLS);
        assert!(
            drew > 4 || !matches!(kind, Kind::Loose),
            "{kind:?}: only {drew} wide scenes drew"
        );
    }
}

/// Every centre a fill's own test accepts (the shadow fills' takes zero and
/// NaN weights on any edge) lies in its row's columns; a
/// sliver's columns are few.
#[test]
fn spans_hold_every_accepted_centre_and_little_else() {
    let mut r = Rng(0x5EED);
    let (mut accepted, mut sliver_cols, mut sliver_rows) = (0u64, 0u64, 0u64);
    for i in 0..4_000 {
        let kind = KINDS[i % KINDS.len()];
        let size = 64.0;
        let t = positions(&mut r, kind, size, size);
        let area = edge(t[0], t[1], t[2]);
        if !area.is_finite() || area.abs() < 1e-12 {
            continue;
        }
        let corners = t.map(plain_corner);
        let owned = owned_edges(&corners, area);
        let spans = RowSpans::new(&t, area, 0, 63);
        for y in 0..64u32 {
            let cols = spans.columns(y);
            for x in 0..64u32 {
                let p = [f64::from(x) + 0.5, f64::from(y) + 0.5, 0.0];
                let w = [
                    edge(t[1], t[2], p),
                    edge(t[2], t[0], p),
                    edge(t[0], t[1], p),
                ]
                .map(|e| e / area);
                if covers(w, owned) || !w.iter().any(|&k| k < 0.0) {
                    accepted += 1;
                    assert!(
                        cols.contains(&x),
                        "{kind:?} {t:?} row {y} column {x} outside {cols:?}"
                    );
                }
            }
            if matches!(kind, Kind::Sliver) {
                sliver_rows += 1;
                sliver_cols += cols.len() as u64;
            }
        }
    }
    assert!(accepted > 10_000, "{accepted}");
    // A whole-box scan would average tens of columns per sliver row.
    assert!(
        sliver_cols < sliver_rows * 12,
        "{sliver_cols} columns over {sliver_rows} rows"
    );
}

fn plain_corner(at: [f64; 3]) -> Corner {
    Corner {
        at,
        shade: [1.0; 3],
        uv: [0.0; 2],
        key: [0.0; 3],
        light: [0.0; 3],
        model: [[0.0; 3]; 2],
    }
}

#[test]
fn a_corner_that_is_not_finite_or_is_huge_leaves_every_row_whole() {
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e13, -1e300] {
        for slot in 0..6 {
            let mut t = [[2.0, 1.0, 0.5], [9.0, 3.0, 0.5], [4.0, 8.0, 0.5]];
            t[slot / 2][slot % 2] = bad;
            let spans = RowSpans::new(&t, 20.0, 3, 30);
            for y in 0..12 {
                assert_eq!(spans.columns(y), 3..31, "{bad} in corner slot {slot}");
            }
        }
    }
    // A triangle whose edges do bound a row says so.
    let t = [[2.0, 1.0, 0.5], [9.0, 3.0, 0.5], [4.0, 8.0, 0.5]];
    let area = edge(t[0], t[1], t[2]);
    let cols = RowSpans::new(&t, area, 0, 63).columns(4);
    assert!(cols.len() < 13, "{cols:?}");
}

#[test]
fn a_box_under_eight_columns_wide_is_scanned_whole() {
    let t = [[2.0, 1.0, 0.5], [9.0, 3.0, 0.5], [4.0, 8.0, 0.5]];
    let area = edge(t[0], t[1], t[2]);
    for (x0, x1) in [(3, 3), (3, 9), (0, 6)] {
        let spans = RowSpans::new(&t, area, x0, x1);
        for y in 0..12 {
            assert_eq!(spans.columns(y), x0..x1 + 1, "columns {x0}..={x1} row {y}");
        }
    }
    let wider = RowSpans::new(&t, area, 0, 7).columns(4);
    assert!(wider.len() < 8, "{wider:?}");
}

#[test]
fn a_row_no_edge_reaches_is_empty() {
    let t = [[20.0, 2.0, 0.5], [30.0, 2.5, 0.5], [25.0, 9.0, 0.5]];
    let area = edge(t[0], t[1], t[2]);
    let spans = RowSpans::new(&t, area, 0, 10);
    assert!(spans.columns(3).is_empty(), "{:?}", spans.columns(3));
}

/// `Target::fill` as it scanned every pixel of the triangle's box.
impl Target<'_> {
    /// Fills without the row bound: the reference the bounded fill must equal.
    pub(super) fn reference_fill(
        &mut self,
        view: &View,
        corners: [Corner; 3],
        paint: Paint<'_>,
        lights: PixelLights<'_>,
    ) {
        let PixelLights {
            shadow,
            local,
            lamps,
            extra,
            face,
            bounce,
            ..
        } = lights;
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
                let key: f64 = w.iter().zip(&corners).map(|(k, c)| k * at(c.at, 2)).sum();
                let i = (y - self.top) as usize * self.width as usize + x as usize;
                if self.depth.get(i).is_none_or(|&d| key <= d) {
                    continue;
                }
                let qw: f64 = w.iter().zip(q).map(|(k, q)| k * q).sum();
                // Every attribute but the depth key is perspective-correct.
                let correct = |f: &dyn Fn(&Corner) -> f64| {
                    let s: f64 = w
                        .iter()
                        .zip(&corners)
                        .zip(q)
                        .map(|((k, c), q)| k * q * f(c))
                        .sum();
                    s / qw
                };
                let mut shade = if a.shade == b.shade && b.shade == c.shade {
                    a.shade
                } else {
                    [0, 1, 2].map(|j| correct(&|c| at(c.shade, j)))
                };
                if shadow.is_some() && corners.iter().any(|c| c.key != [0.0; 3]) {
                    let lit = lights.key_lit([0, 1, 2].map(|j| correct(&|c| at(c.light, j))));
                    let key = [0, 1, 2].map(|j| correct(&|c| at(c.key, j)));
                    for (s, k) in shade.iter_mut().zip(key) {
                        *s += lit * k;
                    }
                }
                if !local.is_empty() || extra.is_some() || bounce.is_some() {
                    let model =
                        |f: fn(&Corner) -> [f64; 3]| [0, 1, 2].map(|j| correct(&|c| at(f(c), j)));
                    let (p, n) = (model(|c| c.model[0]), model(|c| c.model[1]));
                    if let Some(extra) = extra {
                        extra.darken(&mut shade, p, n, face);
                    }
                    let lit = |i: usize| lamps.map_or(1.0, |m| m.visibility(i, p, face));
                    add_local(&mut shade, local, (p, n), &lit);
                    if let Some(bounce) = bounce {
                        bounce.add(&mut shade, p, n, face);
                    }
                }
                let colour = match paint.texture {
                    Some(t) => {
                        let uv = [0, 1].map(|j| correct(&|c| c.uv.get(j).copied().unwrap_or(0.0)));
                        t.apply(paint.colour, t.sample(uv))
                    }
                    None => paint.colour,
                };
                let out = match lights.gloss {
                    Some((g, f)) => {
                        g.pixel(f, (colour, shade), paint.texture.is_some(), &lights, &|f| {
                            [0, 1, 2].map(|j| correct(&|c| at(f(c), j)))
                        })
                    }
                    None => shaded(colour, shade, lights.roll),
                };
                self.blend(i, key, out);
            }
        }
    }
}
