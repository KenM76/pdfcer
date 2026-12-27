//! Rigid and affine transforms of a [`DimensionKind`]'s geometry.

use super::*;

impl DimensionKind {
    /// Rotate every stored point about `pivot` by `radians` anticlockwise
    /// (`Pass 159.0`) — the isometry sibling of [`Self::translated`].
    ///
    /// # The measured value does NOT change, and that is the whole point
    ///
    /// A rotation preserves every distance and every angle. So the number a ce
    /// dimension displays is **identical before and after**, by construction
    /// rather than by pdfcer choosing to keep it — and that is what makes
    /// rotating one a legitimate drafting operation while *scaling* one is not.
    ///
    /// **Scaling a ce dimension is deliberately not offered.** It has no
    /// honest reading. Either the value stays fixed while the geometry grows,
    /// so the dimension lies about the drawing; or both change, so nothing was
    /// measured and the operator has drawn a number rather than taken one. The
    /// operation an operator actually wants is
    /// `EditSession::dimensions_mut().set_group_scale`,
    /// which changes the measurement RATIO — points per unit — and already
    /// ships. Rule 15's distinction is exactly this: a ce dimension's text IS
    /// its measurement.
    ///
    /// # `dir_a` / `dir_b` are the one place this differs from a translate
    ///
    /// [`Self::translated`] leaves an `Angular`'s arm directions alone,
    /// because they are **unit vectors rather than points** and translating
    /// them would rotate the dimension — its own comment says so.
    ///
    /// A rotation is the mirror case: the arms **must** turn, and they must
    /// turn WITHOUT the pivot's translation component, or a dimension away
    /// from the origin would have its arms flung across the page while its
    /// apex moved correctly. So the apex is mapped through the full
    /// pivot-rotation and the directions through the bare rotation.
    ///
    /// # What is left alone, and why it is correct rather than lazy
    ///
    /// `offset`, `text_along` and `radius` are all measured **relative to the
    /// dimension's own geometry** — a standoff along the normal, a fraction
    /// along the line, a distance from the apex. Rotating the geometry carries
    /// its own frame with it, so every one of them still means what it meant.
    /// This is the same reasoning `translated` gives for leaving them.
    ///
    /// `constraint` is **not** handled here; it is a caller-level decision
    /// because it can be invalidated by the rotation. See
    /// `EditSession::dimensions_mut().rotate_dimension`.
    #[must_use]
    pub fn rotated(self, pivot: Point, radians: f64) -> Self {
        let (sin, cos) = radians.sin_cos();
        // About the pivot: translate to origin, rotate, translate back.
        let map = |p: Point| {
            let (x, y) = (p.x - pivot.x, p.y - pivot.y);
            Point::new(pivot.x + x * cos - y * sin, pivot.y + x * sin + y * cos)
        };
        // Bare rotation, for direction vectors -- no translation component.
        let spin = |p: Point| Point::new(p.x * cos - p.y * sin, p.x * sin + p.y * cos);

        match self {
            Self::Linear {
                a,
                b,
                constraint,
                offset,
                text_along,
                extension_gap,
            } => Self::Linear {
                a: map(a),
                b: map(b),
                constraint,
                offset,
                text_along,
                extension_gap,
            },
            Self::Circular {
                fit,
                show_diameter,
                show_circle,
                leader_angle,
                text_distance,
                centre_mark,
            } => Self::Circular {
                fit: FitCircle {
                    center: map(fit.center),
                    ..fit
                },
                show_diameter,
                show_circle,
                leader_angle: (leader_angle + radians.to_degrees()).rem_euclid(360.0),
                text_distance,
                centre_mark: centre_mark.map(|m| m.turned(radians.to_degrees())),
            },
            kind @ (Self::CentreLine { .. } | Self::CentreMark { .. }) => kind.centre_mapped(map),
            Self::Angular {
                apex,
                dir_a,
                dir_b,
                radius,
                text_along,
            } => Self::Angular {
                apex: map(apex),
                // The arms turn, and they turn about the ORIGIN, not the
                // pivot -- see this method's docs.
                dir_a: spin(dir_a),
                dir_b: spin(dir_b),
                radius,
                text_along,
            },
            Self::Perimeter {
                points,
                closed,
                area,
                offset,
                text_along,
            } => Self::Perimeter {
                points: points.into_iter().map(map).collect(),
                closed,
                area,
                offset,
                text_along,
            },
        }
    }

    /// This geometry translated by a page-space `(dx, dy)`.
    ///
    /// # Why the measured value is untouched, on purpose
    ///
    /// A translation is a rigid motion: every distance it preserves. So a
    /// moved ce dimension reads exactly the same as before, and that is
    /// correct rather than a shortcut — moving a dimension repositions the
    /// annotation on the page, it does not re-measure anything. An operator
    /// who wants a different value is picking different points, which is a
    /// different operation.
    ///
    /// A `Circular` dimension moves its fitted CENTRE and keeps its radius,
    /// for the same reason; the residual is a property of the fit that
    /// produced it and is carried unchanged.
    #[must_use]
    pub fn translated(self, dx: f64, dy: f64) -> Self {
        match self {
            Self::Linear {
                a,
                b,
                constraint,
                offset,
                text_along,
                extension_gap,
            } => Self::Linear {
                a: Point::new(a.x + dx, a.y + dy),
                b: Point::new(b.x + dx, b.y + dy),
                constraint,
                // Both placement components are relative to the picked points,
                // which moved with the dimension, so a translation leaves them
                // untouched.
                offset,
                text_along,
                extension_gap,
            },
            mut kind @ Self::Circular { .. } => {
                if let Self::Circular { fit, .. } = &mut kind {
                    fit.center = Point::new(fit.center.x + dx, fit.center.y + dy);
                }
                kind
            }
            kind @ (Self::CentreLine { .. } | Self::CentreMark { .. }) => {
                kind.centre_mapped(|p| Point::new(p.x + dx, p.y + dy))
            }
            // Only the apex moves. The arm DIRECTIONS are unit vectors, not
            // points — translating them would rotate the dimension, which is
            // not what a move is. Radius and text position are relative to
            // the apex and travel with it.
            Self::Angular {
                apex,
                dir_a,
                dir_b,
                radius,
                text_along,
            } => Self::Angular {
                apex: Point::new(apex.x + dx, apex.y + dy),
                dir_a,
                dir_b,
                radius,
                text_along,
            },
            // Every vertex moves; the placement pair does not. The label is
            // held relative to the CENTROID, and a translation moves the
            // centroid by exactly the same vector, so a perimeter's label
            // travels with its shape for free — the same reason
            // `Linear`'s pair is untouched above.
            Self::Perimeter {
                points,
                closed,
                area,
                offset,
                text_along,
            } => Self::Perimeter {
                points: points
                    .into_iter()
                    .map(|p| Point::new(p.x + dx, p.y + dy))
                    .collect(),
                closed,
                area,
                offset,
                text_along,
            },
        }
    }
}

/// An angular ce dimension's arc as `(start, sweep)` in radians: from
/// `dir_a`, the short way to `dir_b`, sweep in `(-pi, pi]`.
pub(crate) fn angular_arc(dir_a: Point, dir_b: Point) -> (f64, f64) {
    let a0 = dir_a.y.atan2(dir_a.x);
    let mut sweep = dir_b.y.atan2(dir_b.x) - a0;
    while sweep > std::f64::consts::PI {
        sweep -= std::f64::consts::TAU;
    }
    while sweep <= -std::f64::consts::PI {
        sweep += std::f64::consts::TAU;
    }
    (a0, sweep)
}

/// The point `dist` along the ray from `origin` at `degrees` counter-clockwise
/// from page +x.
pub(crate) fn point_on_ray(origin: Point, degrees: f64, dist: f64) -> Point {
    let (s, c) = degrees.to_radians().sin_cos();
    Point::new(c.mul_add(dist, origin.x), s.mul_add(dist, origin.y))
}

/// Transform a [`DimensionKind`]'s geometry by `m` (`Pass 120.4`).
///
/// Every variant is point-based, so a transform is exact — there is no
/// rectangle here to lose to a rotation, which is the one place the markup
/// twin has to compromise.
///
/// # What is deliberately NOT transformed
///
/// `offset` and `text_along` are **placement scalars in the dimension's own
/// frame**, not page-space points. `radius` on an angular dimension is the arc
/// radius in the same frame. Scaling them by the matrix's magnitude would be
/// right for a uniform scale and wrong for everything else, and a pasted
/// dimension whose label has drifted off its own leader is worse than one
/// whose label offset stayed put. A **measurement is re-derived from the
/// geometry on authoring**, so the number stays correct either way.
///
/// A circular `leader_angle` is a direction, not a scalar, so it IS mapped
/// through `m`; its `text_distance` stays put like `offset`.
#[must_use]
pub fn transform_kind(kind: &DimensionKind, m: pdfcer_geom::geometry::Matrix) -> DimensionKind {
    let pt = |p: &Point| m.map_point(*p);
    // No wildcard arm: a new dimension variant must decide how it transforms
    // at compile time rather than shipping as an un-moved copy.
    match kind {
        DimensionKind::Linear {
            a,
            b,
            constraint,
            offset,
            text_along,
            extension_gap,
        } => DimensionKind::Linear {
            a: pt(a),
            b: pt(b),
            constraint: *constraint,
            offset: *offset,
            text_along: *text_along,
            extension_gap: *extension_gap,
        },
        DimensionKind::Circular { .. } => transform_circular(kind, m),
        DimensionKind::Angular {
            apex,
            dir_a,
            dir_b,
            radius,
            text_along,
        } => DimensionKind::Angular {
            apex: pt(apex),
            dir_a: pt(dir_a),
            dir_b: pt(dir_b),
            radius: *radius,
            text_along: *text_along,
        },
        DimensionKind::Perimeter {
            points,
            closed,
            area,
            offset,
            text_along,
        } => DimensionKind::Perimeter {
            points: points.iter().map(pt).collect(),
            closed: *closed,
            area: *area,
            offset: *offset,
            text_along: *text_along,
        },
        k @ (DimensionKind::CentreLine { .. } | DimensionKind::CentreMark { .. }) => {
            k.clone().centre_mapped(|p| m.map_point(p))
        }
    }
}

/// The circular arm of [`transform_kind`]: the leader direction and the fit
/// go through `m`; the text distance is kept.
pub(super) fn transform_circular(
    kind: &DimensionKind,
    m: pdfcer_geom::geometry::Matrix,
) -> DimensionKind {
    let DimensionKind::Circular {
        fit,
        show_diameter,
        show_circle,
        leader_angle,
        text_distance,
        centre_mark,
    } = kind
    else {
        return kind.clone();
    };
    let pt = |p: &Point| m.map_point(*p);
    // The leader DIRECTION goes through the matrix's linear part, so a
    // rotated or mirrored drawing keeps its leader pointing at the same
    // feature. The text distance is a placement scalar and is kept.
    let c = pt(&fit.center);
    let tip = pt(&point_on_ray(fit.center, *leader_angle, 1.0));
    let (dx, dy) = (tip.x - c.x, tip.y - c.y);
    let angle = if dx.hypot(dy) > 0.0 {
        dy.atan2(dx).to_degrees().rem_euclid(360.0)
    } else {
        *leader_angle
    };
    DimensionKind::Circular {
        fit: crate::FitCircle {
            center: c,
            // The radius scales with the geometry, unlike the placement
            // scalars above: it IS geometry -- the circle's own size.
            radius: fit.radius * m.determinant().abs().sqrt(),
            ..*fit
        },
        show_diameter: *show_diameter,
        show_circle: *show_circle,
        leader_angle: angle,
        text_distance: *text_distance,
        centre_mark: centre_mark.map(|mk| mk.turned(angle - *leader_angle)),
    }
}
