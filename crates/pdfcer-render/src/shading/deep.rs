//! A shading laid relative to an origin near the raster, for a deep-zoom
//! paint ([`Mat64::needs_precise_paths`]).
//!
//! Every position a shading carries (`/Coords`, `/Matrix`, `/BBox`, a
//! mesh's vertices) is re-read from its dictionary in `f64` and stored
//! relative to the shading-space preimage of device pixel `(0, 0)`, the
//! origin [`crate::deep_zoom`] lays paths against. Axial and radial
//! parameters (§8.7.4.5.3, §8.7.4.5.4) and a mesh's geometry (§8.7.4.5.5–.8)
//! are unchanged by a translation of shading space; a type 1 shading's
//! `/Matrix` absorbs it (§8.7.4.5.2). Without this, a shading boundary is
//! placed to `f32` precision of its page coordinate, `1.2e-4 pt` near
//! 2300 pt.

use super::{Geometry, Shading, components, num, uint};
use crate::gstate::Mat64;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Object};
use pdfcer_model::source::ObjectSource;
use pdfcer_model::view::DocumentView;
use std::sync::Arc;

/// What a shading was loaded from, to re-read its positions in `f64`.
pub(crate) struct Source<'a, 'b> {
    pub(crate) doc: &'a DocumentView<'b>,
    pub(crate) obj: &'a Object,
    pub(crate) policy: crate::font::RenderPolicy<'a>,
    pub(crate) bridges: &'a crate::icc::ColorBridges,
}

/// `shading` re-expressed relative to the shading-space point `to_device`
/// maps to pixel `(0, 0)`, and the device → shifted-space transform, when
/// `to_device` (shading space → device) needs the deep route. `None` at
/// ordinary zoom, or when a position cannot be re-read, in which case the
/// caller paints the shading as loaded.
pub(crate) fn rebased(
    shading: &Shading,
    src: &Source<'_, '_>,
    to_device: Mat64,
) -> Option<(Shading, tiny_skia::Transform)> {
    if !to_device.needs_precise_paths() {
        return None;
    }
    let (ox, oy) = crate::deep_zoom::pixmap_origin(to_device)?;
    let resolved = src.doc.resolve(src.obj);
    let (dict, stream) = match resolved {
        Object::Dict(d) => (d, None),
        Object::Stream(s) => (&s.dict, Some(s)),
        _ => return None,
    };
    let mut out = shading.clone();
    out.geometry = shifted_geometry(&shading.geometry, src.doc, dict, (ox, oy))?;
    if let Geometry::FunctionBased { .. } = shading.geometry {
        let [a, b, c, d, e, f] =
            array64::<6>(src.doc, dict, b"Matrix").unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
        let m = Mat64::from_row(a, b, c, d, e - ox, f - oy);
        out.grid = match shading.grid.as_deref() {
            Some(g) => Some(Arc::new(g.with_matrix(m)?)),
            None => None,
        };
    }
    if shading.bbox.is_some() {
        let [x0, y0, x1, y1] = array64::<4>(src.doc, dict, b"BBox")?;
        out.bbox = Some(narrow([x0 - ox, y0 - oy, x1 - ox, y1 - oy]));
    }
    if let Some(mesh) = shading.mesh.as_deref() {
        let data = src.doc.decoded_stream(stream?).ok()?;
        let shifted = shifted_mesh(mesh, shading, src, dict, &data, (ox, oy))?;
        out.mesh = Some(Arc::new(shifted));
    }
    let shift = Mat64::from_row(1.0, 0.0, 0.0, 1.0, ox, oy);
    let to_target = shift.post_concat(to_device).invert()?.to_f32();
    Some((out, to_target))
}

/// `geometry` with its positions read from `dict` in `f64`, less `origin`.
fn shifted_geometry(
    geometry: &Geometry,
    doc: &DocumentView<'_>,
    dict: &Dict,
    (ox, oy): (f64, f64),
) -> Option<Geometry> {
    Some(match *geometry {
        Geometry::Axial { domain, extend, .. } => {
            let [x0, y0, x1, y1] = array64::<4>(doc, dict, b"Coords")?;
            Geometry::Axial {
                coords: narrow([x0 - ox, y0 - oy, x1 - ox, y1 - oy]),
                domain,
                extend,
            }
        }
        Geometry::Radial { domain, extend, .. } => {
            let [x0, y0, r0, x1, y1, r1] = array64::<6>(doc, dict, b"Coords")?;
            Geometry::Radial {
                coords: narrow([x0 - ox, y0 - oy, r0, x1 - ox, y1 - oy, r1]),
                domain,
                extend,
            }
        }
        Geometry::FunctionBased { domain, .. } => {
            let [a, b, c, d, e, f] =
                array64::<6>(doc, dict, b"Matrix").unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
            Geometry::FunctionBased {
                domain,
                matrix: narrow([a, b, c, d, e - ox, f - oy]),
            }
        }
        Geometry::Mesh { shading_type } => Geometry::Mesh { shading_type },
    })
}

/// `mesh` decoded again from `data` with every coordinate relative to
/// `origin`; the colours decode exactly as they did at load.
fn shifted_mesh(
    mesh: &crate::mesh::Mesh,
    shading: &Shading,
    src: &Source<'_, '_>,
    dict: &Dict,
    data: &[u8],
    (ox, oy): (f64, f64),
) -> Option<crate::mesh::Mesh> {
    let doc = src.doc;
    let decode = components(doc, dict, b"Decode")?;
    let [x0, x1, y0, y1] = array64_prefix::<4>(doc, dict, b"Decode")?;
    let input = crate::mesh::ParseInput {
        shading_type: mesh.shading_type,
        data,
        decode: Some(&decode),
        bits_per_coordinate: uint(doc, dict, b"BitsPerCoordinate"),
        bits_per_component: uint(doc, dict, b"BitsPerComponent"),
        bits_per_flag: uint(doc, dict, b"BitsPerFlag"),
        vertices_per_row: uint(doc, dict, b"VerticesPerRow"),
        space: &shading.color_space,
        bridges: src.bridges,
        parametric: shading.function.is_some(),
        patch_padding: src.policy.mesh_patch_padding,
        intent: src.policy.cmyk_intent,
        limits: src.policy.limits,
        memory_budget: src.policy.decode_limits.memory_budget,
    };
    let shift = crate::mesh::CoordShift {
        ranges: [[x0, x1], [y0, y1]],
        origin: [ox, oy],
    };
    // The load already disclosed every colour note this decode can raise.
    let mut quiet = crate::color::ColorDiagnostics::default();
    crate::mesh::parse_shifted(&input, Some(shift), &mut quiet).ok()
}

/// A numeric array entry of exactly `N` numbers, in `f64`.
fn array64<const N: usize>(doc: &DocumentView<'_>, dict: &Dict, key: &[u8]) -> Option<[f64; N]> {
    let items = doc.resolve(dict.get(key)?).as_array()?;
    (items.len() == N).then_some(())?;
    array64_prefix::<N>(doc, dict, key)
}

/// The first `N` numbers of an array entry, in `f64`.
fn array64_prefix<const N: usize>(
    doc: &DocumentView<'_>,
    dict: &Dict,
    key: &[u8],
) -> Option<[f64; N]> {
    let items = doc.resolve(dict.get(key)?).as_array()?;
    let mut out = [0.0; N];
    for (slot, item) in out.iter_mut().zip(items) {
        *slot = num(doc, item)?;
    }
    (items.len() >= N).then_some(out)
}

#[allow(clippy::cast_possible_truncation)] // after the cancellation
fn narrow<const N: usize>(v: [f64; N]) -> [f32; N] {
    v.map(|x| x as f32)
}
