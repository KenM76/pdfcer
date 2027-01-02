//! Colour interpolation in the shading's own space for types 4 and 5.
//!
//! ISO 32000-1 §8.7.4.4.1 (spec RAG `SH11`/`SH12`): the `/ColorSpace` "also
//! determines the colour space in which colour interpolation is performed".
//! In a CIE-based space "conversion to device colours shall occur only after
//! all interpolation calculations have been performed", and in a
//! `Separation`/`DeviceN` space the calculations are performed in that space
//! before conversion to the alternate. A device space may convert before or
//! after, so it keeps the vertex-converted route.
//!
//! The rasteriser interpolates converted vertex colours, so a triangle in
//! one of these spaces is split at its edge midpoints, interpolated in the
//! space and converted there, until every midpoint's converted colour lies
//! within [`TOLERANCE`] of the blend of its edge's ends. [`MAX_DEPTH`]
//! splits make an edge 1/256 of its length: the [`RAMP_SAMPLES`] resolution
//! the analytic shadings sample their colour at (§10.6.3's smoothness
//! tolerance).
//!
//! [`RAMP_SAMPLES`]: crate::shading::RAMP_SAMPLES

use super::{MAX_SPOTS, Params, Shade, ShadeContext, TriangleList};
use crate::color::{ColorDiagnostics, ColorSpace};
use crate::gstate::Rgb;

/// Most components carried for a split; a wider `DeviceN` keeps the
/// vertex-converted route.
const MAX_NATIVE: usize = 8;
/// Largest sRGB deviation (0–1) a piece may keep: half an 8-bit level.
const TOLERANCE: f32 = crate::gouraud::COLOUR_TOL;
/// Splits per source triangle at most.
const MAX_DEPTH: u32 = 8;

/// A vertex colour: its converted shade, plus the authored components when
/// its triangle interpolates in the shading's space.
#[derive(Debug, Clone, Copy)]
pub(super) struct Vtx {
    pub(super) shade: Shade,
    native: [f32; MAX_NATIVE],
    /// Components in `native`; 0 when the vertex-converted route applies.
    n: u8,
    /// Its index in the [`TriangleList`] once stored.
    pub(super) id: Option<u32>,
}

/// Whether `space` interpolates before conversion (module docs).
fn in_space(space: &ColorSpace) -> bool {
    matches!(
        space,
        ColorSpace::CalGray { .. }
            | ColorSpace::CalRgb { .. }
            | ColorSpace::Lab { .. }
            | ColorSpace::IccBased { .. }
            | ColorSpace::Separation { .. }
            | ColorSpace::DeviceN { .. }
    )
}

/// Whether a mesh read under `p` in `cx`'s space splits its triangles, so
/// its vertices carry their authored components.
pub(super) fn splits(p: &Params, cx: ShadeContext<'_>) -> bool {
    !p.parametric && p.ncomp <= MAX_NATIVE && in_space(cx.space)
}

impl Vtx {
    /// `shade`, read from `comps`, carrying `comps` when they interpolate
    /// in `cx`'s space.
    pub(super) fn new(shade: Shade, comps: &[f32], p: &Params, cx: ShadeContext<'_>) -> Self {
        let keep = splits(p, cx) && comps.len() <= MAX_NATIVE;
        Self::stored(shade, if keep { comps } else { &[] }, None)
    }

    /// `shade` carrying `comps` (at most [`MAX_NATIVE`] are kept), stored
    /// as `id`.
    pub(super) fn stored(shade: Shade, comps: &[f32], id: Option<u32>) -> Self {
        let mut native = [0.0; MAX_NATIVE];
        let mut n = 0u8;
        for (slot, c) in native.iter_mut().zip(comps) {
            *slot = *c;
            n += 1;
        }
        Self {
            shade,
            native,
            n,
            id,
        }
    }

    /// The authored components it carries.
    pub(super) fn components(&self) -> &[f32] {
        self.native.get(..usize::from(self.n)).unwrap_or(&[])
    }
}

/// One vertex of a triangle being emitted.
pub(super) type Vertex = ([f32; 2], Vtx);

/// Push the triangle `v` onto `tris`, split where its space requires
/// (module docs), stopping at `p`'s triangle cap. A vertex not yet stored
/// is stored; `false` when `tris` can store no more vertices.
pub(super) fn push(
    tris: &mut TriangleList,
    v: [Vertex; 3],
    p: &Params,
    cx: ShadeContext<'_>,
    diag: &mut ColorDiagnostics,
) -> bool {
    split(tris, v, MAX_DEPTH, p, cx, diag)
}

/// `v`'s index in `tris`, storing it first if it is not there yet.
pub(super) fn store(tris: &mut TriangleList, v: &mut Vertex) -> Option<u32> {
    if v.1.id.is_none() {
        v.1.id = tris.push_vertex(v.0, v.1.shade);
    }
    v.1.id
}

fn split(
    tris: &mut TriangleList,
    [mut a, mut b, mut c]: [Vertex; 3],
    depth: u32,
    p: &Params,
    cx: ShadeContext<'_>,
    diag: &mut ColorDiagnostics,
) -> bool {
    let whole = |tris: &mut TriangleList, a: &mut Vertex, b: &mut Vertex, c: &mut Vertex| {
        let (Some(ia), Some(ib), Some(ic)) = (store(tris, a), store(tris, b), store(tris, c))
        else {
            return false;
        };
        tris.push_indexed([ia, ib, ic]);
        true
    };
    if depth == 0 || a.1.n == 0 || tris.len() + 3 >= p.limits.mesh_triangles() {
        return whole(tris, &mut a, &mut b, &mut c);
    }
    let mut ab = midpoint(a, b, cx, diag);
    let mut bc = midpoint(b, c, cx, diag);
    let mut ca = midpoint(c, a, cx, diag);
    if !(off_line(a, b, ab) || off_line(b, c, bc) || off_line(c, a, ca)) {
        return whole(tris, &mut a, &mut b, &mut c);
    }
    // Each corner is a corner of a piece, so storing them all now shares
    // them between the pieces without storing one that is never drawn.
    for v in [&mut a, &mut b, &mut c, &mut ab, &mut bc, &mut ca] {
        if store(tris, v).is_none() {
            return false;
        }
    }
    [[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]]
        .into_iter()
        .all(|piece| split(tris, piece, depth - 1, p, cx, diag))
}

/// The vertex halfway from `a` to `b`, interpolated in the space and
/// converted there.
fn midpoint(a: Vertex, b: Vertex, cx: ShadeContext<'_>, diag: &mut ColorDiagnostics) -> Vertex {
    let xy = [(a.0[0] + b.0[0]) * 0.5, (a.0[1] + b.0[1]) * 0.5];
    let mut native = [0.0; MAX_NATIVE];
    for ((m, x), y) in native.iter_mut().zip(a.1.native).zip(b.1.native) {
        *m = (x + y) * 0.5;
    }
    let n = a.1.n.min(b.1.n);
    let comps = native.get(..usize::from(n)).unwrap_or(&[]);
    let shade = shade_of(comps, cx, diag);
    (
        xy,
        Vtx {
            shade,
            native,
            n,
            id: None,
        },
    )
}

/// Whether `m`'s converted colour strays from the blend of `a`'s and `b`'s.
fn off_line(a: Vertex, b: Vertex, m: Vertex) -> bool {
    let rgb = |v: Vertex| v.1.shade.resolve(None).unwrap_or(Rgb::BLACK);
    let (a, b, m) = (rgb(a), rgb(b), rgb(m));
    let off = |x: f32, y: f32, z: f32| ((x + y) * 0.5 - z).abs() > TOLERANCE;
    off(a.r, b.r, m.r) || off(a.g, b.g, m.g) || off(a.b, b.b, m.b)
}

/// The shade of the colour `comps` in `cx`'s space: through the page's
/// bridges (`Pass 243.0`), so a mesh corner converts as a fill in the same
/// space does. A component the space refuses yields black; the colour
/// diagnostics carry the refusal.
pub(super) fn shade_of(comps: &[f32], cx: ShadeContext<'_>, diag: &mut ColorDiagnostics) -> Shade {
    let ShadeContext {
        space,
        bridges,
        intent,
        kind,
        spot_components,
    } = cx;
    let rgb = bridges
        .to_rgb(space, comps, intent, diag)
        .unwrap_or(Rgb::BLACK);
    // Both answers come from the same `comps` in one call: a `/tintTransform`
    // may be arbitrary PostScript, and two evaluations need not agree.
    match (bridges.to_cmyk(space, comps, diag), kind) {
        (Some(cmyk), Some(k)) if !spot_components.is_empty() => {
            let mut spots = [0.0; MAX_SPOTS];
            for (slot, component) in spots.iter_mut().zip(spot_components) {
                *slot = comps.get(*component).copied().unwrap_or(0.0);
            }
            Shade::Spot {
                rgb,
                cmyk,
                process: crate::overprint::authored_tints(k, comps).unwrap_or([0.0; 4]),
                spots,
            }
        }
        (Some(cmyk), _) => Shade::Ink { rgb, cmyk },
        (None, _) => Shade::Rgb(rgb),
    }
}
