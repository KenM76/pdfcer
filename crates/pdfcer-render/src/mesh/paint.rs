//! Rasterising a parsed mesh and compositing it onto a page or an ink
//! buffer.

use super::shade::bary_n;
use super::{MAX_SPOTS, Mesh, MeshColorants, Shade, reduced, walk};
use crate::gstate::Rgb;
use crate::page_budget::MeshMeter;
use crate::shading::ColorRamp;

/// Paint a mesh into `pixmap`.
///
/// # The two transforms, and why the mesh needs the forward one
///
/// [`crate::shading::Shading::paint`] is handed `to_target`, which maps
/// **device space into the shading's target space** — the right direction
/// for an inverse-mapped analytic shading. A mesh is forward-rasterised, so
/// it needs the inverse of that, and a non-invertible transform means the
/// geometry has no area on the page and nothing is painted.
///
/// # Why this paints into a scratch and composites once
///
/// Not for speed — for correctness under a non-opaque `alpha`.
///
/// A mesh's triangles **share edges**, and patches may legitimately overlap
/// (`MSH33`) or fold over (`MSH32`). Blending each triangle straight into
/// the destination would composite the shared pixels twice, which shows up
/// as a lattice of darker seams at exactly the density of the
/// subdivision — an artefact that looks like a rasteriser bug and moves
/// when you zoom. §11.6.7 also makes a shading pattern an *implicit
/// non-isolated knockout group*, which is the same statement in
/// transparency terms: the shading composites with the page **once**, as
/// one object, however many primitives it is made of.
///
/// So: rasterise opaquely into a scratch, then composite the scratch once,
/// through `alpha` and the clip.
///
/// # Fold-over
///
/// `MSH32` resolves a fold by taking the point with the **largest `v`**,
/// then the largest `u`. Emitting cells in increasing `v` (outer) and
/// increasing `u` (inner) and painting each opaquely over the last
/// satisfies that for free — the largest-`v` cell is simply painted last.
///
/// # Returns
///
/// Device pixels written, or `None` if the scratch could not be allocated
/// — which the caller distinguishes from "painted nothing", because the
/// shading was paintable and pdfcer did not paint it.
///
/// # On the argument count
///
/// Eight, one past clippy's threshold, and allowed rather than bundled. A
/// `MeshPaintArgs` struct would be built at exactly one call site and read at
/// exactly one place, so it would add an indirection and a second name for
/// every field without removing a single opportunity to pass the wrong
/// value. The arguments are also not interchangeable: seven of the eight
/// have distinct types, so a transposition is a compile error rather than a
/// silent wrong render.
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint<T: crate::shading::target::ShadeTarget>(
    mesh: &Mesh,
    ramp: Option<&ColorRamp>,
    to_target: tiny_skia::Transform,
    bbox: Option<[f32; 4]>,
    region: (i32, i32, i32, i32),
    clip: Option<&tiny_skia::Mask>,
    alpha: f32,
    pixmap: &mut T,
    meter: MeshMeter<'_>,
) -> Option<usize> {
    let (width, height) = pixmap.size();
    #[allow(clippy::cast_possible_wrap)]
    let (scratch, ox, oy) = reduced::rasterise(
        mesh,
        ramp,
        to_target,
        region,
        (width as i32, height as i32),
        (false, false),
        meter,
    )?;
    if scratch.empty {
        return Some(0);
    }
    Some(composite(
        &scratch.rgba,
        ox,
        oy,
        to_target,
        bbox,
        clip,
        alpha,
        pixmap,
    ))
}

/// Paint a mesh into a **colorant buffer**, as authored ink.
///
/// The ink twin of [`paint`], and the reason `Pass 137.1` exists: until it,
/// every mesh reached an ink page through the sRGB bridge, so a mesh and an
/// image of the same `DeviceCMYK` colour rendered differently on the same
/// page. Measured on the sheet that exposed it: mean |diff| of 24.1 and
/// 16.9 between a live type 7 mesh and its own reference image, on a page
/// where every other shading type agreed to within 3.5.
///
/// # Returns `None` — meaning "not paintable in ink", not "failed"
///
/// The caller must fall back to [`paint`] on `None`, and must **not**
/// convert. Four ways to get it, all of them legitimate document states
/// rather than errors:
///
/// - the mesh's colour space is additive ([`MeshColorants::None`]), so
///   there is no authored ink to preserve and the bridge is the honest
///   route;
/// - the mesh is parametric and its `ColorRamp` carries no colorants;
/// - the transform is not invertible, so the geometry has no area;
/// - the scratch could not be allocated.
///
/// # Why the `rules` argument, when nothing here reads Table 149 per pixel
///
/// So an overprinting mesh composites through the *same* function every
/// other ink source does. `[ComponentRule::Source; 4]` is `Blend::Normal`
/// in ink, so a non-overprinting caller passes that and gets ordinary
/// source-over — one code path, not two that have to be kept agreeing.
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_cmyk(
    mesh: &Mesh,
    ramp: Option<&ColorRamp>,
    to_target: tiny_skia::Transform,
    bbox: Option<[f32; 4]>,
    region: (i32, i32, i32, i32),
    clip: Option<&tiny_skia::Mask>,
    alpha: f32,
    rules: [crate::overprint::ComponentRule; 4],
    (spot_planes, spot_count): (&[usize], usize),
    buf: &mut crate::cmyk_buffer::CmykBuffer,
    meter: MeshMeter<'_>,
) -> Option<usize> {
    // Deposit only when EVERY spot the shading names has a plane — the
    // all-or-nothing rule `overprint::resolve_spot_planes` states.
    let deposit = !spot_planes.is_empty() && spot_planes.len() == spot_count;
    match mesh.colorants {
        MeshColorants::None => return None,
        MeshColorants::Parametric => {
            if !ramp.is_some_and(ColorRamp::has_colorants) {
                return None;
            }
        }
        MeshColorants::Vertex => {}
    }

    #[allow(clippy::cast_possible_wrap)]
    let (scratch, ox, oy) = reduced::rasterise(
        mesh,
        ramp,
        to_target,
        region,
        (buf.width() as i32, buf.height() as i32),
        (true, deposit),
        meter,
    )?;
    if scratch.empty {
        return Some(0);
    }
    let ink = scratch.ink.as_ref()?;

    let sw = scratch.rgba.width() as usize;
    let pixels = scratch.rgba.pixels();
    #[allow(clippy::cast_sign_loss)]
    let (ox_u, oy_u) = (ox.max(0) as u32, oy.max(0) as u32);
    let region_u = (
        ox_u,
        oy_u,
        ox_u + scratch.rgba.width(),
        oy_u + scratch.rgba.height(),
    );
    let dst_w = buf.width() as usize;

    // Everything `composite` does — /BBox, the clip, the alpha — is done
    // HERE, per pixel, inside the closure the buffer drives. `sample`
    // answers the covered scratch index and its coverage; the two
    // composites below differ only in what they read at that index.
    let sample = |x: u32, y: u32| -> Option<(usize, f32)> {
        let (sx, sy) = ((x - ox_u) as usize, (y - oy_u) as usize);
        let idx = sy * sw + sx;
        // `rgba`'s alpha is the sole occupancy authority — see [`Scratch`].
        if pixels.get(idx)?.alpha() == 0 {
            return None;
        }
        if let Some([bx0, by0, bx1, by1]) = bbox {
            #[allow(clippy::cast_precision_loss)]
            let mut pt = tiny_skia::Point::from_xy(x as f32 + 0.5, y as f32 + 0.5);
            to_target.map_point(&mut pt);
            if pt.x < bx0.min(bx1)
                || pt.x > bx0.max(bx1)
                || pt.y < by0.min(by1)
                || pt.y > by0.max(by1)
            {
                return None;
            }
        }
        let coverage = match clip {
            Some(mask) => f32::from(*mask.data().get(y as usize * dst_w + x as usize)?) / 255.0,
            None => 1.0,
        };
        if coverage <= 0.0 {
            return None;
        }
        Some((idx, coverage))
    };
    let changed = match scratch.spots.as_ref() {
        Some(spots) => buf.composite_overprint_varying_spots(region_u, rules, alpha, |x, y| {
            let (idx, coverage) = sample(x, y)?;
            let tints = spots.get(idx)?;
            let mut s: [Option<f32>; MAX_SPOTS] = [None; MAX_SPOTS];
            for (plane, tint) in spot_planes.iter().zip(tints) {
                if let Some(slot) = s.get_mut(*plane) {
                    *slot = Some(*tint);
                }
            }
            Some((*ink.get(idx)?, s, coverage))
        }),
        None => buf.composite_overprint_varying(region_u, rules, alpha, |x, y| {
            let (idx, coverage) = sample(x, y)?;
            Some((*ink.get(idx)?, coverage))
        }),
    };
    Some(changed as usize)
}

/// Rasterise the mesh into a [`Scratch`], returning it with its device
/// origin.
///
/// Shared verbatim by [`paint`] and [`paint_cmyk`] — **the geometry is not
/// duplicated for the two destinations**, which is the property that stops
/// an ink render and an sRGB render of the same mesh disagreeing about
/// where the mesh *is* as well as what colour it is. Only the composite
/// step differs.
///
/// Returns `None` if the transform is not invertible (the geometry has no
/// area on the page) or the scratch could not be allocated. A zero-width
/// scratch means the clipped region was empty, which is "painted nothing"
/// rather than a failure and is reported as such by both callers.
///
/// Stops at the first triangle or patch `meter` refuses, leaving the rest of
/// the mesh undrawn.
#[allow(clippy::cast_possible_wrap, clippy::cast_sign_loss)]
pub(super) fn rasterise(
    mesh: &Mesh,
    ramp: Option<&ColorRamp>,
    to_target: tiny_skia::Transform,
    region: (i32, i32, i32, i32),
    dst: (i32, i32),
    (want_ink, want_spots): (bool, bool),
    meter: MeshMeter<'_>,
) -> Option<(Scratch, i32, i32)> {
    let to_device = to_target.invert()?;

    // Clamp the paint area to the destination. Everything below is in
    // device pixels relative to (ox, oy).
    let (x_lo, y_lo, x_hi, y_hi) = region;
    let ox = x_lo.max(0);
    let oy = y_lo.max(0);
    let x_hi = x_hi.min(dst.0);
    let y_hi = y_hi.min(dst.1);
    if x_hi <= ox || y_hi <= oy {
        // Flagged rather than signalled by a zero-sized pixmap, because
        // `tiny_skia::Pixmap::new(0, 0)` returns `None` and would be
        // indistinguishable from an allocation failure — "the clip left
        // nothing to draw" and "the machine is out of memory" are opposite
        // outcomes and must not share a representation.
        return Some((
            Scratch {
                rgba: tiny_skia::Pixmap::new(1, 1)?,
                ink: None,
                spots: None,
                empty: true,
            },
            ox,
            oy,
        ));
    }
    let (sw, sh) = ((x_hi - ox) as u32, (y_hi - oy) as u32);
    let mut scratch = Scratch {
        empty: false,
        rgba: tiny_skia::Pixmap::new(sw, sh)?,
        ink: if want_ink {
            let n = (sw as usize).checked_mul(sh as usize)?;
            let mut v: Vec<[f32; 4]> = Vec::new();
            // `try_reserve` rather than `vec![]`, for the same reason
            // `CmykBuffer::try_planes` uses it: a mesh's clipped region is
            // attacker-influenced, and an allocation failure here must be a
            // refusal the caller can disclose, not an abort.
            v.try_reserve_exact(n).ok()?;
            v.resize(n, [0.0; 4]);
            Some(v)
        } else {
            None
        },
        spots: if want_ink && want_spots {
            let n = (sw as usize).checked_mul(sh as usize)?;
            let mut v: Vec<[f32; MAX_SPOTS]> = Vec::new();
            v.try_reserve_exact(n).ok()?;
            v.resize(n, [0.0; MAX_SPOTS]);
            Some(v)
        } else {
            None
        },
    };

    #[allow(clippy::cast_possible_wrap)] // a pixmap's side fits i32
    let dims = (sw as i32, sh as i32);
    walk::walk(mesh, to_device, meter, |dev, shade| {
        match walk::setup(dev, (ox, oy), dims, meter) {
            walk::Step::Skip => true,
            walk::Step::Stop => false,
            walk::Step::Fill(set) => {
                fill_triangle(&mut scratch, (ox, oy), &set, shade, ramp);
                true
            }
        }
    });

    Some((scratch, ox, oy))
}

/// Apply a transform to a bare `[x, y]`.
pub(crate) fn map(t: tiny_skia::Transform, p: [f32; 2]) -> [f32; 2] {
    let mut pt = tiny_skia::Point::from_xy(p[0], p[1]);
    t.map_point(&mut pt);
    [pt.x, pt.y]
}

/// Scan-convert one triangle into the scratch, opaquely.
///
/// # The fill rule, and why it is inclusive on every edge
///
/// A pixel centre is inside when all three barycentric weights have the
/// same sign as the triangle's own signed area — i.e. `>= 0` after
/// normalising by that area. That is **inclusive on all three edges**, so a
/// pixel exactly on a shared edge is claimed by *both* neighbouring
/// triangles.
///
/// A half-open ("top-left") rule would claim it exactly once, which is what
/// a general rasteriser wants. Here the opposite is correct, and the reason
/// is specific: the two triangles carry the **same interpolated colour**
/// along their shared edge, so double-claiming is invisible, while
/// *under*-claiming leaves a one-pixel transparent crack — and a lattice of
/// cracks through a gradient reads as a broken renderer. Double-writing is
/// harmless here only because this writes **opaquely into a scratch**; it
/// would not be harmless writing into the destination, which is the other
/// half of why [`paint`] uses a scratch.
///
/// The products are unfused so the graphics card repeats them exactly.
fn fill_triangle(
    scratch: &mut Scratch,
    origin: (i32, i32),
    set: &walk::Setup,
    shade: [Shade; 3],
    ramp: Option<&ColorRamp>,
) {
    fill_span(scratch, origin, set, scan(set, origin), shade, ramp);
}

/// The part of `set.span` whose pixel centres can pass [`fill_span`]'s
/// tests: the bounds of the triangle grown by its crack margin.
///
/// The margin test accepts `w_i >= margin_i` for all three weights, a
/// triangle whose corners are the weight vectors with two entries at their
/// floor. Each corner is mapped back to device space through the same
/// edge vectors the test uses, then padded by a quarter pixel plus a bound
/// on the test's f32 rounding, so no pixel the full span would paint is
/// left out. Where the grown triangle is not finite the full span stands.
fn scan(set: &walk::Setup, (ox, oy): (i32, i32)) -> (i32, i32, i32, i32) {
    let [v0, v1, v2] = set.dev;
    let [t0, t1, t2] = set.margin;
    let e1 = [v1[0] - v0[0], v1[1] - v0[1]];
    let e2 = [v2[0] - v0[0], v2[1] - v0[1]];
    let at = |a: f32, b: f32| [v0[0] + a * e1[0] + b * e2[0], v0[1] + a * e1[1] + b * e2[1]];
    let corners = [at(t1, t2), at(1.0 - t0 - t2, t2), at(t1, 1.0 - t0 - t1)];
    let longest = e1[0]
        .hypot(e1[1])
        .max(e2[0].hypot(e2[1]))
        .max((v2[0] - v1[0]).hypot(v2[1] - v1[1]));
    let pad = 0.25 + 1e-6 * (longest + 2.0) * longest * longest * set.inv_area.abs();
    let (mut lo, mut hi) = ([f32::INFINITY; 2], [f32::NEG_INFINITY; 2]);
    for c in corners.iter().chain(&set.dev) {
        lo = [lo[0].min(c[0]), lo[1].min(c[1])];
        hi = [hi[0].max(c[0]), hi[1].max(c[1])];
    }
    if !lo.iter().chain(&hi).chain([&pad]).all(|v| v.is_finite()) {
        return set.span;
    }
    // Pixel `p` (scratch-local) has its centre at `p + origin + 0.5`.
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // device pixels
    let first = |lo: f32, o: i32| (lo - pad - o as f32 - 0.5).ceil() as i32;
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    let past = |hi: f32, o: i32| ((hi + pad - o as f32 - 0.5).floor() as i32).saturating_add(1);
    let (lo_x, hi_x, lo_y, hi_y) = set.span;
    (
        lo_x.max(first(lo[0], ox)),
        hi_x.min(past(hi[0], ox)),
        lo_y.max(first(lo[1], oy)),
        hi_y.min(past(hi[1], oy)),
    )
}

/// The barycentric weights of device point `(cx, cy)` in `set`.
fn weights(set: &walk::Setup, cx: f32, cy: f32) -> [f32; 3] {
    let [[x0, y0], [x1, y1], [x2, y2]] = set.dev;
    let w1 = ((cx - x0) * (y2 - y0) - (cy - y0) * (x2 - x0)) * set.inv_area;
    let w2 = ((x1 - x0) * (cy - y0) - (y1 - y0) * (cx - x0)) * set.inv_area;
    [1.0 - w1 - w2, w1, w2]
}

/// Fill the pixels of `span` that `set` covers, or that lie within its
/// crack margin and nothing has painted yet.
fn fill_span(
    scratch: &mut Scratch,
    (ox, oy): (i32, i32),
    set: &walk::Setup,
    (lo_x, hi_x, lo_y, hi_y): (i32, i32, i32, i32),
    shade: [Shade; 3],
    ramp: Option<&ColorRamp>,
) {
    let [t0, t1, t2] = set.margin;
    for py in lo_y..hi_y {
        let cy = (py + oy) as f32 + 0.5;
        for px in lo_x..hi_x {
            let cx = (px + ox) as f32 + 0.5;
            // Barycentric weights, normalised by the signed area so the
            // test is orientation-agnostic (MSH-N5 again: nothing gives a
            // mesh triangle a facing).
            let [w0, w1, w2] = weights(set, cx, cy);
            #[allow(clippy::cast_sign_loss)]
            let idx = (py as usize) * (scratch.rgba.width() as usize) + (px as usize);
            // Exact coverage first. The margin is consulted only when the
            // exact test says no AND nothing has painted this pixel -- see
            // CRACK_MARGIN_PX for why the unconditional form was wrong.
            if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                let in_margin = w0 >= t0 && w1 >= t1 && w2 >= t2;
                if !in_margin
                    || scratch
                        .rgba
                        .pixels()
                        .get(idx)
                        .is_none_or(|p| p.alpha() != 0)
                {
                    continue;
                }
            }
            // MSH-A2: linear (barycentric) interpolation. The standard
            // permits linear or nonlinear and requires neither; this is
            // pdfcer's choice and is what "Gouraud" names.
            let shaded = interpolate(shade, [w0, w1, w2]);
            let Some(rgb) = shaded.resolve(ramp) else {
                continue;
            };
            let to8 = |v: f32| -> u8 {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                {
                    (v.clamp(0.0, 1.0) * 255.0).round() as u8
                }
            };
            // Opaque, so premultiplied and straight agree and the
            // `from_rgba` invariant (channel <= alpha) cannot be violated
            // by independent rounding — the failure mode `paint_region`
            // documents for the analytic path.
            if let Some(c) =
                tiny_skia::PremultipliedColorU8::from_rgba(to8(rgb.r), to8(rgb.g), to8(rgb.b), 255)
                && let Some(px) = scratch.rgba.pixels_mut().get_mut(idx)
            {
                *px = c;
                // The ink plane is written INSIDE the same `if`, keyed on
                // the same `idx`, so a pixel is never marked painted in one
                // plane and not the other. `alpha != 0` in `rgba` is the
                // single authority on coverage for BOTH composites -- the
                // ink plane deliberately carries no occupancy of its own,
                // because two occupancy tests are two things that can
                // disagree.
                if let Some(spots) = scratch.spots.as_mut() {
                    if let Some((process, tints)) = shaded.resolve_authored(ramp)
                        && let Some(ink) = scratch.ink.as_mut()
                        && let Some(slot) = ink.get_mut(idx)
                        && let Some(spot_slot) = spots.get_mut(idx)
                    {
                        *slot = process;
                        *spot_slot = tints;
                    }
                } else if let Some(ink) = scratch.ink.as_mut()
                    && let Some(c) = shaded.resolve_cmyk(ramp)
                    && let Some(slot) = ink.get_mut(idx)
                {
                    *slot = c;
                }
            }
        }
    }
}

/// The two-plane rasterisation target.
///
/// # Why the ink plane is a sidecar rather than a replacement
///
/// Everything the mesh rasteriser does that is *hard* — the crack margin,
/// the fold-over ordering of `MSH32`, the "has this pixel been claimed yet"
/// test — reads **only the alpha channel**, never the colour. So the ink
/// path does not need its own rasteriser: it needs the same one, writing a
/// second value at the same index.
///
/// Keeping `rgba` authoritative for occupancy means the ink composite and
/// the sRGB composite cover **exactly** the same pixels by construction,
/// rather than by two implementations agreeing. If the ink plane carried
/// its own occupancy flag, a mesh with a ramp hole would paint a pixel in
/// one plane and not the other, and which one you got would depend on the
/// destination — a difference nobody would look for.
///
/// # Cost
///
/// 16 bytes per pixel of the shading's clipped region, allocated **only**
/// when a subtractive destination asked for it. An additive page allocates
/// exactly what it did before this existed.
pub(super) struct Scratch {
    /// Colour and, in its alpha, the sole record of which pixels the mesh
    /// covered.
    pub(super) rgba: tiny_skia::Pixmap,
    /// Authored colorants at the same indices. `None` when the destination
    /// composites in sRGB and the plane would never be read.
    pub(super) ink: Option<Vec<[f32; 4]>>,
    /// Authored spot tints at the same indices, present only when the paint
    /// deposits spots into planes (`Pass 393.0`); `ink` then holds the
    /// authored PROCESS tints rather than the flattened colorants.
    pub(super) spots: Option<Vec<[f32; MAX_SPOTS]>>,
    /// The clipped region had no area, so `rgba` is a placeholder and must
    /// not be composited. Distinct from a failed allocation, which is
    /// `None` from [`rasterise`] — see the comment at the flag's only
    /// assignment.
    pub(super) empty: bool,
}

/// Barycentric interpolation of three shades.
fn interpolate(shade: [Shade; 3], w: [f32; 3]) -> Shade {
    match shade {
        [Shade::Rgb(a), Shade::Rgb(b), Shade::Rgb(c)] => Shade::Rgb(Rgb {
            r: bary(w, a.r, b.r, c.r),
            g: bary(w, a.g, b.g, c.g),
            b: bary(w, a.b, b.b, c.b),
        }),
        [
            Shade::Ink { rgb: ra, cmyk: ca },
            Shade::Ink { rgb: rb, cmyk: cb },
            Shade::Ink { rgb: rc, cmyk: cc },
        ] => Shade::Ink {
            rgb: Rgb {
                r: bary(w, ra.r, rb.r, rc.r),
                g: bary(w, ra.g, rb.g, rc.g),
                b: bary(w, ra.b, rb.b, rc.b),
            },
            cmyk: [
                w[0].mul_add(ca[0], w[1].mul_add(cb[0], w[2] * cc[0])),
                w[0].mul_add(ca[1], w[1].mul_add(cb[1], w[2] * cc[1])),
                w[0].mul_add(ca[2], w[1].mul_add(cb[2], w[2] * cc[2])),
                w[0].mul_add(ca[3], w[1].mul_add(cb[3], w[2] * cc[3])),
            ],
        },
        [
            Shade::Spot {
                rgb: ra,
                cmyk: ca,
                process: pa,
                spots: sa,
            },
            Shade::Spot {
                rgb: rb,
                cmyk: cb,
                process: pb,
                spots: sb,
            },
            Shade::Spot {
                rgb: rc,
                cmyk: cc,
                process: pc,
                spots: sc,
            },
        ] => Shade::Spot {
            rgb: Rgb {
                r: bary(w, ra.r, rb.r, rc.r),
                g: bary(w, ra.g, rb.g, rc.g),
                b: bary(w, ra.b, rb.b, rc.b),
            },
            cmyk: bary_n(w, ca, cb, cc),
            process: bary_n(w, pa, pb, pc),
            spots: bary_n(w, sa, sb, sc),
        },
        [
            Shade::Parametric(a),
            Shade::Parametric(b),
            Shade::Parametric(c),
        ] => Shade::Parametric(bary(w, a, b, c)),
        [a, _, _] => a,
    }
}

/// `w`'s weighted sum, unfused so the graphics card repeats it exactly.
pub(crate) fn bary(w: [f32; 3], a: f32, b: f32, c: f32) -> f32 {
    w[0] * a + (w[1] * b + w[2] * c)
}

/// Composite the finished scratch onto the destination, once.
///
/// This is where `alpha`, the clip mask and `/BBox` are applied — all three
/// **after** the mesh has been flattened, which is what stops a shared edge
/// being blended twice. `/BBox` is tested by mapping each destination pixel
/// back into target space, matching what [`crate::shading`]'s analytic path
/// does and honouring `MSH-A5`: `/BBox` **clips**, it does not cause
/// geometry to be discarded at parse time.
#[allow(clippy::too_many_arguments)]
fn composite<T: crate::shading::target::ShadeTarget>(
    scratch: &tiny_skia::Pixmap,
    ox: i32,
    oy: i32,
    to_target: tiny_skia::Transform,
    bbox: Option<[f32; 4]>,
    clip: Option<&tiny_skia::Mask>,
    alpha: f32,
    pixmap: &mut T,
) -> usize {
    let alpha = alpha.clamp(0.0, 1.0);
    if alpha <= 0.0 {
        return 0;
    }
    let dst_w = pixmap.size().0 as usize;
    let sw = scratch.width() as usize;
    let sh = scratch.height() as usize;
    let mut painted = 0usize;

    for sy in 0..sh {
        for sx in 0..sw {
            let Some(&src) = scratch.pixels().get(sy * sw + sx) else {
                continue;
            };
            if src.alpha() == 0 {
                continue;
            }
            #[allow(clippy::cast_possible_wrap)]
            let (dx, dy) = (ox + sx as i32, oy + sy as i32);
            #[allow(clippy::cast_sign_loss)]
            let didx = (dy as usize) * dst_w + (dx as usize);

            if let Some([bx0, by0, bx1, by1]) = bbox {
                let mut pt = tiny_skia::Point::from_xy(dx as f32 + 0.5, dy as f32 + 0.5);
                to_target.map_point(&mut pt);
                if pt.x < bx0.min(bx1)
                    || pt.x > bx0.max(bx1)
                    || pt.y < by0.min(by1)
                    || pt.y > by0.max(by1)
                {
                    continue;
                }
            }

            let coverage = match clip {
                Some(mask) => mask.data().get(didx).map_or(0.0, |&m| f32::from(m) / 255.0),
                None => 1.0,
            };
            let a = alpha * coverage;
            if a <= 0.0 {
                continue;
            }

            // A byte source: each term is `src·a` (`target::over_pixel`).
            let p = [src.red(), src.green(), src.blue()].map(|c| f32::from(c) * a);
            painted += usize::from(pixmap.over(didx, p, a));
        }
    }
    painted
}

#[cfg(test)]
mod tests {
    use super::{scan, walk, weights};
    use crate::page_budget::{MeshMeter, PageBudget};

    /// No pixel centre the margin test accepts lies outside [`scan`], for
    /// triangles from wide to slivers a hair off collinear.
    #[test]
    fn scan_keeps_every_pixel_the_margin_test_accepts() {
        let mut state = 0x2545_f491_4f6c_dd1d_u64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            #[allow(clippy::cast_precision_loss)]
            let unit = (state >> 40) as f32 / (1u64 << 24) as f32;
            unit
        };
        let dry = PageBudget::default();
        let meter = MeshMeter::new(&dry, u64::MAX);
        let (origin, dims) = ((-3, 5), (96, 96));
        let mut checked = 0u32;
        for i in 0..20_000 {
            let size = [0.3f32, 4.0, 40.0, 110.0]
                .get(i % 4)
                .copied()
                .unwrap_or(1.0);
            let a = [next() * size - 8.0, next() * size + 2.0];
            let b = [next() * size - 8.0, next() * size + 2.0];
            let lean = if i % 3 == 0 { 1e-3 * next() } else { next() };
            let c = [
                a[0] + (b[0] - a[0]) * next() + lean * size,
                a[1] + (b[1] - a[1]) * next() - lean * size,
            ];
            let walk::Step::Fill(set) = walk::setup([a, b, c], origin, dims, meter) else {
                continue;
            };
            let (lo_x, hi_x, lo_y, hi_y) = scan(&set, origin);
            let (sx0, sx1, sy0, sy1) = set.span;
            for py in sy0..sy1 {
                for px in sx0..sx1 {
                    #[allow(clippy::cast_precision_loss)]
                    let [w0, w1, w2] = weights(
                        &set,
                        (px + origin.0) as f32 + 0.5,
                        (py + origin.1) as f32 + 0.5,
                    );
                    let [t0, t1, t2] = set.margin;
                    if w0 >= t0 && w1 >= t1 && w2 >= t2 {
                        checked += 1;
                        assert!(
                            (lo_x..hi_x).contains(&px) && (lo_y..hi_y).contains(&py),
                            "pixel ({px}, {py}) of {:?} outside {:?}",
                            set.dev,
                            (lo_x, hi_x, lo_y, hi_y)
                        );
                    }
                }
            }
        }
        assert!(checked > 100_000, "only {checked} pixels exercised");
    }
}
