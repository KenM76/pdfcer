//! Types 6 and 7 — Coons and tensor-product patch meshes (ISO 32000-1
//! §8.7.4.5.7, §8.7.4.5.8).

use pdfcer_function::mesh_shading::MeshPatchPadding;

use super::{BitReader, MeshRefusal, Params, Shade, ShadeContext};
use crate::color::ColorDiagnostics;
use crate::gstate::Rgb;

/// Ceiling on the per-patch subdivision, in cells per side.
///
/// 64 cells per side is 8 192 triangles for one patch — past the point
/// where a further doubling can move an 8-bit pixel for any patch small
/// enough to be on screen.
pub(super) const MAX_SUBDIVISION: u32 = 64;

/// One patch of a type 6 or type 7 mesh — **always sixteen control points**.
///
/// A type 6 (Coons) patch is stored here after its four internal points
/// have been derived by `MSH30`'s equations, so that one evaluator serves
/// both types. See the module docs, trap 1.
///
/// # The index convention, which is the easiest thing here to get wrong
///
/// `p[i][j]` is the control point in **column `i`, row `j`** — `i` is the
/// `u` index and `j` is the `v` index (`MSH28`). ISO 32000-1 prints the
/// array with row `j = 3` on **top**:
///
/// ```text
///     p03 p13 p23 p33          <- v = 1 edge
///     p02 p12 p22 p32
///     p01 p11 p21 p31
///     p00 p10 p20 p30          <- v = 0 edge
///      ^                ^
///      u = 0 edge       u = 1 edge
/// ```
///
/// A reader who applies the usual matrix convention (`p[row][col]`)
/// **transposes the patch**. The surface still renders and is still wrong.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Patch {
    /// `p[i][j]` as `[x, y]`, `i` = column (`u`), `j` = row (`v`).
    pub p: [[[f32; 2]; 4]; 4],
    /// Corner colours in **walk-around** order: `p00`, `p03`, `p33`, `p30`
    /// — i.e. `(u,v) = (0,0)`, `(0,1)`, `(1,1)`, `(1,0)`. `MSH24`/`MSH29`.
    pub corner: [Shade; 4],
}

/// The **stream order** of a patch's boundary control points, expressed as
/// `(i, j)` tensor indices — `MSH29`.
///
/// The first twelve entries are the boundary walked counterclockwise from
/// `p00`, and they are **identical for types 6 and 7** (`MSH30`'s practical
/// form: "stream indices 1–12 of a type 7 patch are the same points, in the
/// same order, as `x1 y1 … x12 y12` of a type 6 patch"). The last four are
/// type 7's internal points, in the **cycle** `p11 → p12 → p22 → p21` —
/// *not* row-major, and that is the type-7-specific transposition trap.
pub(super) const PATCH_ORDER: [(usize, usize); 16] = [
    (0, 0), // p00   x1
    (0, 1), // p01   x2
    (0, 2), // p02   x3
    (0, 3), // p03   x4
    (1, 3), // p13   x5
    (2, 3), // p23   x6
    (3, 3), // p33   x7
    (3, 2), // p32   x8
    (3, 1), // p31   x9
    (3, 0), // p30   x10
    (2, 0), // p20   x11
    (1, 0), // p10   x12
    (1, 1), // p11   internal
    (1, 2), // p12   internal
    (2, 2), // p22   internal
    (2, 1), // p21   internal
];

/// Types 6 and 7 — Coons and tensor-product patch meshes (§8.7.4.5.7/.8).
///
/// One parser for both. The only differences are the number of control
/// points in the stream (12 versus 16 on a new patch, 8 versus 12 on a
/// continued one) and whether the four internal points are read or derived.
///
/// # The inheritance rule, read structurally (Tables 85 and 86)
///
/// Tables 85/86 print three separate rows for `f = 1, 2, 3`, which reads as
/// three rules. It is **one** rule: every nonzero flag reuses one of the
/// previous patch's three *available* boundary curves as the new patch's
/// `u = 0` edge, together with the two corner colours at that curve's ends.
///
/// | `f` | previous edge reused | new `p00 p01 p02 p03` | new `c00`, `c03` |
/// |---|---|---|---|
/// | 1 | previous `v = 1` row | `p03 p13 p23 p33` | prev `c03`, prev `c33` |
/// | 2 | previous `u = 1` column, reversed | `p33 p32 p31 p30` | prev `c33`, prev `c30` |
/// | 3 | previous `v = 0` row, reversed | `p30 p20 p10 p00` | prev `c30`, prev `c00` |
///
/// The previous patch's own `u = 0` edge is **not** available — it is
/// already attached to the patch before it. That is the exact analogue of
/// type 4's *"side `vab` … is not available for continuing the mesh"*
/// (`MSH18`): same design, one dimension up.
///
/// **The four internal points are never inherited.** Every continued type 7
/// record supplies `p11 p12 p22 p21` explicitly, which is why the read
/// count is 12 pairs and not 8.
pub(super) fn parse_patches(
    r: &mut BitReader<'_>,
    p: &Params,
    tensor: bool,
    cap: usize,
    cx: ShadeContext<'_>,
    diag: &mut ColorDiagnostics,
    truncated: &mut bool,
) -> Result<Vec<Patch>, MeshRefusal> {
    let mut comps = Vec::new();
    let mut patches: Vec<Patch> = Vec::new();
    let mut prev: Option<Patch> = None;

    loop {
        if patches.len() >= cap {
            *truncated = true;
            break;
        }
        let Some(flag) = r.read(p.bpf) else {
            break;
        };
        let flag = flag as u8 & 3;
        let inherited = match (flag, prev) {
            (0, _) => None,
            (_, Some(prev_patch)) => Some(prev_patch),
            // MSH-N2: unrecoverable, and the only patch case that refuses.
            (_, None) if patches.is_empty() => return Err(MeshRefusal::FirstPatchNotNew),
            (_, None) => return Err(MeshRefusal::NoCompleteRecord),
        };
        let Some((mut pts, mut corner)) = read_record(r, p, flag, tensor, cx, diag, &mut comps)
        else {
            *truncated = true;
            break;
        };
        if let Some(prev_patch) = inherited {
            inherit(&mut pts, &mut corner, flag, &prev_patch);
        }
        let patch = assemble(pts, corner, tensor);
        patches.push(patch);
        prev = Some(patch);
    }

    // Bits left over that are not a whole record. MSH-N2 leaves this
    // undefined for types 6/7 (the "an error occurs" sentence is type 4's
    // alone), so pdfcer keeps what completed and says that it did.
    if r.remaining() > 0 {
        *truncated = true;
    }

    if patches.is_empty() {
        // MSH34: "At least one complete patch shall be specified."
        return Err(MeshRefusal::NoCompleteRecord);
    }
    Ok(patches)
}

/// Read one patch record's explicit control points and corner colours,
/// or `None` when the stream ends inside it.
///
/// A new patch (`flag == 0`) gives every boundary point and all four
/// colours; a continued one omits the four points and two colours it
/// inherits, which are left for [`inherit`] to fill.
fn read_record(
    r: &mut BitReader<'_>,
    p: &Params,
    flag: u8,
    tensor: bool,
    cx: ShadeContext<'_>,
    diag: &mut ColorDiagnostics,
    comps: &mut Vec<f32>,
) -> Option<([[f32; 2]; 16], [Shade; 4])> {
    let read_from = if flag == 0 { 0 } else { 4 };
    let read_to = if tensor { 16 } else { 12 };
    let mut pts = [[0.0f32; 2]; 16];
    for &(i, j) in PATCH_ORDER.iter().take(read_to).skip(read_from) {
        let xy = p.read_point(r)?;
        if let Some(slot) = pts.get_mut(i * 4 + j) {
            *slot = xy;
        }
    }

    // MSH24/MSH29: corner colours in walk-around order — c00, c03, c33,
    // c30. A continued patch supplies only the far two (c33, c30).
    let mut corner = [Shade::Rgb(Rgb::BLACK); 4];
    let first_colour = if flag == 0 { 0 } else { 2 };
    for slot in corner.iter_mut().skip(first_colour) {
        *slot = p.read_shade(r, cx, diag, comps)?;
    }

    // MSH-A1 — the genuine ambiguity, and the only place this setting
    // is observable. §8.7.4.5.5's padding rule is scoped to a VERTEX
    // and a patch has no vertices; §8.7.4.5.7/.8 import the rule
    // without redefining its unit.
    if p.patch_padding == MeshPatchPadding::PerRecord {
        r.align();
    }
    Some((pts, corner))
}

/// Fill a continued patch's inherited `u = 0` edge and its two near corner
/// colours from the previous patch (Tables 85 and 86, read as one rule in
/// [`parse_patches`]).
fn inherit(pts: &mut [[f32; 2]; 16], corner: &mut [Shade; 4], flag: u8, prev: &Patch) {
    let src: [(usize, usize); 4] = match flag {
        1 => [(0, 3), (1, 3), (2, 3), (3, 3)],
        2 => [(3, 3), (3, 2), (3, 1), (3, 0)],
        _ => [(3, 0), (2, 0), (1, 0), (0, 0)],
    };
    // The inherited edge lands in slots 0..4, which are PATCH_ORDER's
    // (0,0)..(0,3) because the u = 0 column is contiguous in `i * 4 + j`.
    debug_assert_eq!(PATCH_ORDER[0], (0, 0));
    debug_assert_eq!(PATCH_ORDER[3], (0, 3));
    for (slot, (i, j)) in pts.iter_mut().zip(src) {
        if let Some(&xy) = prev.p.get(i).and_then(|col| col.get(j)) {
            *slot = xy;
        }
    }
    let (c0, c1) = match flag {
        1 => (prev.corner[1], prev.corner[2]),
        2 => (prev.corner[2], prev.corner[3]),
        _ => (prev.corner[3], prev.corner[0]),
    };
    corner[0] = c0;
    corner[1] = c1;
}

/// Lay the stream-order points out as the 4×4 tensor grid, deriving a
/// Coons patch's internal points (MSH30: a Coons patch IS a tensor patch
/// whose four internal points are implied by its boundary).
fn assemble(pts: [[f32; 2]; 16], corner: [Shade; 4], tensor: bool) -> Patch {
    let mut grid = [[[0.0f32; 2]; 4]; 4];
    for (cell, xy) in grid.iter_mut().flatten().zip(pts) {
        *cell = xy;
    }
    if !tensor {
        coons_internals(&mut grid);
    }
    Patch { p: grid, corner }
}

/// Derive a Coons patch's four internal control points from its boundary
/// (`MSH30`, §8.7.4.5.8's four `1/9 (…)` equations).
///
/// ```text
/// p11 = 1/9 [ −4·p00 + 6·(p01 + p10) − 2·(p03 + p30) + 3·(p31 + p13) − p33 ]
/// p12 = 1/9 [ −4·p03 + 6·(p02 + p13) − 2·(p00 + p33) + 3·(p32 + p10) − p30 ]
/// p21 = 1/9 [ −4·p30 + 6·(p31 + p20) − 2·(p33 + p00) + 3·(p01 + p23) − p03 ]
/// p22 = 1/9 [ −4·p33 + 6·(p32 + p23) − 2·(p30 + p03) + 3·(p02 + p20) − p00 ]
/// ```
///
/// Each is the same template rotated by one corner, and the coefficients
/// sum to `−4 + 12 − 4 + 6 − 1 = 9`, so the operator is **affine** — a
/// partition of unity. That gives a free unit-test invariant: feed it a
/// planar patch and the internals must land in the same plane. See
/// `coons_internals_are_affine_so_a_planar_patch_stays_planar`.
pub(super) fn coons_internals(g: &mut [[[f32; 2]; 4]; 4]) {
    // Read the twelve boundary points once, by name, so the four equations
    // below read like the spec's own rather than like array arithmetic.
    let p00 = g[0][0];
    let p01 = g[0][1];
    let p02 = g[0][2];
    let p03 = g[0][3];
    let p13 = g[1][3];
    let p23 = g[2][3];
    let p33 = g[3][3];
    let p32 = g[3][2];
    let p31 = g[3][1];
    let p30 = g[3][0];
    let p20 = g[2][0];
    let p10 = g[1][0];

    // One closure for all four equations, because they ARE one equation
    // rotated by a corner:
    //     -4a + 6(b + c) - 2(d + e) + 3(h + i) - j,  all over 9.
    // Writing them out separately would be four places for the same
    // transcription error to hide in.
    let f = |a: [f32; 2],
             b: [f32; 2],
             c: [f32; 2],
             d: [f32; 2],
             e: [f32; 2],
             h: [f32; 2],
             i: [f32; 2],
             j: [f32; 2]|
     -> [f32; 2] {
        let axis = |t: usize| {
            let at = |p: [f32; 2]| p.get(t).copied().unwrap_or(0.0);
            (-4.0 * at(a) + 6.0 * (at(b) + at(c)) - 2.0 * (at(d) + at(e)) + 3.0 * (at(h) + at(i))
                - at(j))
                / 9.0
        };
        [axis(0), axis(1)]
    };

    g[1][1] = f(p00, p01, p10, p03, p30, p31, p13, p33);
    g[1][2] = f(p03, p02, p13, p00, p33, p32, p10, p30);
    g[2][1] = f(p30, p31, p20, p33, p00, p01, p23, p03);
    g[2][2] = f(p33, p32, p23, p30, p03, p02, p20, p00);
}

// ===========================================================================
// PAINTING — forward rasterisation
// ===========================================================================

/// The cubic Bernstein basis (`MSH28`).
///
/// ```text
/// B0(t) = (1 − t)³   B1(t) = 3t(1 − t)²   B2(t) = 3t²(1 − t)   B3(t) = t³
/// ```
fn bernstein(t: f32) -> [f32; 4] {
    let s = 1.0 - t;
    [s * s * s, 3.0 * t * s * s, 3.0 * t * t * s, t * t * t]
}

impl Patch {
    /// Evaluate the tensor-product surface at `(u, v)` — `MSH28`.
    ///
    /// `S(u, v) = Σᵢ Σⱼ pᵢⱼ · Bᵢ(u) · Bⱼ(v)`, with `i` the column (`u`)
    /// index and `j` the row (`v`) index.
    #[must_use]
    pub(crate) fn at(&self, u: f32, v: f32) -> [f32; 2] {
        let bu = bernstein(u);
        let bv = bernstein(v);
        let mut out = [0.0f32; 2];
        for (col, bui) in self.p.iter().zip(bu) {
            for (pt, bvj) in col.iter().zip(bv) {
                let w = bui * bvj;
                out[0] = w.mul_add(pt[0], out[0]);
                out[1] = w.mul_add(pt[1], out[1]);
            }
        }
        out
    }

    /// Bilinear colour over the unit square — §8.7.4.5.7's first bullet,
    /// inherited unchanged by type 7 (`MSH31`: .8 changes only geometry).
    ///
    /// `C(u,v) = (1−u)(1−v)·c00 + (1−u)v·c03 + uv·c33 + u(1−v)·c30`
    ///
    /// with the corner order of `MSH24`. Written as two lerps of lerps so
    /// that the parametric form composes: interpolating a `t` bilinearly
    /// and then evaluating the function is exactly `MSH14`'s
    /// `f(lerp(t))`.
    #[must_use]
    pub(crate) fn shade_at(&self, u: f32, v: f32) -> Shade {
        // v edge at u = 0: c00 -> c03.  v edge at u = 1: c30 -> c33.
        let left = self.corner[0].lerp(self.corner[1], v);
        let right = self.corner[3].lerp(self.corner[2], v);
        left.lerp(right, u)
    }
}

/// Cells per side to subdivide one patch into — `MSH-A3`, pdfcer's own
/// choice, made from the patch's **device-space** size.
///
/// The standard gives no density and `/SM` bounds colour error rather than
/// geometric deviation, so a renderer must pick. Picking from the device
/// extent rather than from a fixed constant is what makes the error bounded
/// in the units a viewer perceives: a patch three pixels across gets three
/// cells and a patch three hundred across gets sixty-four.
///
/// The divisor is 4 device pixels per cell. A cubic curve's deviation from
/// its `n`-segment polyline falls as `O(1/n²)`, so four pixels per cell
/// puts the worst case comfortably below one pixel for any curvature a
/// patch that size can carry.
pub(crate) fn subdivision_for(extent: f32) -> u32 {
    if !extent.is_finite() || extent <= 0.0 {
        return 1;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let n = (extent / 4.0).ceil() as u32;
    n.clamp(1, MAX_SUBDIVISION)
}
