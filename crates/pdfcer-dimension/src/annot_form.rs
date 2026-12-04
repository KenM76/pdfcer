//! The annotation a ce dimension is written as, and the angle form read back.
//!
//! | kind | `/Subtype` | `/IT` | geometry key |
//! |---|---|---|---|
//! | linear | `/Line` | `/LineDimension` | `/L` = the dimension line's ends |
//! | circular | `/Line` | `/LineDimension` | `/L` = the measured radius or diameter, along the leader |
//! | angular | `/PolyLine` | none; `/PCMeasureKind /Angle` | `/Vertices` = arm end a, apex, arm end b, then the arc from arm b to arm a |
//! | perimeter, closed | `/Polygon` | `/PolygonDimension` | `/Vertices` |
//! | perimeter, open | `/PolyLine` | `/PolyLineDimension` | `/Vertices` |
//!
//! A reader without the sidecar computes a value from the geometry key and
//! `/Measure` (ISO 32000-2 §12.9): the length of `/L`, or the summed
//! `/Vertices`. Each key is chosen so that computation IS the measurement. An
//! angle has no intent in §12.5.6 and no length, so it carries no `/IT` and
//! no `/Measure`, and states its kind in the private `/PCMeasureKind` key the
//! sidecar's other writer uses. `/Vertices` is a flat x/y array in default
//! user space (§12.5.6.9 Table 178).

use pdfcer_geom::geometry::Point;
use pdfcer_model::object::{Dict, Name, Object};

use super::DimensionKind;

/// The private key naming a polyline's measurement kind.
pub const MEASURE_KIND_KEY: &[u8] = b"PCMeasureKind";
/// [`MEASURE_KIND_KEY`]'s value for an angle.
pub const ANGLE: &[u8] = b"Angle";

/// Arc vertices are written this many degrees apart, at most.
const ARC_STEP_DEGREES: f64 = 3.0;
/// Below this an arm or radius is degenerate.
const MIN_LENGTH: f64 = 1e-6;
/// The arc radius when the form has no fourth vertex: half the shorter arm,
/// but never less than this many user units.
const MIN_DEFAULT_RADIUS: f64 = 20.0;

/// Whether `subtype` and the `/PCMeasureKind` value `measure_kind` name the
/// angle form. Both are name bytes, already resolved.
#[must_use]
pub fn is_angle_form(subtype: &[u8], measure_kind: Option<&[u8]>) -> bool {
    subtype == b"PolyLine" && measure_kind == Some(ANGLE)
}

/// [`is_angle_form`] on `annot`'s names, each resolved through `deref`.
#[must_use]
pub fn is_angle_form_dict(annot: &Dict, deref: impl Fn(&Object) -> Object) -> bool {
    let name = |key: &[u8]| match deref(annot.get(key)?) {
        Object::Name(n) => Some(n.as_bytes().to_vec()),
        _ => None,
    };
    name(b"Subtype").is_some_and(|s| is_angle_form(&s, name(MEASURE_KIND_KEY).as_deref()))
}

/// The angle `vertices` (a flat x/y array) describe: arm end a, apex, arm
/// end b, then the arc.
///
/// `apex` is vertex 2 and `dir_a` / `dir_b` point from it to vertices 1 and
/// 3, so the value — the angle between them, the short way — comes from the
/// first three vertices only. `radius` is the apex's distance to vertex 4,
/// else half the shorter arm and at least 20. `None` for fewer than three
/// pairs, a non-finite coordinate, or an arm or radius of zero length.
///
/// # Example
///
/// ```
/// use pdfcer_dimension::annot_form::angular_from_polyline;
///
/// let kind = angular_from_polyline(&[110.0, 100.0, 100.0, 100.0, 100.0, 120.0]).unwrap();
/// assert!((kind.measured_points() - 90.0).abs() < 1e-9);
/// assert!(angular_from_polyline(&[0.0, 0.0, 10.0, 0.0]).is_none());
/// ```
#[must_use]
pub fn angular_from_polyline(vertices: &[f64]) -> Option<DimensionKind> {
    let &[ax, ay, px, py, bx, by, ref rest @ ..] = vertices else {
        return None;
    };
    if ![ax, ay, px, py, bx, by].iter().all(|v| v.is_finite()) {
        return None;
    }
    let apex = Point::new(px, py);
    let unit = |x: f64, y: f64| {
        let (dx, dy) = (x - px, y - py);
        let len = dx.hypot(dy);
        (len.is_finite() && len >= MIN_LENGTH).then(|| (Point::new(dx / len, dy / len), len))
    };
    let (dir_a, la) = unit(ax, ay)?;
    let (dir_b, lb) = unit(bx, by)?;
    let radius = match *rest {
        [tx, ty, ..] if tx.is_finite() && ty.is_finite() => (tx - px).hypot(ty - py),
        _ => (la.min(lb) * 0.5).max(MIN_DEFAULT_RADIUS),
    };
    (radius.is_finite() && radius >= MIN_LENGTH).then_some(DimensionKind::Angular {
        apex,
        dir_a,
        dir_b,
        radius,
        text_along: 0.0,
    })
}

/// The angle `annot` states in the angle form, or `None` when it is not
/// that form or its vertices do not make an angle ([`angular_from_polyline`]).
/// `deref` resolves an indirect value; direct ones are passed through.
#[must_use]
pub fn angle_form_kind(annot: &Dict, deref: impl Fn(&Object) -> Object) -> Option<DimensionKind> {
    if !is_angle_form_dict(annot, &deref) {
        return None;
    }
    let vertices = deref(annot.get(b"Vertices")?);
    let numbers: Vec<f64> = vertices
        .as_array()?
        .iter()
        .map(|o| deref(o).as_number())
        .collect::<Option<_>>()?;
    angular_from_polyline(&numbers)
}

/// `/Subtype`, `/IT` (absent on an angle), geometry key and its points.
type Geometry = (
    &'static [u8],
    Option<&'static [u8]>,
    &'static [u8],
    Vec<Point>,
);

/// Write `kind`'s `/Subtype`, `/IT` and geometry key into `annot`, per the
/// module table. `line` is the drawn dimension line's ends (linear) and `arm`
/// how far an angle's arms reach past the apex.
pub(crate) fn insert_geometry(
    annot: &mut Dict,
    kind: &DimensionKind,
    line: (Point, Point),
    arm: f64,
) {
    let name = |b: &[u8]| Object::Name(Name(b.to_vec()));
    let (subtype, intent, key, points): Geometry = match *kind {
        DimensionKind::Perimeter {
            ref points, closed, ..
        } if closed => (
            b"Polygon",
            Some(b"PolygonDimension"),
            b"Vertices",
            points.clone(),
        ),
        DimensionKind::Perimeter { ref points, .. } => (
            b"PolyLine",
            Some(b"PolyLineDimension"),
            b"Vertices",
            points.clone(),
        ),
        DimensionKind::Angular {
            apex,
            dir_a,
            dir_b,
            radius,
            ..
        } => (
            b"PolyLine",
            None,
            b"Vertices",
            angle_points(apex, dir_a, dir_b, radius, arm),
        ),
        DimensionKind::Circular { .. } => {
            let span = circular_span(kind).unwrap_or(line);
            (b"Line", Some(b"LineDimension"), b"L", vec![span.0, span.1])
        }
        _ => (b"Line", Some(b"LineDimension"), b"L", vec![line.0, line.1]),
    };
    annot.insert(Name::from(b"Subtype"), name(subtype));
    match intent {
        Some(it) => annot.insert(Name::from(b"IT"), name(it)),
        None => annot.insert(Name(MEASURE_KIND_KEY.to_vec()), name(ANGLE)),
    };
    let flat = points
        .iter()
        .flat_map(|p| [Object::Real(p.x), Object::Real(p.y)])
        .collect();
    annot.insert(Name(key.to_vec()), Object::Array(flat));
}

/// The angle form's vertices: arm end a, apex, arm end b (each arm `arm` long),
/// then the arc at `radius` from arm b to arm a, at most 3° apart.
fn angle_points(apex: Point, dir_a: Point, dir_b: Point, radius: f64, arm: f64) -> Vec<Point> {
    let at = |d: Point, r: f64| Point::new(d.x.mul_add(r, apex.x), d.y.mul_add(r, apex.y));
    let mut out = vec![at(dir_a, arm), apex, at(dir_b, arm)];
    let (a0, sweep) = super::group::angular_arc(dir_a, dir_b);
    let steps = (sweep.abs().to_degrees() / ARC_STEP_DEGREES)
        .ceil()
        .clamp(1.0, 120.0);
    // `steps` is a whole number in 1..=120, so the conversion is exact.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let n = steps as usize;
    for i in (0..=n).rev() {
        #[allow(clippy::cast_precision_loss)] // i <= 120
        let ang = (i as f64 / steps).mul_add(sweep, a0);
        out.push(at(Point::new(ang.cos(), ang.sin()), radius));
    }
    out
}

/// A circular ce dimension's measured span along its leader: centre to rim
/// for a radius, rim to rim for a diameter, so `/L`'s length is the value.
fn circular_span(kind: &DimensionKind) -> Option<(Point, Point)> {
    let DimensionKind::Circular {
        ref fit,
        show_diameter,
        leader_angle,
        ..
    } = *kind
    else {
        return None;
    };
    let rim = super::group::point_on_ray(fit.center, leader_angle, fit.radius);
    let from = if show_diameter {
        super::group::point_on_ray(fit.center, leader_angle, -fit.radius)
    } else {
        fit.center
    };
    Some((from, rim))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]
mod tests {
    use super::*;
    use crate::units::ScaleState;
    use crate::{DEFAULT_GROUP_ID, DimensionModel};

    fn degrees(v: &[f64]) -> f64 {
        angular_from_polyline(v).unwrap().measured_points()
    }

    #[test]
    fn a_right_angle_reads_90_in_either_vertex_order() {
        assert!((degrees(&[110.0, 100.0, 100.0, 100.0, 100.0, 120.0]) - 90.0).abs() < 1e-9);
        assert!((degrees(&[100.0, 120.0, 100.0, 100.0, 110.0, 100.0]) - 90.0).abs() < 1e-9);
    }

    #[test]
    fn arms_either_side_of_minus_x_read_the_short_way() {
        let d = degrees(&[-100.0, 10.0, 0.0, 0.0, -100.0, -10.0]);
        assert!((d - 11.421).abs() < 0.01, "{d}");
    }

    #[test]
    fn the_fourth_vertex_sets_the_radius_and_later_ones_never_the_value() {
        let base = [
            110.0, 100.0, 100.0, 100.0, 100.0, 120.0, 100.0, 130.0, 130.0, 100.0,
        ];
        let DimensionKind::Angular { radius, .. } = angular_from_polyline(&base).unwrap() else {
            panic!("not angular");
        };
        assert!((radius - 30.0).abs() < 1e-9);
        let mut moved = base;
        moved[8] = 500.0;
        moved[9] = -40.0;
        assert!((degrees(&moved) - 90.0).abs() < 1e-9);
    }

    #[test]
    fn without_a_fourth_vertex_the_radius_is_half_the_shorter_arm_at_least_20() {
        let r = |v: &[f64]| match angular_from_polyline(v).unwrap() {
            DimensionKind::Angular { radius, .. } => radius,
            _ => f64::NAN,
        };
        assert!((r(&[200.0, 0.0, 0.0, 0.0, 0.0, 100.0]) - 50.0).abs() < 1e-9);
        assert!((r(&[10.0, 0.0, 0.0, 0.0, 0.0, 10.0]) - 20.0).abs() < 1e-9);
    }

    #[test]
    fn degenerate_forms_read_no_angle() {
        assert!(angular_from_polyline(&[0.0, 0.0, 10.0, 0.0]).is_none());
        assert!(angular_from_polyline(&[5.0, 5.0, 5.0, 5.0, 10.0, 0.0]).is_none());
        assert!(angular_from_polyline(&[f64::NAN, 0.0, 0.0, 0.0, 0.0, 10.0]).is_none());
        assert!(angular_from_polyline(&[1.0, 0.0, 0.0, 0.0, 0.0, f64::INFINITY]).is_none());
        assert!(angular_from_polyline(&[]).is_none());
    }

    #[test]
    fn a_group_scale_leaves_the_angle_unchanged() {
        let mut model = DimensionModel::new();
        let kind = angular_from_polyline(&[110.0, 100.0, 100.0, 100.0, 100.0, 120.0]).unwrap();
        let id = model.add_dimension(DEFAULT_GROUP_ID, kind);
        model.group_mut(DEFAULT_GROUP_ID).unwrap().scale = ScaleState::Calibrated { scale: 50.0 };
        let shown = model.display(id).unwrap().text;
        assert!(shown.contains("90"), "{shown}");
        assert!(!shown.contains("4500"), "{shown}");
    }

    #[test]
    fn written_angle_form_reads_back_to_the_same_angle() {
        let s = std::f64::consts::FRAC_1_SQRT_2;
        let kind = DimensionKind::Angular {
            apex: Point::new(50.0, 60.0),
            dir_a: Point::new(1.0, 0.0),
            dir_b: Point::new(s, s),
            radius: 40.0,
            text_along: 0.0,
        };
        let mut annot = Dict::new();
        insert_geometry(
            &mut annot,
            &kind,
            (Point::new(0.0, 0.0), Point::new(0.0, 0.0)),
            52.0,
        );
        assert!(annot.get(b"IT").is_none());
        assert!(annot.get(b"L").is_none());
        let back = angle_form_kind(&annot, Clone::clone).unwrap();
        let DimensionKind::Angular { apex, radius, .. } = back else {
            panic!("not angular");
        };
        assert!((back.measured_points() - 45.0).abs() < 1e-9);
        assert!((apex.x - 50.0).abs() < 1e-9 && (apex.y - 60.0).abs() < 1e-9);
        assert!((radius - 40.0).abs() < 1e-9);
        // The arc starts on arm b and ends on arm a.
        let v: Vec<f64> = annot
            .get(b"Vertices")
            .unwrap()
            .as_array()
            .unwrap()
            .iter()
            .map(|o| o.as_number().unwrap())
            .collect();
        let n = v.len();
        assert!((v[6] - (50.0 + 40.0 * s)).abs() < 1e-9 && (v[7] - (60.0 + 40.0 * s)).abs() < 1e-9);
        assert!((v[n - 2] - 90.0).abs() < 1e-9 && (v[n - 1] - 60.0).abs() < 1e-9);
    }

    #[test]
    fn a_circular_l_is_the_measured_span() {
        let kind = DimensionKind::Circular {
            fit: crate::FitCircle {
                center: Point::new(100.0, 100.0),
                radius: 25.0,
                residual: 0.0,
            },
            show_diameter: false,
            show_circle: true,
            leader_angle: 0.0,
            text_distance: Some(60.0),
            centre_mark: None,
        };
        let mut annot = Dict::new();
        insert_geometry(
            &mut annot,
            &kind,
            (Point::new(125.0, 100.0), Point::new(185.0, 100.0)),
            0.0,
        );
        let l: Vec<f64> = annot
            .get(b"L")
            .unwrap()
            .as_array()
            .unwrap()
            .iter()
            .map(|o| o.as_number().unwrap())
            .collect();
        assert_eq!(l, vec![100.0, 100.0, 125.0, 100.0]);
    }
}
