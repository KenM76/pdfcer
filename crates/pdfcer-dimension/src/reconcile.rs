//! A ce dimension's stored geometry checked against its annotation.
//!
//! A writer sharing the sidecar layout (`/PieceInfo /PCft_Measure`) does not
//! refresh `/A /B` or `/Points` when the annotation is moved or reshaped, so
//! the annotation's `/L` (ISO 32000-2 §12.5.6.7) or `/Vertices` (§12.5.6.9)
//! is then the truth. pdfcer keeps both in step, so for its own files this
//! answers `None` and the stored geometry stands.

use pdfcer_geom::geometry::{Matrix, Point};
use pdfcer_model::object::{Dict, Object};

use super::DimensionKind;
use super::group::transform_kind;

/// Differences below this many points are writer rounding, not a move.
const TOLERANCE: f64 = 0.01;

/// The geometry `kind` should have, given its annotation `annot`, when the
/// two disagree; `None` when they agree, when `annot` is not the subtype the
/// kind writes, or when its geometry key is missing or unreadable.
///
/// - **Linear**: pdfcer writes `/L` as the dimension line's ends, which sit
///   off the picked points by the standoff. A rigid move (both lengths equal)
///   maps the whole kind by the rotation and translation that carries the
///   stored line onto `/L`. A reshape moves each picked point with its end of
///   the line, which is exact for a writer whose `/L` is the picked points.
/// - **Perimeter**: `/Vertices` is exactly the picked vertices, so it
///   replaces them, count included.
pub(crate) fn reconciled_kind(kind: &DimensionKind, annot: &Dict) -> Option<DimensionKind> {
    match kind {
        DimensionKind::Linear { a, b, .. } => {
            subtype_is(annot, &[b"Line"])?;
            let &[x0, y0, x1, y1] = numbers(annot.get(b"L")?)?.as_slice() else {
                return None;
            };
            let (l0, l1) = (Point::new(x0, y0), Point::new(x1, y1));
            let (e0, e1, _, _) = kind.linear_geometry()?;
            if near(e0, l0) && near(e1, l1) {
                return None;
            }
            let (le, ll) = (e0.distance(e1), l0.distance(l1));
            if le > TOLERANCE && (le - ll).abs() <= TOLERANCE {
                let turn = (l1.y - l0.y).atan2(l1.x - l0.x) - (e1.y - e0.y).atan2(e1.x - e0.x);
                let (sin, cos) = turn.sin_cos();
                // Rotate about e0, then carry e0 onto l0.
                let m = Matrix::new(
                    cos,
                    sin,
                    -sin,
                    cos,
                    l0.x - (cos * e0.x - sin * e0.y),
                    l0.y - (sin * e0.x + cos * e0.y),
                );
                return Some(transform_kind(kind, m));
            }
            let mut moved = kind.clone();
            if let DimensionKind::Linear { a: ma, b: mb, .. } = &mut moved {
                *ma = Point::new(a.x + l0.x - e0.x, a.y + l0.y - e0.y);
                *mb = Point::new(b.x + l1.x - e1.x, b.y + l1.y - e1.y);
            }
            Some(moved)
        }
        DimensionKind::Perimeter { points, .. } => {
            subtype_is(annot, &[b"Polygon", b"PolyLine"])?;
            let v = numbers(annot.get(b"Vertices")?)?;
            if v.len() < 4 || v.len() % 2 != 0 {
                return None;
            }
            let read: Vec<Point> = v
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&[x, y]| Point::new(x, y))
                .collect();
            if read.len() == points.len() && read.iter().zip(points).all(|(r, p)| near(*r, *p)) {
                return None;
            }
            let mut moved = kind.clone();
            if let DimensionKind::Perimeter { points: mp, .. } = &mut moved {
                *mp = read;
            }
            Some(moved)
        }
        _ => None,
    }
}

fn subtype_is(annot: &Dict, any: &[&[u8]]) -> Option<()> {
    let Some(Object::Name(n)) = annot.get(b"Subtype") else {
        return None;
    };
    any.contains(&n.as_bytes()).then_some(())
}

/// A direct array of finite numbers; `None` if any element is not one.
fn numbers(obj: &Object) -> Option<Vec<f64>> {
    obj.as_array()?
        .iter()
        .map(|o| {
            o.as_number()
                .filter(|v| super::sidecar::usable_page_value(*v))
        })
        .collect()
}

fn near(p: Point, q: Point) -> bool {
    (p.x - q.x).abs() <= TOLERANCE && (p.y - q.y).abs() <= TOLERANCE
}

/// Apply [`reconciled_kind`] to every record in `model` whose annotation
/// `annot` resolves to a dictionary, then
/// [`super::own_measure::adopt_own_measures`].
#[doc(hidden)] // workspace-internal: pdfcer-core's edit session, not API
pub fn reconcile_model(
    model: &mut super::DimensionModel,
    annot: impl Fn(pdfcer_model::object::ObjId) -> Option<Dict>,
) {
    super::own_measure::adopt_own_measures(model, &annot);
    let ids: Vec<_> = model.dimensions().iter().map(|r| r.id).collect();
    for id in ids {
        let Some(record) = model.dimension_mut(id) else {
            continue;
        };
        if let Some(kind) = record
            .annot
            .and_then(&annot)
            .and_then(|a| reconciled_kind(&record.kind, &a))
        {
            record.kind = kind;
        }
    }
}
