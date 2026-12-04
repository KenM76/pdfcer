//! Centre lines and centre marks read from the annotation's own
//! `/PCMeasureKind`, for a file with no sidecar record naming them.
//!
//! | Kind | Annotation | Geometry |
//! |---|---|---|
//! | [`CENTRE_LINE`](crate::centre_form::CENTRE_LINE) | `/Line` | `/L`, the line's ends |
//! | [`CENTRE_MARK`](crate::centre_form::CENTRE_MARK) | `/Ink` | `/InkList`: the two arms (each through the centre, its first point at the arm's angle), then the extension strokes |
//!
//! A mark's radius is not stored, so the farthest point any stroke reaches
//! stands in for the rim (the arm's end for a bare cross).

use pdfcer_geom::geometry::Point;
use pdfcer_model::object::{Dict, Object};

use super::DimensionKind;
use super::annot_form::MEASURE_KIND_KEY;
use super::centre::CentreMarkSpec;
use super::fit::FitCircle;
use super::sidecar::usable_page_value;

/// `/PCMeasureKind` of a centre line.
pub const CENTRE_LINE: &[u8] = b"CentreLine";
/// `/PCMeasureKind` of a centre mark.
pub const CENTRE_MARK: &[u8] = b"CentreMark";

/// More strokes than this is not a centre mark.
const MAX_STROKES: usize = 2048;
/// More numbers in one stroke than this is not a centre mark.
const MAX_STROKE_NUMBERS: usize = 4096;
/// Shorter than this is a point, not a line or an arm.
const MIN_LENGTH: f64 = 1e-6;

/// Whether `subtype` and the `/PCMeasureKind` value `measure_kind` name a
/// centre form. Both are name bytes, already resolved.
#[must_use]
pub fn is_centre_form(subtype: &[u8], measure_kind: Option<&[u8]>) -> bool {
    matches!(
        (subtype, measure_kind),
        (b"Line", Some(CENTRE_LINE)) | (b"Ink", Some(CENTRE_MARK))
    )
}

/// The centre line or centre mark `annot` states through its
/// `/PCMeasureKind`; `None` for any other annotation or unreadable geometry
/// (a non-finite or short `/L`, a stroke that is not finite x/y pairs or has
/// no length, a first stroke that is not two points, or over 2048 strokes).
/// `deref` resolves an indirect value; direct ones are passed through.
#[must_use]
pub fn centre_form_kind(annot: &Dict, deref: impl Fn(&Object) -> Object) -> Option<DimensionKind> {
    let name = |key: &[u8]| match deref(annot.get(key)?) {
        Object::Name(n) => Some(n.as_bytes().to_vec()),
        _ => None,
    };
    let (subtype, kind) = (name(b"Subtype")?, name(MEASURE_KIND_KEY)?);
    if !is_centre_form(&subtype, Some(&kind)) {
        return None;
    }
    let numbers = |o: &Object| -> Option<Vec<f64>> {
        let arr = deref(o);
        let arr = arr.as_array()?;
        if arr.len() > MAX_STROKE_NUMBERS {
            return None;
        }
        arr.iter()
            .map(|v| deref(v).as_number().filter(|v| usable_page_value(*v)))
            .collect()
    };
    if kind == CENTRE_LINE {
        let &[x0, y0, x1, y1] = numbers(annot.get(b"L")?)?.as_slice() else {
            return None;
        };
        return centre_line([x0, y0, x1, y1]);
    }
    let list = deref(annot.get(b"InkList")?);
    let list = list.as_array()?;
    if list.len() > MAX_STROKES {
        return None;
    }
    let strokes: Vec<Vec<f64>> = list.iter().map(numbers).collect::<Option<_>>()?;
    centre_mark(&strokes)
}

/// A centre line from `/L`'s four numbers; `None` for a zero-length line.
fn centre_line([x0, y0, x1, y1]: [f64; 4]) -> Option<DimensionKind> {
    let (a, b) = (Point::new(x0, y0), Point::new(x1, y1));
    (a.distance(b) > MIN_LENGTH).then_some(DimensionKind::CentreLine { a, b })
}

/// A centre mark from its strokes, each a flat finite x/y list.
fn centre_mark(strokes: &[Vec<f64>]) -> Option<DimensionKind> {
    let &[x0, y0, x1, y1] = strokes.first()?.as_slice() else {
        return None;
    };
    let (p, q) = (Point::new(x0, y0), Point::new(x1, y1));
    let arm = p.distance(q) / 2.0;
    if arm <= MIN_LENGTH {
        return None;
    }
    let center = p.midpoint(q);
    let mut reach = arm;
    for s in strokes {
        let (pairs, odd) = s.as_chunks::<2>();
        let points: Vec<Point> = pairs.iter().map(|&[x, y]| Point::new(x, y)).collect();
        let first = *points.first()?;
        if !odd.is_empty() || points.iter().all(|pt| pt.distance(first) <= MIN_LENGTH) {
            return None;
        }
        reach = points
            .iter()
            .map(|pt| pt.distance(center))
            .fold(reach, f64::max);
    }
    let angle = (y0 - center.y).atan2(x0 - center.x).to_degrees();
    Some(DimensionKind::CentreMark {
        fit: FitCircle {
            center,
            radius: reach,
            residual: 0.0,
        },
        mark: CentreMarkSpec {
            extension_lines: strokes.len() > 2,
            angle,
        },
    })
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)] // test assertions and fixtures
mod tests {
    use super::*;
    use pdfcer_model::object::Name;

    fn nums(v: &[f64]) -> Object {
        Object::Array(v.iter().map(|&x| Object::Real(x)).collect())
    }

    fn annot(subtype: &[u8], kind: &[u8], key: &[u8], value: Object) -> Dict {
        let mut d = Dict::new();
        d.insert(Name::from(b"Subtype"), Object::Name(Name::from(subtype)));
        d.insert(Name::from(MEASURE_KIND_KEY), Object::Name(Name::from(kind)));
        d.insert(Name::from(key), value);
        d
    }

    fn mark(strokes: &[Vec<f64>]) -> Option<DimensionKind> {
        let ink = Object::Array(strokes.iter().map(|s| nums(s)).collect());
        centre_form_kind(&annot(b"Ink", CENTRE_MARK, b"InkList", ink), Clone::clone)
    }

    fn spec(k: Option<DimensionKind>) -> (FitCircle, CentreMarkSpec) {
        match k {
            Some(DimensionKind::CentreMark { fit, mark }) => (fit, mark),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_tagged_line_reads_as_a_centre_line() {
        let d = annot(
            b"Line",
            CENTRE_LINE,
            b"L",
            nums(&[100.0, 120.0, 300.0, 120.0]),
        );
        let want = DimensionKind::CentreLine {
            a: Point::new(100.0, 120.0),
            b: Point::new(300.0, 120.0),
        };
        assert_eq!(centre_form_kind(&d, Clone::clone), Some(want));
        let untagged = annot(b"Line", b"Other", b"L", nums(&[100.0, 120.0, 300.0, 120.0]));
        assert_eq!(centre_form_kind(&untagged, Clone::clone), None);
        let ink = annot(
            b"Ink",
            CENTRE_LINE,
            b"L",
            nums(&[100.0, 120.0, 300.0, 120.0]),
        );
        assert_eq!(centre_form_kind(&ink, Clone::clone), None);
    }

    #[test]
    fn a_tagged_ink_reads_as_a_bare_cross() {
        let (fit, m) = spec(mark(&[
            vec![205.0, 200.0, 195.0, 200.0],
            vec![200.0, 205.0, 200.0, 195.0],
        ]));
        assert_eq!(fit.center, Point::new(200.0, 200.0));
        assert!((fit.radius - 5.0).abs() < 1e-9);
        assert!(!m.extension_lines);
        assert!(m.angle.abs() < 1e-9);
        let (_, m) = spec(mark(&[
            vec![195.0, 200.0, 205.0, 200.0],
            vec![200.0, 195.0, 200.0, 205.0],
        ]));
        assert!((m.angle - 180.0).abs() < 1e-9);
    }

    #[test]
    fn a_turned_mark_reads_its_angle() {
        let ray = |deg: f64, r: f64| {
            let (s, c) = deg.to_radians().sin_cos();
            [200.0 + r * c, 200.0 + r * s]
        };
        let arm = |deg: f64| [ray(deg, 5.0), ray(deg + 180.0, 5.0)].concat();
        let (fit, m) = spec(mark(&[arm(30.0), arm(120.0)]));
        assert!((m.angle - 30.0).abs() < 1e-9);
        assert!((fit.center.x - 200.0).abs() < 1e-9 && (fit.center.y - 200.0).abs() < 1e-9);
    }

    #[test]
    fn extension_strokes_set_the_flag_and_the_rim_whole_or_dashed() {
        let arms = [
            vec![205.0, 200.0, 195.0, 200.0],
            vec![200.0, 205.0, 200.0, 195.0],
        ];
        let rays = |cut: usize| -> Vec<Vec<f64>> {
            let mut out = arms.to_vec();
            for (dx, dy) in [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)] {
                let step = 52.0 / cut as f64;
                for i in 0..cut {
                    let (a, b) = (8.0 + step * i as f64, 8.0 + step * (i as f64 + 0.6));
                    let b = if i + 1 == cut { 60.0 } else { b };
                    out.push(vec![
                        200.0 + dx * a,
                        200.0 + dy * a,
                        200.0 + dx * b,
                        200.0 + dy * b,
                    ]);
                }
            }
            out
        };
        for cut in [1, 3] {
            let (fit, m) = spec(mark(&rays(cut)));
            assert!(m.extension_lines);
            assert!((fit.radius - 60.0).abs() < 1e-9, "{}", fit.radius);
        }
    }

    #[test]
    fn bad_geometry_is_not_a_centre_form() {
        let mut l = vec![
            Object::Real(1.0),
            Object::Name(Name::from(b"x")),
            Object::Real(3.0),
            Object::Real(4.0),
        ];
        let d = annot(b"Line", CENTRE_LINE, b"L", Object::Array(l.clone()));
        assert_eq!(centre_form_kind(&d, Clone::clone), None);
        l.truncate(3);
        let d = annot(b"Line", CENTRE_LINE, b"L", Object::Array(l));
        assert_eq!(centre_form_kind(&d, Clone::clone), None);
        let d = annot(b"Line", CENTRE_LINE, b"L", nums(&[f64::NAN, 0.0, 1.0, 1.0]));
        assert_eq!(centre_form_kind(&d, Clone::clone), None);
        let d = annot(b"Line", CENTRE_LINE, b"L", nums(&[5.0, 5.0, 5.0, 5.0]));
        assert_eq!(centre_form_kind(&d, Clone::clone), None);
        let arm = vec![205.0, 200.0, 195.0, 200.0];
        assert_eq!(mark(&[vec![205.0, 200.0, 195.0], arm.clone()]), None);
        assert_eq!(mark(&[arm.clone(), vec![1.0, 1.0, 1.0, 1.0]]), None);
        assert_eq!(mark(&[arm.clone(), vec![1.0, 1.0, 2.0]]), None);
        assert_eq!(mark(&[arm.clone(), vec![]]), None);
        assert_eq!(mark(&[]), None);
        assert!(mark(&vec![arm.clone(); MAX_STROKES]).is_some());
        assert_eq!(mark(&vec![arm; MAX_STROKES + 1]), None);
    }
}
