//! The shadow fills scan only the columns [`RowSpans`] allows; each map must
//! be the one a scan of the whole box makes. The `reference_*` functions are
//! the box scans.

#![allow(clippy::indexing_slicing, clippy::unwrap_used)] // Tests fail loudly by design.

use super::lamp::{ScreenTriangle, fill_triangle};
use super::*;
use crate::render::fill_cases_tests::{KINDS, Kind, Rng, positions, texture};
use crate::render::raster::Paint;
use crate::shadow::cast::{ShadowAlpha, occluders};
use crate::{Texture, TriangleMesh};

/// A lamp's reach that puts the generated depths on both sides of 1.
const FAR: f64 = 4.0;

/// The bit patterns of a run's solid depth, veil depth and transmission.
type Output = [Vec<u32>; 3];

/// One map, or a band of one, and the triangles drawn into it.
struct Scene<'t> {
    side: usize,
    top: usize,
    rows: usize,
    /// Screen corners, and each corner's weights for the lamp fill.
    tris: Vec<(ScreenTriangle, Option<Surface<'t>>)>,
}

impl<'t> Scene<'t> {
    fn generate(r: &mut Rng, kind: Kind, side: usize, tex: &'t Texture) -> Self {
        let top = r.below(side as u64) as usize;
        let rows = r.below((side - top).min(40) as u64) as usize + 1;
        let size = side as f64;
        let tris = (0..r.below(6) + 1)
            .map(|_| {
                let weights = [(); 3].map(|()| [(); 3].map(|()| r.unit()));
                let screen = positions(r, kind, size, size);
                ((screen, weights), surface(r, tex))
            })
            .collect();
        Scene {
            side,
            top,
            rows,
            tris,
        }
    }

    /// Draws every triangle with `fill` into `rows` rows, which start with
    /// depths some triangles are nearer than and some are not.
    fn run(
        &self,
        rows: usize,
        fill: &dyn Fn(&mut Texels, &ScreenTriangle, Option<&Surface>),
    ) -> Output {
        let n = self.side * rows;
        let start = |k: usize| {
            (0..n)
                .map(|i| (i * k % 7 + 1) as f32 / 7.0)
                .collect::<Vec<_>>()
        };
        let mut depth = start(3);
        let mut veil = Veil {
            depth: start(5),
            transmit: start(2),
        };
        for mut texels in runs(&mut depth, Some(&mut veil), n) {
            for (t, surface) in &self.tris {
                fill(&mut texels, t, surface.as_ref());
            }
        }
        [depth, veil.depth, veil.transmit].map(|v| v.iter().map(|d| d.to_bits()).collect())
    }

    /// Asserts both fills' maps equal; returns whether anything drew.
    fn agree(&self, name: &str) -> [bool; 2] {
        let none = Scene {
            tris: Vec::new(),
            ..*self
        };
        let (side, top) = (self.side, self.top);
        let sun = self.run(self.rows, &|b, (t, _), s| {
            reference_fill(b, side, top, *t, s)
        });
        let new = self.run(self.rows, &|b, (t, _), s| fill(b, side, top, *t, s));
        assert!(sun == new, "{name}: the directional map differs");
        let drew_sun = sun != none.run(self.rows, &|_, _, _| ());
        // A lamp face is drawn whole; a wide one would be mostly untouched.
        if side > 400 {
            return [drew_sun, false];
        }
        let size = side as u32;
        let lamp = self.run(side, &|b, t, s| reference_triangle(b, size, FAR, *t, s));
        let new = self.run(side, &|b, t, s| fill_triangle(b, size, FAR, *t, s));
        assert!(lamp == new, "{name}: the lamp face differs");
        [drew_sun, lamp != none.run(side, &|_, _, _| ())]
    }
}

/// Opaque, or see-through with an alpha that varies over the triangle.
fn surface<'t>(r: &mut Rng, tex: &'t Texture) -> Option<Surface<'t>> {
    let mode = match r.below(3) {
        0 => return None,
        1 => ShadowAlpha::Transmit,
        _ => ShadowAlpha::Cutout { cutoff: 128 },
    };
    let mesh = TriangleMesh {
        positions: vec![[0.0; 3]; 3],
        triangles: vec![[0, 1, 2]],
        uvs: [(); 3].map(|()| [r.unit(), r.unit()]).to_vec(),
        triangle_uvs: vec![vec![Some([0, 1, 2])]],
        ..TriangleMesh::default()
    };
    let paint = Paint {
        colour: [255; 4],
        texture: Some(tex),
    };
    occluders(&[mesh], &[paint], &[false], mode)[0].surface
}

#[test]
fn shadow_maps_are_the_ones_a_box_scan_makes() {
    let tex = texture();
    for (n, kind) in KINDS.into_iter().enumerate() {
        let mut r = Rng(0x5_4AD0 + n as u64);
        let mut drew = [0; 2];
        for i in 0..300 {
            let side = r.below(90) as usize + 1;
            let scene = Scene::generate(&mut r, kind, side, &tex);
            let hit = scene.agree(&format!("{kind:?} scene {i}"));
            drew = [0, 1].map(|k| drew[k] + usize::from(hit[k]));
        }
        let floor = match kind {
            Kind::Degenerate | Kind::Far => 0,
            Kind::Hostile => 1,
            Kind::Sliver => 15,
            _ => 100,
        };
        assert!(drew.iter().all(|&d| d >= floor), "{kind:?}: {drew:?} drew");
    }
}

#[test]
fn wide_shadow_maps_are_the_ones_a_box_scan_makes() {
    let tex = texture();
    let mut r = Rng(0x31DE);
    let mut drew = 0;
    for i in 0..60 {
        let kind = [Kind::Loose, Kind::Sliver, Kind::Lattice][i % 3];
        let side = r.below(2000) as usize + 1000;
        let scene = Scene::generate(&mut r, kind, side, &tex);
        drew += usize::from(scene.agree(&format!("{kind:?} wide scene {i}"))[0]);
    }
    assert!(drew > 10, "only {drew} wide scenes drew");
}

/// `super::fill` as it scanned every texel of the triangle's box.
fn reference_fill(
    band: &mut Texels<'_>,
    side: usize,
    top: usize,
    t: [[f64; 3]; 3],
    surface: Option<&Surface<'_>>,
) {
    let [a, b, c] = t;
    let area = edge(a, b, c);
    if !area.is_finite() || area.abs() < 1e-12 || side == 0 {
        return;
    }
    let lo = |i: usize| t.iter().map(|p| at(*p, i)).fold(f64::INFINITY, f64::min);
    let hi = |i: usize| {
        t.iter()
            .map(|p| at(*p, i))
            .fold(f64::NEG_INFINITY, f64::max)
    };
    let bottom = (top + band.depth.len() / side) as f64 - 1.0;
    let (x0, x1) = (lo(0).floor().max(0.0), hi(0).ceil().min(side as f64 - 1.0));
    let (y0, y1) = (lo(1).floor().max(top as f64), hi(1).ceil().min(bottom));
    if !(x0 <= x1 && y0 <= y1) {
        return;
    }
    for y in y0 as usize..=y1 as usize {
        for x in x0 as usize..=x1 as usize {
            let p = [x as f64 + 0.5, y as f64 + 0.5, 0.0];
            let w = [edge(b, c, p), edge(c, a, p), edge(a, b, p)].map(|e| e / area);
            if w.iter().any(|&k| k < 0.0) {
                continue;
            }
            let z = (w[0] * a[2] + w[1] * b[2] + w[2] * c[2]) as f32;
            let cast = surface.map_or(Cast::Solid, |s| s.cast(w));
            band.put((y - top) * side + x, z, cast);
        }
    }
}

/// [`fill_triangle`] as it scanned every texel of the triangle's box.
fn reference_triangle(
    texels: &mut Texels<'_>,
    size: u32,
    far: f64,
    (t, weights): ScreenTriangle,
    surface: Option<&Surface<'_>>,
) {
    let [a, b, c] = t;
    let area = edge(a, b, c);
    if !area.is_finite() || area.abs() < 1e-12 {
        return;
    }
    let n = f64::from(size);
    let lo = |i: usize| t.iter().map(|p| at(*p, i)).fold(f64::INFINITY, f64::min);
    let hi = |i: usize| {
        t.iter()
            .map(|p| at(*p, i))
            .fold(f64::NEG_INFINITY, f64::max)
    };
    let (x0, x1) = (lo(0).floor().max(0.0), hi(0).ceil().min(n - 1.0));
    let (y0, y1) = (lo(1).floor().max(0.0), hi(1).ceil().min(n - 1.0));
    if !(x0 <= x1 && y0 <= y1) {
        return;
    }
    for y in y0 as usize..=y1 as usize {
        for x in x0 as usize..=x1 as usize {
            let p = [x as f64 + 0.5, y as f64 + 0.5, 0.0];
            let w = [edge(b, c, p), edge(c, a, p), edge(a, b, p)].map(|e| e / area);
            if w.iter().any(|&k| k < 0.0) {
                continue;
            }
            let inverse = w[0] * a[2] + w[1] * b[2] + w[2] * c[2];
            if inverse <= 0.0 {
                continue;
            }
            let z = (1.0 / inverse / far) as f32;
            let cast = surface.map_or(Cast::Solid, |s| {
                let q = [w[0] * a[2], w[1] * b[2], w[2] * c[2]];
                s.cast([0, 1, 2].map(|j| {
                    let sum: f64 = q.iter().zip(&weights).map(|(k, c)| k * at(*c, j)).sum();
                    sum / inverse
                }))
            });
            texels.put(y * size as usize + x, z, cast);
        }
    }
}
