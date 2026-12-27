//! Label placement, display and extension-line geometry of a [`DimensionKind`].

use super::*;

impl DimensionKind {
    /// This dimension's displayed value under a group's scale and format.
    ///
    /// # The one place a ce dimension's value becomes text
    ///
    /// [`DimensionModel::display`] and [`crate::author_dimension`]
    /// both need this. A second copy of a branch this easy to omit is how
    /// the number an operator reads and the number the file carries come
    /// apart, and the file's copy is the one that outlives the session.
    ///
    /// # An angle bypasses the scale entirely
    ///
    /// 30° on a drawing at 1:50 is 30°. Multiplying by the scale would produce
    /// 1500 of nothing, and `raw_page_units` would be `false`, so the wrong
    /// number would arrive carrying no disclosure that anything was odd.
    #[must_use]
    pub fn display_with(&self, scale: ScaleState, format: NumberFormat) -> MeasurementDisplay {
        self.display_on(1.0, scale, format)
    }

    /// [`Self::display_with`] for a ce dimension on a page whose `/UserUnit`
    /// (ISO 32000-1 §14.11.2, Table 30) is `user_unit`: a length is
    /// multiplied by it and an area by its square before the scale applies,
    /// so the value is physical. An angle is unaffected.
    #[must_use]
    pub fn display_on(
        &self,
        user_unit: f64,
        scale: ScaleState,
        format: NumberFormat,
    ) -> MeasurementDisplay {
        if self.is_angular() {
            return MeasurementDisplay {
                text: format_angle_degrees(self.measured_points(), format),
                raw_page_units: false,
            };
        }
        if self.is_area() {
            let area = self.measured_points() * user_unit * user_unit;
            return format_area_measurement(area, scale, format);
        }
        format_measurement(self.measured_points() * user_unit, scale, format)
    }

    /// The dimension line's own frame: the unit vector along the axis being
    /// measured, and the canonical normal the standoff is measured along
    /// (Pass 27.0).
    ///
    /// # Why this exists as its own function
    ///
    /// The constraint decides the direction the dimension line RUNS; without
    /// it a Horizontal dimension is drawn at whatever angle the two picks
    /// make, with a right value on a wrong line.
    ///
    /// # The canonical normal, and why the sign must not depend on click order
    ///
    /// The normal is the axis rotated a quarter turn counter-clockwise, then
    /// flipped if necessary so it points up (or right, for a vertical
    /// dimension). Without that flip, clicking right-to-left instead of
    /// left-to-right would negate the normal, and the same positive standoff
    /// would put the dimension line on the opposite side of the drawing. An
    /// operator would experience that as the offset control working backwards
    /// half the time, for no reason they could see.
    ///
    /// Returns `None` for a degenerate `Aligned` dimension (two coincident
    /// picks), which has no axis to speak of — refused rather than fabricated.
    #[must_use]
    pub fn axis_frame(&self) -> Option<(Point, Point)> {
        let Self::Linear {
            a, b, constraint, ..
        } = *self
        else {
            return None;
        };
        let u = match constraint {
            AxisConstraint::Horizontal => Point::new(1.0, 0.0),
            AxisConstraint::Vertical => Point::new(0.0, 1.0),
            AxisConstraint::Aligned => {
                let (dx, dy) = (b.x - a.x, b.y - a.y);
                let len = dx.hypot(dy);
                if !len.is_finite() || len <= f64::EPSILON {
                    return None;
                }
                Point::new(dx / len, dy / len)
            }
        };
        // Perpendicular, counter-clockwise, then canonicalised into the upper
        // half-plane (ties broken toward +x) so the sign of `offset` means the
        // same thing regardless of pick order.
        let mut n = Point::new(-u.y, u.x);
        if n.y < 0.0 || (n.y == 0.0 && n.x < 0.0) {
            n = Point::new(-n.x, -n.y);
        }
        Some((u, n))
    }

    /// Where the dimension LINE runs, and where each extension line reaches
    /// from — everything the appearance needs (Pass 27.0).
    ///
    /// Returns `(dim_a, dim_b, ext_from_a, ext_from_b)`: the two ends of the
    /// dimension line, and the two measured points the extension lines run to.
    ///
    /// # The invariant this exists to hold
    ///
    /// `|dim_b - dim_a|` equals [`Self::measured_points`], always. The drawn
    /// line is exactly as long as the number printed on it, never
    /// `hypot(dx, dy)` under a caption that says `dx`.
    ///
    /// Where the value TEXT is anchored: the midpoint of the dimension line,
    /// slid along it by `text_along` (Pass 27.1). For an angular kind, the
    /// point on the arc `text_along` degrees from its midpoint (positive
    /// anticlockwise); the baker sets the text just outside the arc there.
    /// A circle anchors on its leader, a perimeter on its vertex centroid.
    ///
    /// `None` for a degenerate dimension.
    #[must_use]
    pub fn label_anchor(&self) -> Option<Point> {
        // A perimeter anchors on its vertex centroid, displaced by the same
        // `(text_along, offset)` pair every placeable kind carries — but in
        // PAGE axes, because a polyline has no single frame to be relative to.
        // See `Perimeter::offset` for why the centroid rather than the longest
        // segment: vertex editing is this kind's headline feature, and the
        // longest segment can change identity mid-drag.
        if let Self::Perimeter {
            offset, text_along, ..
        } = *self
        {
            let c = self.polyline_centroid()?;
            return Some(Point::new(c.x + text_along, c.y + offset));
        }
        if let Self::Circular {
            ref fit,
            leader_angle,
            ..
        } = *self
        {
            let t = self.circular_text_distance()?;
            return Some(point_on_ray(fit.center, leader_angle, fit.radius + t));
        }
        if let Self::Angular {
            apex,
            dir_a,
            dir_b,
            radius,
            text_along,
        } = *self
        {
            if !(radius.is_finite() && radius > 0.0) {
                return None;
            }
            let (a0, sweep) = angular_arc(dir_a, dir_b);
            let at = sweep.mul_add(0.5, a0).to_degrees() + text_along;
            return Some(point_on_ray(apex, at, radius));
        }
        let Self::Linear { text_along, .. } = *self else {
            return None;
        };
        let (u, _) = self.axis_frame()?;
        let (dim_a, dim_b, _, _) = self.linear_geometry()?;
        let mid = dim_a.midpoint(dim_b);
        Some(Point::new(
            mid.x + text_along * u.x,
            mid.y + text_along * u.y,
        ))
    }

    /// Set the placement from a pointer position in page space — the
    /// SolidWorks drag, resolved into this dimension's own frame (Pass 27.1).
    ///
    /// Returns the `(offset, text_along)` pair the point implies. The picked
    /// points are NOT touched: in SolidWorks, dragging a dimension never
    /// re-measures it, it only decides where the dimension is drawn. That
    /// separation is what makes the gesture safe enough to be the default —
    /// it writes fields the value function does not read, so the number cannot
    /// change no matter where the operator drops it.
    ///
    /// Each kind answers in its own terms, the pair `place_dimension` takes:
    /// a circle `(distance past the rim, leader degrees)`, an angle
    /// `(radius, degrees from the arc's midpoint)` in `[-180, 180)`, a
    /// perimeter a page-space displacement from its vertex centroid.
    ///
    /// `None` for a degenerate dimension.
    #[must_use]
    pub fn placement_from_point(&self, p: Point) -> Option<(f64, f64)> {
        // A perimeter's placement pair IS the page-space displacement from the
        // centroid, so the drag resolves with no projection at all — and,
        // unlike the linear case, dropping the label anywhere is expressible
        // rather than being flattened onto one axis.
        if let Self::Perimeter { .. } = *self {
            let c = self.polyline_centroid()?;
            return Some((p.y - c.y, p.x - c.x));
        }
        // A circle resolves the point in polar terms about its centre: the
        // distance past the rim, and the leader's direction in degrees. Exactly
        // on the centre the direction is undefined, so the current one stays.
        if let Self::Circular {
            ref fit,
            leader_angle,
            ..
        } = *self
        {
            let (dx, dy) = (p.x - fit.center.x, p.y - fit.center.y);
            let dist = dx.hypot(dy);
            let angle = if dist > 0.0 {
                dy.atan2(dx).to_degrees().rem_euclid(360.0)
            } else {
                leader_angle
            };
            return Some((dist - fit.radius, angle));
        }
        // An angle resolves in polar terms about its apex: the arc passes
        // through the point, and the text sits at its bearing. On the apex
        // the bearing is undefined, so the current `text_along` stays.
        if let Self::Angular {
            apex,
            dir_a,
            dir_b,
            text_along,
            ..
        } = *self
        {
            let (dx, dy) = (p.x - apex.x, p.y - apex.y);
            let dist = dx.hypot(dy);
            let along = if dist > 0.0 {
                let (a0, sweep) = angular_arc(dir_a, dir_b);
                let mid = sweep.mul_add(0.5, a0).to_degrees();
                (dy.atan2(dx).to_degrees() - mid + 180.0).rem_euclid(360.0) - 180.0
            } else {
                text_along
            };
            return Some((dist, along));
        }
        let Self::Linear { a, b, .. } = *self else {
            return None;
        };
        let (u, n) = self.axis_frame()?;
        // Perpendicular component, measured from `a` — the standoff.
        let offset = (p.x - a.x) * n.x + (p.y - a.y) * n.y;
        // Parallel component, measured from the MIDPOINT of the measured
        // extent, because that is where a centred label sits.
        let t = (b.x - a.x) * u.x + (b.y - a.y) * u.y;
        let along = ((p.x - a.x) * u.x + (p.y - a.y) * u.y) - t / 2.0;
        Some((offset, along))
    }

    /// The text distance past the rim a circular ce dimension is drawn with:
    /// the stored `text_distance`, clamped so the text never passes the
    /// centre of a radius or the opposite rim of a diameter. `None` for a
    /// non-circular kind.
    ///
    /// An unset distance is `-radius / 2` (inside). With a centre mark it is
    /// outside instead, because inside the text would sit on the cross: one
    /// radius past the rim, and at least 40 pt (half a 10 pt `Ø 60.00 pt`
    /// plus a gap), so the text centred there clears the rim.
    #[must_use]
    pub fn circular_text_distance(&self) -> Option<f64> {
        let Self::Circular {
            ref fit,
            show_diameter,
            text_distance,
            centre_mark,
            ..
        } = *self
        else {
            return None;
        };
        let unset = if centre_mark.is_some() {
            fit.radius.max(40.0)
        } else {
            -fit.radius / 2.0
        };
        let floor = if show_diameter {
            -2.0 * fit.radius
        } else {
            -fit.radius
        };
        Some(text_distance.unwrap_or(unset).max(floor))
    }

    /// Where each extension line of a linear ce dimension is **drawn**, as
    /// `(start, end)` in page space, indexed by [`DimensionEnd`]: `start` is
    /// the end nearest the picked point (the gap is between them), `end` lies
    /// just past the dimension line by the standard's overshoot.
    ///
    /// This is the baker's own computation, so a handle placed at `start`
    /// sits on the drawn line. An entry is `None` where the baker omits that
    /// extension line — the dimension line passes within `gap + overshoot`
    /// of the picked point, so there is nothing to draw.
    ///
    /// `None` for a non-linear or degenerate ce dimension.
    #[must_use]
    pub fn extension_segments(
        &self,
        style: crate::DimensionStyle,
    ) -> Option<[Option<(Point, Point)>; 2]> {
        let Self::Linear { extension_gap, .. } = *self else {
            return None;
        };
        let (dim_a, dim_b, pa, pb) = self.linear_geometry()?;
        let (std_gap, overshoot) = style.extension_metrics();
        let [gap_a, gap_b] = extension_gap;
        let seg = |gap: Option<f64>, point: Point, dim_end: Point| {
            crate::author::extension_segment(point, dim_end, gap.unwrap_or(std_gap), overshoot)
        };
        Some([seg(gap_a, pa, dim_a), seg(gap_b, pb, dim_b)])
    }

    /// The exclusive upper bound on `end`'s extension gap under `style`: the
    /// distance from the picked point to the dimension line, less the
    /// standard's overshoot. A gap at or above it leaves no extension line
    /// for the baker to draw. May be zero or negative when the dimension line
    /// runs at the point, where no gap is drawable.
    ///
    /// `None` for a non-linear or degenerate ce dimension.
    #[must_use]
    pub fn extension_reach(&self, end: DimensionEnd, style: crate::DimensionStyle) -> Option<f64> {
        if !matches!(self, Self::Linear { .. }) {
            return None;
        }
        let (dim_a, dim_b, pa, pb) = self.linear_geometry()?;
        let (p, d) = match end {
            DimensionEnd::A => (pa, dim_a),
            DimensionEnd::B => (pb, dim_b),
        };
        Some((d.x - p.x).hypot(d.y - p.y) - style.extension_metrics().1)
    }

    /// `None` for a non-linear or degenerate dimension.
    #[must_use]
    pub fn linear_geometry(&self) -> Option<(Point, Point, Point, Point)> {
        let Self::Linear { a, b, offset, .. } = *self else {
            return None;
        };
        let (u, n) = self.axis_frame()?;
        // Projection of the pick-to-pick vector onto the axis: the measured
        // extent. Its SIGN matters — it decides which way the terminators
        // point — so it is not taken as an absolute here.
        let t = (b.x - a.x) * u.x + (b.y - a.y) * u.y;
        let o = Point::new(offset * n.x, offset * n.y);
        let dim_a = Point::new(a.x + o.x, a.y + o.y);
        let dim_b = Point::new(dim_a.x + t * u.x, dim_a.y + t * u.y);
        Some((dim_a, dim_b, a, b))
    }
}
