//! The dimension kinds: the geometry each dimension variant carries.

use super::*;

/// The immutable geometry a dimension stores (decision 011 §2.3 value model:
/// geometry is stored, the displayed value is derived). Radius vs diameter is
/// a *display-only* toggle on the same [`Self::Circular`] geometry (ui-spec
/// §1.1) — never a separate fit.
///
/// # NOT `Copy`, deliberately
///
/// [`Self::Perimeter`] holds a `Vec<Point>`, so the enum cannot be `Copy`.
///
/// The alternative was offered by the consuming shell and considered
/// seriously: keep the enum `Copy` by holding the vertices in
/// [`DimensionModel`] and referencing them from the variant by id. It was
/// **refused**, because it splits ONE ce dimension's geometry across two
/// containers. The sidecar would serialise two arrays that must stay in step,
/// `pdfcer_core::edit::EditSession`'s undo log would have to revert two of them
/// atomically, and the invariant this whole subsystem exists to hold — *the
/// drawn shape is exactly the thing measured* — would become a join between
/// two tables rather than a property of one value. A bounded inline array was
/// refused for the shell's own stated reason: a footprint traced around a
/// building runs to thirty-odd vertices and any cap is a cap somebody hits.
///
/// `Copy` is a promise that a bit-copy is the right way to duplicate a value.
/// A thirty-vertex polyline is not that, so the honest type is not `Copy` and
/// the ~40 mechanical `.clone()`s are the price of saying so once.
#[derive(Debug, Clone, PartialEq)]
pub enum DimensionKind {
    /// A linear dimension between two page-space points under an axis
    /// constraint. The stored measured length is
    /// `measured_length(a, b, constraint)` (points).
    Linear {
        /// First picked point (page space, points).
        a: Point,
        /// Second picked point (page space, points).
        b: Point,
        /// The alignment constraint (Aligned / Horizontal / Vertical).
        constraint: AxisConstraint,
        /// Signed standoff of the dimension line from point `a`, along the
        /// constraint's canonical normal, in points (Pass 27.0).
        ///
        /// # Why a scalar based at `a`, and why the default is exactly zero
        ///
        /// The dimension line does not run between the picked points — it runs
        /// PARALLEL to the constraint axis, offset away from the drawing, with
        /// extension (witness) lines reaching back to the points. This is the
        /// distance it stands off by. Positive is up (horizontal dimensions)
        /// or right (vertical ones); see [`DimensionKind::axis_frame`], whose
        /// normal is canonicalised so the sign does not depend on which point
        /// the operator clicked first.
        ///
        /// The default is **0.0**, which places the dimension line through `a`
        /// — reproducing exactly what the tool's own preview already draws. So
        /// an existing ce dimension deserialised without this key looks
        /// identical to how it looked before the field existed, and the
        /// sidecar migration costs nothing.
        offset: f64,
        /// Signed position of the value TEXT along the dimension line,
        /// measured from its midpoint, in points (Pass 27.1).
        ///
        /// # Why this is a second field and not folded into `offset`
        ///
        /// SolidWorks stores a dimension's placement as a POINT — its API
        /// takes one (`AddDimension2(x, y, z)`, "the text-placement point").
        /// In the dimension's own frame that point has two components: how far
        /// the line stands off the drawing (perpendicular, [`Self::Linear`]'s
        /// `offset`) and where the number sits along it (parallel, this). One
        /// drag sets both, which is what makes a SolidWorks dimension drag feel
        /// like moving an object rather than operating two controls.
        ///
        /// Keeping them as separate scalars rather than storing the raw point
        /// means neither can drift out of the frame when the picks or the
        /// constraint change — the point would have to be re-projected, and a
        /// re-projection that ever disagreed with the geometry would put the
        /// text somewhere the operator never dropped it.
        ///
        /// 0.0 is centred, which is where every dimension authored before this
        /// field existed puts its label.
        text_along: f64,
        /// Per-end extension-line gap in points, indexed by [`DimensionEnd`]
        /// (`[a, b]`); `None` ⇒ the drafting standard's
        /// ([`crate::DimensionStyle::extension_metrics`]).
        ///
        /// Stored on the kind, beside the placement scalars, because it is
        /// per-instance geometry: placement, re-bake and group restyle carry
        /// it the way they carry `text_along`. Set it through
        /// `EditSession::dimensions_mut().set_dimension_extension_gap`, which
        /// refuses a value the extension line could not be drawn with.
        extension_gap: [Option<f64>; 2],
    },
    /// A radius/diameter dimension over a best-fit circle. Stores the fit
    /// (centre + radius + residual — the residual surfaced per decision 011
    /// §2.3) and whether the DISPLAY is diameter (`2×radius`) or radius.
    Circular {
        /// The fitted circle (page space, points).
        fit: FitCircle,
        /// `true` ⇒ display the diameter; `false` ⇒ the radius.
        show_diameter: bool,
        /// Whether the circle outline is drawn. `false` hides it and leaves
        /// the leader, label and any centre mark; a sidecar without the key
        /// reads `true`. Set it with
        /// `EditSession::dimensions_mut().set_circular_circle_shown`.
        show_circle: bool,
        /// Direction of the leader from the centre, in degrees
        /// counter-clockwise from page +x. `0.0` is where every circular ce
        /// dimension authored before this field existed draws its leader.
        leader_angle: f64,
        /// How far past the rim the text sits along the leader, in points;
        /// negative puts it inside the circle. `None` is the midpoint of the
        /// radius leader (`-radius / 2`). Clamped at draw time to the centre
        /// (radius) or the opposite rim (diameter): see
        /// [`Self::circular_text_distance`].
        ///
        /// Past the rim, the leader runs from the text to the rim with the
        /// arrow pointing at the centre. Inside, a radius runs centre to rim
        /// and a diameter crosses rim to rim through the centre.
        text_distance: Option<f64>,
        /// The centre mark drawn with this ce dimension, or `None` for none.
        ///
        /// A field rather than a second, linked record: the diameter and its
        /// mark are one object to the operator, so they place, move, rotate,
        /// delete and undo as one record with no link to keep in step.
        /// [`Self::CentreMark`] is the same mark without a measurement.
        centre_mark: Option<crate::centre::CentreMarkSpec>,
    },
    /// An ANGLE between two lines the operator picked (`Pass 68.0`).
    ///
    /// # Why the rays are stored, not the two source lines
    ///
    /// The two picked lines bound four angles, and which one the operator
    /// meant was decided at pick time by where they clicked
    /// (`pdfcer_core::vector::linepick`). Storing the lines would throw that
    /// decision away and force every later regeneration to re-derive it —
    /// re-deriving a choice the operator already made is how a dimension
    /// silently becomes a different dimension after a scale change.
    ///
    /// So the resolved answer is stored: the apex, and a unit direction along
    /// each arm pointing INTO the measured wedge. The angle is the one
    /// between those two rays, always, with no further interpretation.
    ///
    /// # An angle does NOT scale
    ///
    /// This is the one place the ce-dimension value model genuinely differs.
    /// [`Self::measured_points`] returns a length that the group's scale
    /// multiplies — 100 points at 1:50 is 5000 units. An angle is invariant
    /// under uniform scaling: 30° on a drawing at 1:50 is 30°, not 1500 of
    /// anything. [`DimensionModel::display`] therefore branches here and never
    /// applies scale, and [`Self::measured_points`] returns the DEGREES so no
    /// caller can silently feed an angle into the length formatter and get a
    /// plausible, wrong number out.
    Angular {
        /// Where the two lines cross, page space. May be virtual — outside
        /// both picked segments — which is normal in CAD drawings.
        apex: Point,
        /// Unit direction of the first arm, from `apex` into the wedge.
        dir_a: Point,
        /// Unit direction of the second arm, from `apex` into the wedge.
        dir_b: Point,
        /// Radius of the dimension ARC from the apex, in points.
        ///
        /// The angular analogue of [`Self::Linear`]'s `offset`: how far the
        /// drawn arc stands off from the vertex. Same role, same one-drag
        /// placement model, different geometry — an arc has a radius where a
        /// linear dimension has a perpendicular standoff.
        radius: f64,
        /// Signed position of the value text ALONG the arc, in degrees from
        /// the arc's midpoint.
        ///
        /// Degrees rather than points so the label keeps its position on the
        /// arc when the radius changes, which is what an operator expects
        /// when they drag the arc further out.
        text_along: f64,
    },
    /// A **perimeter / path length** over a picked polyline (`Pass 107.0`) —
    /// the sum of every segment, printed as ONE number.
    ///
    /// # The operator's ask, and why it could not be composed
    ///
    /// > *"give me perimeter measuring tool as well where I click around to
    /// > make a shape and it adds the distance of all the segments together
    /// > for the dimension display … this should come with all the scaling
    /// > options of the other dimension tools."*
    /// > — Ken, 2026-08-20
    ///
    /// The last clause is the one that decides this is a [`DimensionKind`]
    /// rather than a markup annotation carrying a number in its `/Contents`:
    /// group scale, unit, [`NumberFormat`], drafting standard, layer and the
    /// `Pass 69.0` style cascade all hang off a ce dimension's group, and a
    /// number the engine does not own is a caption rather than a measurement
    /// — it cannot be re-measured when the group's scale is calibrated later.
    ///
    /// Three chained [`Self::Linear`] ce dimensions would print three labels
    /// where the ask is one, and a shared endpoint would move in two commands
    /// so an undo could leave the chain broken. A single [`Self::Linear`]
    /// whose `a`/`b` were stretched to fake the total would fabricate
    /// geometry — the drawn line would not be the thing measured, which is
    /// the exact invariant [`Self::linear_geometry`]'s doc comment exists to
    /// hold.
    ///
    /// # Open and closed are ONE kind with a flag, not two kinds
    ///
    /// `closed: true` is a perimeter (a fence run around a footprint);
    /// `closed: false` is a path length (a pipe run, a cable route). They
    /// differ by exactly one segment — the one from the last vertex back to
    /// the first — and by the annotation subtype that carries them
    /// (`/Polygon` vs `/PolyLine`, ISO 32000-1 §12.5.6.9 Table 178). Every
    /// other property, every verb and every formatting path is identical, so
    /// splitting them into two variants would duplicate all of that to
    /// express one boolean.
    Perimeter {
        /// The picked vertices, in pick order, page space, points.
        ///
        /// **At least two** for an open path and **at least three** for a
        /// closed one — enforced at the verbs that can shorten the list
        /// (`EditSession::dimensions_mut().remove_dimension_vertex`) rather
        /// than by this type, because a `Vec` cannot express the bound and a
        /// wrapper that could would have to be constructible by the shell
        /// anyway. [`Self::measured_points`] is defined for a shorter list
        /// (it sums what is there, which is 0.0 for one vertex); it is the
        /// DRAWING and the file that would be degenerate.
        points: Vec<Point>,
        /// Whether the last vertex joins back to the first.
        ///
        /// When `true` the closing segment is part of the measured total and
        /// the annotation is authored as a `/Polygon`; when `false` it is
        /// not, and the annotation is a `/PolyLine`.
        closed: bool,
        /// Whether this ce dimension reports the ENCLOSED AREA of the closed
        /// outline instead of its perimeter.
        ///
        /// A flag rather than a separate kind because the geometry, the
        /// annotation (`/Polygon` + `/IT /PolygonDimension`, ISO 32000-1
        /// §12.5.6.9 Table 178), vertex editing, placement and the transforms
        /// are all identical; only the measured quantity changes. The spec has
        /// no `PolygonAreaDimension` intent, so which quantity is displayed is
        /// recorded in the `/PieceInfo` sidecar.
        ///
        /// Meaningful only with `closed: true` and **at least three** vertices;
        /// `EditSession::dimensions_mut().add_dimension` and
        /// `EditSession::dimensions_mut().set_dimension_area` refuse anything
        /// else by name. The value is [`pdfcer_geom::lines::polygon_area`] in
        /// square points, scaled by the group's scale squared.
        area: bool,
        /// The label's displacement from the vertex centroid, ALONG PAGE +y.
        ///
        /// # Why the centroid, and why page axes rather than a shape axis
        ///
        /// [`Self::Linear`] measures the standoff along its own constraint
        /// normal, because a linear dimension HAS one axis and the number
        /// belongs beside it. A polyline has as many axes as it has segments.
        /// The two candidate conventions were *the longest segment's frame*
        /// (CAD-conventional) and *the vertex centroid* — and the deciding
        /// property is that this kind's headline feature is **vertex
        /// editing**. Under the longest-segment convention, dragging one
        /// corner can change WHICH segment is longest, and the label
        /// teleports across the shape for a reason no operator can see.
        /// Under the centroid convention the label drifts smoothly with the
        /// shape, which is what dragging a corner should look like.
        ///
        /// So the anchor is `centroid + (text_along, offset)` in page axes,
        /// which also means `EditSession::dimensions_mut().place_dimension`
        /// carries this kind with no new fields and no new semantics: a drag
        /// still resolves to one `(offset, text_along)` pair.
        offset: f64,
        /// The label's displacement from the vertex centroid, ALONG PAGE +x.
        ///
        /// Named `text_along` to match [`Self::Linear`] and [`Self::Angular`]
        /// so `EditSession::dimensions_mut().place_dimension`'s two arguments
        /// mean the same thing on every placeable kind. See [`Self::Perimeter::offset`]
        /// for why the pair is page-axis-relative here and frame-relative
        /// there.
        text_along: f64,
    },
    /// A CENTRE LINE: construction geometry midway between two lines,
    /// authored by [`crate::centre::author_centre_line`]. Measures nothing,
    /// so it has no label, no `/Measure` and no placement.
    ///
    /// The resolved ends are stored, not the two source lines, for the reason
    /// [`Self::Angular`] stores rays: the overlap and overshoot were decided
    /// at pick time, and re-deriving them later could draw a different line.
    /// Drawn with [`crate::DimensionStyle::centre_line_stroke`].
    CentreLine {
        /// First end, page space, points.
        a: Point,
        /// Second end, page space, points.
        b: Point,
    },
    /// A CENTRE MARK alone: the drafting cross at a circle's or arc's
    /// centre, sized by [`crate::DimensionStyle::centre_mark_size`]. Measures
    /// nothing. A mark with a measurement is
    /// [`Self::Circular`] with `centre_mark` set.
    CentreMark {
        /// The circle the mark is for; its centre places the cross and its
        /// radius bounds the extension lines.
        fit: FitCircle,
        /// Orientation and extension lines.
        mark: crate::centre::CentreMarkSpec,
    },
}
