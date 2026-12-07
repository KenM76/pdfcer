//! Pure line geometry: a picked line and what two of them mean, axis-
//! constrained lengths, polyline length and polygon area.
//!
//! Page-space arithmetic only; picking a line off a page is
//! `pdfcer_core::vector::linepick`, which re-exports these items.

use pdfcer_geom::geometry::Point;

/// What a deep hit test found.
///
/// Two lists, one paint order — see `pdfcer_core::vector::hit_test_point_deep`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitTarget {
    /// An index into `PageObjects::objects` — an object drawn by the page's
    /// own content stream, and therefore editable by the paint-order verbs.
    Object(usize),
    /// An index into `PageObjects::leaves` — an object drawn from **inside**
    /// a form XObject.
    ///
    /// Read `FormLeaf::stream` before doing anything but selecting it: its
    /// token range indexes the form's buffer, not the page's.
    Leaf(usize),
}

/// A straight segment the operator picked, with the point they picked it at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PickedLine {
    /// **Which list, and which entry in it**, the picked line came from.
    ///
    /// # THIS WAS A BARE `object_index: usize` AND THAT WAS THE BUG
    ///
    /// A `usize` can only name an entry in `PageObjects::objects`, so the
    /// type itself made it impossible to answer a question about a line drawn
    /// inside a **form XObject** — those live in `PageObjects::leaves`, a
    /// separate list, and there is no integer that distinguishes them.
    ///
    /// The consequence was not a degraded pick; it was **no pick at all**.
    /// Measured on the operator's own CAD drawing: 129,758 page objects, one
    /// form, and **10,256 leaves** — every one of them a candidate line, and
    /// every one invisible. The two-line dimension tool was *inert* on that
    /// document, and on any document whose drawing is wrapped in a form,
    /// which is what SolidWorks and most CAD exporters produce.
    ///
    /// ⇒ **A field whose type cannot express the answer does not fail loudly
    /// — it returns a confident wrong one, or nothing.** Changing it to
    /// [`HitTarget`] is a breaking change on purpose: every caller now has to
    /// state what it does about a line inside a form, and the ones that
    /// cannot handle it get a compile error rather than a silent miss.
    ///
    /// Use [`Self::page_object_index`] where the old `usize` was wanted.
    pub target: HitTarget,
    /// Which subpath within that path object.
    pub subpath: usize,
    /// Which segment within that subpath.
    pub segment: usize,
    /// The segment's first endpoint, in page space.
    pub start: Point,
    /// The segment's second endpoint, in page space.
    pub end: Point,
    /// **Where the operator actually clicked.** It may lie off the line (a
    /// click beside a thin line, a pick given on a command line); every
    /// measurement uses [`Self::pick_on_line`].
    ///
    /// Not a diagnostic. For two lines that meet at an angle this is what
    /// selects which of the four angles is meant — see the module docs.
    pub pick: Point,
}

impl PickedLine {
    /// The index into `PageObjects::objects`, or `None` if this line came
    /// from **inside a form XObject**.
    ///
    /// The migration path from the old `object_index` field, and deliberately
    /// an `Option` rather than a `usize` with a sentinel. A caller that
    /// unwraps it is stating that it does not handle form contents, in one
    /// visible place, instead of indexing the wrong list with a plausible
    /// number.
    #[must_use]
    pub const fn page_object_index(&self) -> Option<usize> {
        match self.target {
            HitTarget::Object(i) => Some(i),
            HitTarget::Leaf(_) => None,
        }
    }

    /// The segment's direction, normalised. `None` for a degenerate segment.
    ///
    /// Returns `None` rather than a zero vector so a caller cannot silently
    /// compute an angle against nothing; every consumer here is forced to say
    /// what it does about a zero-length line.
    #[must_use]
    pub fn direction(&self) -> Option<(f64, f64)> {
        let (dx, dy) = (self.end.x - self.start.x, self.end.y - self.start.y);
        let len = dx.hypot(dy);
        if len <= f64::EPSILON {
            return None;
        }
        Some((dx / len, dy / len))
    }

    /// The segment's length in page units.
    #[must_use]
    pub fn length(&self) -> f64 {
        (self.end.x - self.start.x).hypot(self.end.y - self.start.y)
    }

    /// The pick moved to the foot of the perpendicular on this line's
    /// infinite line. `None` for a zero-length line.
    ///
    /// Every two-line measurement uses this rather than [`Self::pick`]: a
    /// click beside a thin line, or a pick passed on a command line, is off
    /// the line, and only its position *along* the line is the operator's
    /// choice.
    #[must_use]
    pub fn pick_on_line(&self) -> Option<Point> {
        let (ux, uy) = self.direction()?;
        let t = (self.pick.x - self.start.x).mul_add(ux, (self.pick.y - self.start.y) * uy);
        Some(Point {
            x: ux.mul_add(t, self.start.x),
            y: uy.mul_add(t, self.start.y),
        })
    }

    /// Unit direction along this line from `apex` toward its pick (projected
    /// by [`Self::pick_on_line`]): the side of the apex the operator chose.
    /// `None` when the line is degenerate or the projected pick is on the apex
    /// to within `max(length, 1) * 1e-9`, a tolerance relative to the line so
    /// a pick that is on the apex only up to rounding has no side.
    #[must_use]
    pub fn side_from(&self, apex: Point) -> Option<(f64, f64)> {
        let pick = self.pick_on_line()?;
        let (dx, dy) = (pick.x - apex.x, pick.y - apex.y);
        let len = dx.hypot(dy);
        (len > self.length().max(1.0) * 1e-9).then(|| (dx / len, dy / len))
    }
}

/// How close to parallel counts as parallel.
///
/// # Why this is a policy and not a constant
///
/// The threshold is **not defined by anything**. SolidWorks' documented
/// behaviour is that two angled lines produce an angular dimension, and the
/// corpus search for an epsilon, a snap rule or a near-parallel threshold
/// found nothing — the catalog records it as unverified and recommends asking
/// an experienced operator, because a long-time user knows from feel whether
/// a 0.05° pair should give an angle or a distance.
///
/// pdfcer's standing rule for exactly this situation (R169) is that a choice
/// no standard makes is a SETTING, not a hard-coded number. So the value is
/// carried in, defaulted somewhere an operator can change, and never buried
/// in the geometry code.
///
/// The default of half a degree is a judgement, and is documented as one:
/// CAD-exported geometry is usually exact, so a pair that is a hair off
/// parallel is far more likely to be a rounding artefact of the exporter than
/// a deliberate 0.3° taper. An operator dimensioning a genuine shallow taper
/// can lower it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParallelPolicy {
    /// Below this angle between the two lines, they count as parallel.
    ///
    /// Carried from `Settings::parallel_epsilon_degrees`, never read from a
    /// literal at a call site.
    pub epsilon_degrees: f64,
    /// **The operator said these two lines are parallel — believe them.**
    ///
    /// When `true`, [`classify_two_lines`] does not consult
    /// [`Self::epsilon_degrees`] at all and reports a parallel relation
    /// whatever the measured angle is.
    ///
    /// # Why an explicit override exists at all
    ///
    /// Requested by the operator directly (2026-08-12): *"When making or
    /// editing a dimension of this type, there should be a checkbox option to
    /// treat the two lines as parallel."*
    ///
    /// It matters because the automatic reading is a GUESS, and a global
    /// threshold cannot be right for every pair in every drawing. Two edges
    /// that are nominally parallel can arrive 0.8° apart from an exporter's
    /// rounding, or from a scan, or because the original drawing was slightly
    /// off — and the operator, looking at the part, knows which. Without an
    /// override the only remedy would be to change a global setting to author
    /// one dimension and change it back, which is how a setting becomes a
    /// thing people fight.
    ///
    /// This is the "fuzzy, never sneaky" side of project rule 4 working in
    /// the operator's favour: pdfcer's inference is visible and rejectable,
    /// and rejecting it does not mean undoing anything else.
    ///
    /// # What it does NOT do
    ///
    /// It does not move the lines and it does not fake the measurement. The
    /// distance reported is still the real perpendicular distance measured at
    /// the pick point; for lines that genuinely diverge, that distance is
    /// simply the one at the place the operator pointed. A caller that wants
    /// to disclose "these are 0.8° from parallel" still can, because the
    /// measured angle is available from [`measured_angle_degrees`].
    pub force_parallel: bool,
}

impl Default for ParallelPolicy {
    fn default() -> Self {
        Self {
            epsilon_degrees: 0.5,
            force_parallel: false,
        }
    }
}

impl ParallelPolicy {
    /// Build a policy from the operator's stored setting.
    ///
    /// The one conversion point between `Settings` and the geometry, so a
    /// caller cannot accidentally pass a literal where the operator's own
    /// value belongs.
    #[must_use]
    pub const fn from_setting(epsilon_degrees: f64) -> Self {
        Self {
            epsilon_degrees,
            force_parallel: false,
        }
    }

    /// The same policy with the operator's "treat as parallel" box ticked.
    #[must_use]
    pub const fn forcing_parallel(self) -> Self {
        Self {
            force_parallel: true,
            ..self
        }
    }
}

/// The raw angle between two lines, in degrees, folded into `[0, 90]`.
///
/// Exposed separately from [`classify_two_lines`] so a shell can DISCLOSE how
/// far from parallel a pair actually is — both when offering the "treat as
/// parallel" checkbox and after the operator has ticked it. A checkbox that
/// hides the number it is overriding would be asking for a decision while
/// withholding the fact it turns on.
///
/// Returns `None` if either line is degenerate.
#[must_use]
pub fn measured_angle_degrees(a: &PickedLine, b: &PickedLine) -> Option<f64> {
    let (ax, ay) = a.direction()?;
    let (bx, by) = b.direction()?;
    let cross = ax.mul_add(by, -(ay * bx)).abs();
    let dot = ax.mul_add(bx, ay * by).abs();
    Some(cross.atan2(dot).to_degrees())
}

/// What two picked lines mean geometrically.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TwoLineRelation {
    /// Parallel (within [`ParallelPolicy`]) and apart — a LINEAR ce dimension
    /// of the perpendicular distance between them.
    Parallel {
        /// Perpendicular distance between the two lines, page units.
        distance: f64,
    },
    /// Parallel and lying on the same infinite line, so the perpendicular
    /// distance is ~0.
    ///
    /// Reported distinctly rather than as `Parallel { distance: 0.0 }`
    /// because a zero-length dimension is not a useful drawing and the shell
    /// should say why rather than author one. SolidWorks' own behaviour here
    /// is unverified, so pdfcer declines rather than inventing one.
    Collinear,
    /// At an angle — an ANGULAR ce dimension.
    Angled {
        /// The angle at the apex, in degrees, in `(0, 180)`.
        ///
        /// This is the angle *selected by where the operator clicked*, not
        /// merely the smallest of the four. See the module docs.
        degrees: f64,
        /// Where the two infinite lines cross.
        ///
        /// May lie outside both segments — two lines that would only meet if
        /// extended still define an angle, and CAD drawings dimension exactly
        /// that case routinely.
        apex: Point,
        /// Whether `apex` lies within both picked segments. `false` means the
        /// apex is virtual and the ce dimension will need extension lines
        /// reaching out to it, which a shell should disclose.
        apex_is_real: bool,
    },
}

/// Decide what two picked lines mean.
///
/// # The angle returned is the one the operator pointed at
///
/// Two crossing lines bound four angles. This returns the one on the side of
/// each line where the operator actually clicked, computed by taking each
/// line's direction *oriented away from the apex toward its pick point*. That
/// is what makes clicking near the upper-left of one line and the lower-right
/// of another produce a different angle from clicking the opposite corners —
/// the behaviour SolidWorks documents and the reason [`PickedLine::pick`]
/// exists.
///
/// Returns `None` if either line is degenerate (zero length), because no
/// direction can be derived from it and every answer would be invented.
#[must_use]
pub fn classify_two_lines(
    a: &PickedLine,
    b: &PickedLine,
    policy: ParallelPolicy,
) -> Option<TwoLineRelation> {
    let (ax, ay) = a.direction()?;
    let (bx, by) = b.direction()?;

    // Angle between the two INFINITE lines, folded into [0, 90]: a line has
    // no head or tail, so a 170-degree crossing is a 10-degree one.
    let cross = ax.mul_add(by, -(ay * bx)).abs();
    let dot = ax.mul_add(bx, ay * by).abs();
    let between = cross.atan2(dot).to_degrees();

    // The operator's explicit choice outranks the measurement. Checked FIRST
    // so the threshold is not even consulted — a forced-parallel pair at 30
    // degrees must not depend on what the global epsilon happens to be.
    if policy.force_parallel || between <= policy.epsilon_degrees {
        // Parallel. The distance is from B's projected pick to A's infinite
        // line, so a near-parallel pair is measured where the operator was
        // looking and a pick off B does not change it.
        let (pa, pb) = (a.pick_on_line()?, b.pick_on_line()?);
        let (dx, dy) = (pb.x - pa.x, pb.y - pa.y);
        let distance = dx.mul_add(ay, -(dy * ax)).abs();
        // "Apart enough to dimension" is scaled to the lines themselves
        // rather than fixed: a 2-unit gap is meaningful between two 5-unit
        // ticks and is noise between two 5000-unit construction lines.
        let scale = a.length().max(b.length()).max(1.0);
        if distance <= scale * 1e-6 {
            return Some(TwoLineRelation::Collinear);
        }
        return Some(TwoLineRelation::Parallel { distance });
    }

    let apex = infinite_intersection(a, b, ax, ay, bx, by)?;
    // Orient each line AWAY from the apex, toward where the operator clicked.
    // This is the whole mechanism by which the pick chooses the angle.
    let (ua, ub) = match (a.side_from(apex), b.side_from(apex)) {
        (Some(u), Some(v)) => (u, v),
        // The operator clicked exactly at the apex on one of the lines, so
        // that line offers no side. Fall back to the segment's own direction
        // — the smallest angle — rather than refusing: a pick landing on the
        // vertex is an ordinary thing to do, and a refusal there would read
        // as the tool being broken.
        _ => {
            return Some(TwoLineRelation::Angled {
                degrees: between,
                apex,
                apex_is_real: on_segment(a, apex) && on_segment(b, apex),
            });
        }
    };
    let dot2 = ua.0.mul_add(ub.0, ua.1 * ub.1).clamp(-1.0, 1.0);
    let degrees = dot2.acos().to_degrees();

    Some(TwoLineRelation::Angled {
        degrees,
        apex,
        apex_is_real: on_segment(a, apex) && on_segment(b, apex),
    })
}

/// Where the two INFINITE lines cross.
fn infinite_intersection(
    a: &PickedLine,
    b: &PickedLine,
    ax: f64,
    ay: f64,
    bx: f64,
    by: f64,
) -> Option<Point> {
    let denom = ax.mul_add(by, -(ay * bx));
    if denom.abs() <= f64::EPSILON {
        return None;
    }
    let (dx, dy) = (b.start.x - a.start.x, b.start.y - a.start.y);
    let t = dx.mul_add(by, -(dy * bx)) / denom;
    Some(Point {
        x: ax.mul_add(t, a.start.x),
        y: ay.mul_add(t, a.start.y),
    })
}

/// Whether `p` lies within the picked segment's own extent.
fn on_segment(line: &PickedLine, p: Point) -> bool {
    let (d, _) = distance_to_segment(p, line.start, line.end);
    d <= line.length().max(1.0) * 1e-9
}

/// The linear-dimension alignment constraint — the operator's "snap to
/// horizontally or vertically aligned" option (decision 011 §2.2).
///
/// A measurement pick constrains the second point's relationship to the first:
/// [`Self::Horizontal`] projects onto the page **X** axis (the pair shares a
/// Y coordinate, measured length `|Δx|`); [`Self::Vertical`] onto the page
/// **Y** axis (shares X, length `|Δy|`); [`Self::Aligned`] is free Euclidean.
///
/// **Rotation-correct by construction:** the projection is expressed in **page
/// space** (PDF default user space), and the GUI feeds page-space points via
/// its rotation-correct `viewer::canvas_to_pdf_space` bridge (proven at
/// 0/90/180/270° in `pdfce-gui`'s `viewer` tests). So "page X axis" means the
/// document's own X axis regardless of the page's `/Rotate`, exactly as
/// decision 011 specifies — a screen-space implementation would wrongly follow
/// the visual axes under a rotated page; this one does not, because it never
/// sees screen space.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AxisConstraint {
    /// Free direction — the measured length is the Euclidean distance.
    Aligned,
    /// Constrain to the page X axis — the second point shares the first's Y,
    /// measured length `|Δx|`.
    Horizontal,
    /// Constrain to the page Y axis — the second point shares the first's X,
    /// measured length `|Δy|`.
    Vertical,
}

/// Project `raw_second` under `constraint` relative to `first`, both in page
/// space (decision 011 §2.2). Under [`AxisConstraint::Horizontal`] the result
/// shares `first.y`; under [`AxisConstraint::Vertical`] it shares `first.x`;
/// under [`AxisConstraint::Aligned`] it is returned unchanged.
///
/// This is what makes the on-canvas preview line show *exactly* what will be
/// measured — the committed second point is the projected one, not the raw
/// diagonal (ui-spec §2.5). Pure and finite-in/finite-out (a non-finite input
/// coordinate is passed through the arithmetic unchanged; callers gate on
/// finiteness upstream).
///
/// # Examples
///
/// ```
/// use pdfcer_geom::geometry::Point;
/// use pdfcer_vector::lines::{AxisConstraint, constrained_second_point};
/// let a = Point::new(10.0, 20.0);
/// let b = Point::new(50.0, 80.0);
/// // Horizontal: share A's y, so the segment is purely along page X.
/// assert_eq!(
///     constrained_second_point(a, b, AxisConstraint::Horizontal),
///     Point::new(50.0, 20.0)
/// );
/// // Vertical: share A's x.
/// assert_eq!(
///     constrained_second_point(a, b, AxisConstraint::Vertical),
///     Point::new(10.0, 80.0)
/// );
/// ```
#[must_use]
pub fn constrained_second_point(
    first: Point,
    raw_second: Point,
    constraint: AxisConstraint,
) -> Point {
    match constraint {
        AxisConstraint::Aligned => raw_second,
        AxisConstraint::Horizontal => Point::new(raw_second.x, first.y),
        AxisConstraint::Vertical => Point::new(first.x, raw_second.y),
    }
}

/// The measured page-space length of a dimension from `first` to `second`
/// under `constraint` — the value a linear dimension records before scaling
/// (decision 011 §2.3, `measured_pdf_length`). [`AxisConstraint::Horizontal`]
/// = `|Δx|`, [`AxisConstraint::Vertical`] = `|Δy|`, [`AxisConstraint::Aligned`]
/// = Euclidean distance. Computed from the RAW second point (projecting first
/// then measuring gives the identical result, and this avoids a redundant
/// projection).
#[must_use]
pub fn measured_length(first: Point, second: Point, constraint: AxisConstraint) -> f64 {
    match constraint {
        AxisConstraint::Aligned => first.distance(second),
        AxisConstraint::Horizontal => (second.x - first.x).abs(),
        AxisConstraint::Vertical => (second.y - first.y).abs(),
    }
}

/// The total page-space length of a polyline through `points` — the value a
/// `PERIMETER` ce dimension
/// records before scaling (`Pass 107.0`). When `closed`, the segment from the
/// last vertex back to the first is included; that segment is the entire
/// difference between a perimeter and a path length.
///
/// # Why it lives here rather than on the enum
///
/// A shell needs the running total DURING the pick, before any ce dimension
/// exists to hold it — the operator is clicking around a footprint and the
/// number beside the cursor has to be the number the committed measurement
/// will print. One function, called from the preview and from
/// `DimensionKind::measured_points`,
/// is what makes those two the same number by construction rather than by two
/// implementations agreeing. Beside [`measured_length`] because it is the same
/// category of thing: a page-space measurement primitive with no opinion about
/// scale, units or annotations.
///
/// # No axis constraint, on purpose
///
/// [`measured_length`] takes an [`AxisConstraint`] because a linear dimension
/// can measure only the horizontal or vertical component of a span. A polyline
/// has no single axis, so summing projected segment lengths would produce a
/// number that is not the length of anything drawn — the exact disagreement
/// between a line and its own caption that `Pass 27.0` existed to fix.
///
/// Fewer than two points is `0.0`, not an error: a one-vertex polyline has no
/// segments, and a caller mid-pick legitimately holds one.
///
/// # Examples
///
/// ```
/// use pdfcer_geom::geometry::Point;
/// use pdfcer_vector::lines::polyline_length;
///
/// let square = [
///     Point::new(0.0, 0.0),
///     Point::new(10.0, 0.0),
///     Point::new(10.0, 10.0),
///     Point::new(0.0, 10.0),
/// ];
/// // Open: three sides.
/// assert_eq!(polyline_length(&square, false), 30.0);
/// // Closed: the fourth side joins back to the start.
/// assert_eq!(polyline_length(&square, true), 40.0);
/// assert_eq!(polyline_length(&square[..1], true), 0.0);
/// ```
#[must_use]
pub fn polyline_length(points: &[Point], closed: bool) -> f64 {
    if points.len() < 2 {
        return 0.0;
    }
    // `zip(skip(1))` rather than `windows(2)` indexing: the pairs are the same,
    // and this form has no index to be out of bounds, so it satisfies
    // `clippy::indexing_slicing` without an allow (ARCHITECTURE.md §10 —
    // panic-free by construction, not by inspection).
    let open: f64 = points
        .iter()
        .zip(points.iter().skip(1))
        .map(|(a, b)| a.distance(*b))
        .sum();
    if closed {
        // `last`/`first` are both present: the length check above guarantees
        // at least two vertices, so neither unwrap-shaped access can fail —
        // expressed with `map_or` so there is no panic path at all
        // (`docs/ARCHITECTURE.md` §10).
        open + points
            .last()
            .zip(points.first())
            .map_or(0.0, |(l, f)| l.distance(*f))
    } else {
        open
    }
}

/// The unsigned area enclosed by the closed polygon through `points`, in
/// square page units (the shoelace formula; the closing edge is implicit).
///
/// Winding does not matter: clockwise and counter-clockwise give the same
/// value. Fewer than three points enclose nothing and return `0.0`. A
/// self-intersecting outline's lobes of opposite winding subtract from each
/// other — the signed sum is what the shoelace formula measures.
///
/// ```
/// use pdfcer_geom::geometry::Point;
/// use pdfcer_vector::lines::polygon_area;
/// let square = [
///     Point::new(0.0, 0.0),
///     Point::new(72.0, 0.0),
///     Point::new(72.0, 72.0),
///     Point::new(0.0, 72.0),
/// ];
/// assert_eq!(polygon_area(&square), 5184.0);
/// let mut reversed = square;
/// reversed.reverse();
/// assert_eq!(polygon_area(&reversed), 5184.0);
/// ```
#[must_use]
pub fn polygon_area(points: &[Point]) -> f64 {
    if points.len() < 3 {
        return 0.0;
    }
    let twice: f64 = points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum();
    twice.abs() / 2.0
}

/// Perpendicular distance from `p` to segment `a`–`b`, and the closest point
/// ON the segment (clamped to its ends).
#[doc(hidden)] // workspace-internal: pdfcer-core's line picking, not API
pub fn distance_to_segment(p: Point, a: Point, b: Point) -> (f64, Point) {
    let (vx, vy) = (b.x - a.x, b.y - a.y);
    let len_sq = vx.mul_add(vx, vy * vy);
    if len_sq <= f64::EPSILON {
        return ((p.x - a.x).hypot(p.y - a.y), a);
    }
    let t = (((p.x - a.x) * vx) + ((p.y - a.y) * vy)) / len_sq;
    let t = t.clamp(0.0, 1.0);
    let proj = Point {
        x: vx.mul_add(t, a.x),
        y: vy.mul_add(t, a.y),
    };
    ((p.x - proj.x).hypot(p.y - proj.y), proj)
}
