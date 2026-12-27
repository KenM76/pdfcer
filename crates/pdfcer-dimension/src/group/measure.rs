//! The measured value and polyline views of a [`DimensionKind`].

use super::*;

impl DimensionKind {
    /// The stored geometry length in PDF points that the display value scales
    /// (`measured_points × scale`). Linear = the constrained length; Circular
    /// = radius, or `2×radius` when displaying diameter.
    #[must_use]
    pub fn measured_points(&self) -> f64 {
        match *self {
            DimensionKind::Linear {
                a, b, constraint, ..
            } => measured_length(a, b, constraint),
            DimensionKind::Circular {
                fit, show_diameter, ..
            } => {
                if show_diameter {
                    2.0 * fit.radius
                } else {
                    fit.radius
                }
            }
            // DEGREES, not points, and deliberately so. An angle is
            // invariant under uniform scaling, so there is no "length in page
            // points" that a group scale could legitimately multiply. Every
            // caller that formats a length must therefore ask
            // `is_angular()` first — see `DimensionModel::display`, which
            // does. Returning a plausible length here instead would let an
            // angle be silently scaled into a wrong number that still looked
            // like a measurement.
            DimensionKind::Angular { dir_a, dir_b, .. } => {
                let dot = dir_a.x.mul_add(dir_b.x, dir_a.y * dir_b.y).clamp(-1.0, 1.0);
                dot.acos().to_degrees()
            }
            // The whole point of the kind: ONE number, summed over every
            // segment, in page points, so the group's scale multiplies it
            // exactly as it multiplies a linear length. A perimeter IS a
            // length, which is why no new number formatting was needed.
            // An area ce dimension returns SQUARE points instead; `display_with`
            // scales it by the scale squared.
            DimensionKind::Perimeter {
                ref points,
                closed,
                area,
                ..
            } => {
                if area && closed {
                    polygon_area(points)
                } else {
                    polyline_length(points, closed)
                }
            }
            // Construction geometry measures nothing; these lengths exist so
            // a generic caller gets a meaningful size, never a label.
            DimensionKind::CentreLine { a, b } => (b.x - a.x).hypot(b.y - a.y),
            DimensionKind::CentreMark { fit, .. } => 2.0 * fit.radius,
        }
    }

    /// Whether this is a closed [`Self::Perimeter`] reporting its enclosed
    /// area: [`Self::measured_points`] is then in square points.
    #[must_use]
    pub const fn is_area(&self) -> bool {
        matches!(
            *self,
            Self::Perimeter {
                area: true,
                closed: true,
                ..
            }
        )
    }

    /// The picked vertices and whether they close, for a
    /// [`Self::Perimeter`]; `None` for every other kind.
    ///
    /// # Why both facts come out of ONE accessor
    ///
    /// A vertex list without its `closed` flag is not enough to draw or to
    /// measure — the closing segment is a segment. Two accessors would let a
    /// caller read half the geometry and be confident about it, which is how
    /// a shell ends up drawing an open path over a closed measurement. The
    /// shell needs this for hit-testing and for drawing its vertex handles.
    #[must_use]
    pub fn polyline(&self) -> Option<(&[Point], bool)> {
        match self {
            Self::Perimeter { points, closed, .. } => Some((points.as_slice(), *closed)),
            _ => None,
        }
    }

    /// The mean of a [`Self::Perimeter`]'s vertices — the point its label is
    /// placed relative to. `None` for every other kind, and for an empty
    /// vertex list (which has no mean, rather than a mean of zero).
    ///
    /// The VERTEX mean, deliberately, not the polygon's area centroid: the
    /// vertex mean is defined for an open path and for a self-intersecting
    /// one, and both are shapes this kind accepts. An area centroid is
    /// undefined for the first and signed-degenerate for the second, so the
    /// label would jump or vanish on shapes the measurement itself handles
    /// perfectly well.
    #[must_use]
    pub fn polyline_centroid(&self) -> Option<Point> {
        let (points, _) = self.polyline()?;
        if points.is_empty() {
            return None;
        }
        let n = points.len() as f64;
        let (sx, sy) = points
            .iter()
            .fold((0.0, 0.0), |(sx, sy), p| (sx + p.x, sy + p.y));
        Some(Point::new(sx / n, sy / n))
    }

    /// Whether this ce dimension measures an ANGLE rather than a length.
    ///
    /// The predicate every display and formatting path must consult before
    /// applying a group scale. Provided as a named question rather than
    /// leaving callers to match on the variant, so adding a future angular
    /// kind cannot quietly miss one of them.
    #[must_use]
    pub const fn is_angular(&self) -> bool {
        matches!(self, Self::Angular { .. })
    }

    /// A short label prefix a circular dimension's caption carries: `R ` or
    /// `Ø ` (ISO 129-1's diameter sign, in WinAnsi as 0xD8, which U+2300 is
    /// not); empty otherwise. The caption generator prepends it.
    #[must_use]
    pub const fn caption_prefix(&self) -> &'static str {
        match self {
            DimensionKind::Linear { .. } => "",
            // No prefix: the caption carries a trailing degree sign instead,
            // which is where a reader expects to find it on an angle.
            DimensionKind::Angular { .. } => "",
            // No prefix either, and this one is a decision rather than an
            // absence. A perimeter's number is a length in the group's unit,
            // identical in kind to a linear one, so a marker such as `P` or
            // `⌀`'s analogue would be pdfcer inventing a notation that neither
            // ASME Y14.2 nor ISO 129-1 defines. The shape drawn beside the
            // number already says what was measured.
            DimensionKind::Perimeter { .. } => "",
            DimensionKind::CentreLine { .. } | DimensionKind::CentreMark { .. } => "",
            DimensionKind::Circular { show_diameter, .. } => {
                if *show_diameter {
                    "Ø "
                } else {
                    "R "
                }
            }
        }
    }
}
