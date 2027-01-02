//! Generated triangles and targets for the tests that hold a fill limited by
//! [`crate::render::row_span::RowSpans`] to a scan of the whole box.

#![allow(clippy::indexing_slicing, clippy::unwrap_used)] // Tests fail loudly by design.

use crate::render::raster::{Corner, Paint, PixelLights, Target, View};
use crate::{Texture, TextureFunction, TextureOrigin, TextureWrap};

/// xorshift64*: a fixed stream, so a failure repeats.
pub(crate) struct Rng(pub(crate) u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// A value in `[0, 1)`.
    pub(crate) fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// A value in `[lo, hi)`.
    pub(crate) fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.unit()
    }

    /// A whole number in `0..n`.
    pub(crate) fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
}

/// What a coordinate of a generated triangle looks like.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Kind {
    /// Anywhere on or just off the image.
    Loose,
    /// Whole and half integers: pixel centres and corners on edges.
    Lattice,
    /// One long thin triangle at any angle.
    Sliver,
    /// Corners on one line, or two of them the same.
    Degenerate,
    /// Far from the image: offsets from 1e5 to 1e12.
    Far,
    /// Non-finite, huge, and subnormal coordinates mixed with ordinary ones.
    Hostile,
}

pub(crate) const KINDS: [Kind; 6] = [
    Kind::Loose,
    Kind::Lattice,
    Kind::Sliver,
    Kind::Degenerate,
    Kind::Far,
    Kind::Hostile,
];

fn hostile(r: &mut Rng, size: f64) -> f64 {
    const ODD: [f64; 12] = [
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        1e300,
        -1e300,
        1e13,
        -1e13,
        5e-324,
        -5e-324,
        f64::MIN_POSITIVE,
        1_099_511_627_776.0,
        -1_099_511_627_776.0,
    ];
    if r.below(3) == 0 {
        ODD[r.below(ODD.len() as u64) as usize]
    } else {
        r.range(-size, 2.0 * size)
    }
}

/// Three screen positions of the given kind for an image of `size` pixels.
pub(crate) fn positions(r: &mut Rng, kind: Kind, size: f64, sy: f64) -> [[f64; 3]; 3] {
    let depth = |r: &mut Rng| r.range(0.05, 1.0);
    let mut p = [[0.0; 3]; 3];
    match kind {
        Kind::Loose => {
            for c in &mut p {
                *c = [r.range(-0.3, 1.3) * size, r.range(-0.3, 1.3) * sy, 0.0];
            }
        }
        Kind::Lattice => {
            for c in &mut p {
                let snap = |v: f64| (v * 2.0).round() / 2.0;
                *c = [
                    snap(r.range(-1.0, size + 1.0)),
                    snap(r.range(-1.0, sy + 1.0)),
                    0.0,
                ];
            }
        }
        Kind::Sliver => {
            let (x, y) = (r.range(0.0, size), r.range(0.0, sy));
            let angle = r.range(0.0, std::f64::consts::TAU);
            let (len, width) = (r.range(0.3, 3.0) * size, 10f64.powf(r.range(-4.0, 0.0)));
            let (s, c) = angle.sin_cos();
            p[0] = [x, y, 0.0];
            p[1] = [x + c * len, y + s * len, 0.0];
            p[2] = [
                x + c * len * 0.5 - s * width,
                y + s * len * 0.5 + c * width,
                0.0,
            ];
        }
        Kind::Degenerate => {
            let (a, b) = (
                [r.range(0.0, size), r.range(0.0, sy)],
                [r.range(0.0, size), r.range(0.0, sy)],
            );
            let t = r.unit();
            let mid = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            let third = if r.below(2) == 0 { mid } else { a };
            p = [
                [a[0], a[1], 0.0],
                [b[0], b[1], 0.0],
                [third[0], third[1], 0.0],
            ];
        }
        Kind::Far => {
            let off = 10f64.powf(r.range(5.0, 12.0)) * if r.below(2) == 0 { 1.0 } else { -1.0 };
            for c in &mut p {
                *c = [
                    off + r.range(-0.5, 1.5) * size,
                    r.range(-0.3, 1.3) * size,
                    0.0,
                ];
            }
            if r.below(2) == 0 {
                for c in &mut p {
                    c.swap(0, 1);
                }
            }
        }
        Kind::Hostile => {
            for c in &mut p {
                *c = [hostile(r, size), hostile(r, size), 0.0];
            }
        }
    }
    for c in &mut p {
        c[2] = depth(r);
    }
    p
}

fn corner(r: &mut Rng, at: [f64; 3], varying: bool) -> Corner {
    let shade = if varying {
        [r.range(0.0, 1.5), r.range(0.0, 1.5), r.range(0.0, 1.5)]
    } else {
        [0.7; 3]
    };
    Corner {
        at,
        shade,
        uv: [r.range(-0.5, 1.5), r.range(-0.5, 1.5)],
        key: [0.0; 3],
        light: [0.0; 3],
        model: [[0.0; 3]; 2],
    }
}

/// A small texture with every byte distinct, so a texel read at the wrong place shows.
pub(crate) fn texture() -> Texture {
    Texture {
        width: 3,
        height: 2,
        rgba: (0..24u8)
            .map(|i| i.wrapping_mul(53).wrapping_add(90))
            .collect(),
        wrap: [TextureWrap::Repeat; 2],
        function: TextureFunction::Modulate,
        uv_matrix: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        uv_set: 0,
        origin: TextureOrigin::TopLeft,
    }
}

/// The two buffers a run leaves: colour bytes and depth bit patterns.
type Output = (Vec<u8>, Vec<u64>);

/// A fill under test.
pub(crate) type Fill<'f> = &'f dyn Fn(&mut Target, &View, [Corner; 3], Paint, PixelLights);

struct Scene {
    width: u32,
    height: u32,
    top: u32,
    rows: u32,
    view: View,
    tris: Vec<[Corner; 3]>,
    paint: [u8; 4],
    textured: bool,
    roll: bool,
}

impl Scene {
    fn generate(r: &mut Rng, kind: Kind, wide: bool) -> Self {
        let (width, height) = match r.below(8) {
            _ if wide => (r.below(3000) as u32 + 1000, r.below(6) as u32 + 1),
            0 => (1, r.below(40) as u32 + 1),
            1 => (r.below(3) as u32 + 1, 1),
            _ => (r.below(90) as u32 + 2, r.below(60) as u32 + 2),
        };
        let top = r.below(u64::from(height)) as u32;
        let rows = r.below(u64::from(height - top)) as u32 + 1;
        let (size, sy) = (f64::from(width), f64::from(height));
        let size = if wide { size } else { size.max(sy) };
        let sy = if wide { sy } else { size };
        let view = if r.below(2) == 0 {
            View::Perspective {
                focal: 1.5,
                aspect: 1.0,
                near: 0.1,
            }
        } else {
            View::Orthographic {
                half_height: 1.0,
                aspect: 1.0,
            }
        };
        let count = r.below(6) as usize + 1;
        let mut tris = Vec::new();
        let varying = r.below(2) == 0;
        for _ in 0..count {
            let p = positions(r, kind, size, sy);
            tris.push(p.map(|at| corner(r, at, varying)));
            if matches!(kind, Kind::Lattice) && r.below(2) == 0 {
                // A neighbour sharing the first edge, wound either way.
                let q = positions(r, kind, size, sy);
                let shared = if r.below(2) == 0 {
                    [p[0], p[1], q[2]]
                } else {
                    [p[1], p[0], q[2]]
                };
                tris.push(shared.map(|at| corner(r, at, varying)));
            }
        }
        let paint = match r.below(3) {
            0 => [200, 90, 30, 255],
            1 => [30, 120, 220, 102],
            _ => [250, 250, 250, 1 + r.below(254) as u8],
        };
        Self {
            width,
            height,
            top,
            rows,
            view,
            tris,
            paint,
            textured: r.below(3) == 0,
            roll: r.below(2) == 0,
        }
    }

    /// Fills every triangle into a band pre-loaded with a fixed pattern
    /// (colour, alpha and a depth some triangles beat and some do not),
    /// with `fill`.
    fn run(&self, fill: Fill<'_>) -> Output {
        let n = self.width as usize * self.rows as usize;
        let mut rgba: Vec<u8> = (0..n * 4).map(|i| (i * 37 % 251) as u8).collect();
        let mut depth: Vec<f64> = (0..n)
            .map(|i| {
                if i % 3 == 0 {
                    f64::NEG_INFINITY
                } else {
                    (i % 7) as f64 / 10.0
                }
            })
            .collect();
        let tex = texture();
        let mut target = Target {
            width: self.width,
            height: self.height,
            top: self.top,
            rgba: &mut rgba,
            depth: &mut depth,
        };
        let paint = Paint {
            colour: self.paint,
            texture: self.textured.then_some(&tex),
        };
        let lights = PixelLights {
            roll: self.roll,
            ..PixelLights::default()
        };
        for &t in &self.tris {
            fill(&mut target, &self.view, t, paint, lights);
        }
        (rgba, depth.iter().map(|d| d.to_bits()).collect())
    }
}

/// Runs `scenes` of `kind` through both fills, asserting equal buffers;
/// returns (scenes that drew a pixel, bytes compared).
pub(crate) fn compare(
    (kind, seed): (Kind, u64),
    scenes: usize,
    wide: bool,
    (old, new): (Fill<'_>, Fill<'_>),
) -> (usize, usize) {
    let mut r = Rng(seed);
    let (mut drew, mut bytes) = (0, 0);
    for i in 0..scenes {
        let scene = Scene::generate(&mut r, kind, wide);
        let (was, is) = (scene.run(old), scene.run(new));
        assert!(was == is, "{kind:?} scene {i} (seed {seed}) differs");
        let blank = Scene {
            tris: Vec::new(),
            ..scene
        }
        .run(old);
        drew += usize::from(blank != was);
        bytes += was.0.len() + was.1.len() * 8;
    }
    (drew, bytes)
}
