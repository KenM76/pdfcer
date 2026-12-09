//! Moving, inserting and removing a ce dimension's vertices.

use pdfcer_geom::geometry::Point;
use pdfcer_session::apply::SessionHost;
use pdfcer_session::kind::{CommandKind, VertexEditKind};
use pdfcer_session::session::SessionCore;

use super::DimensionEditError as E;
use super::anchors::{follow_anchors, reindex_anchors};
use super::centre::check_centre_kind;
use super::model::{commit_model, group_of, open_model, read_model, style_of};
use crate::sidecar::usable_page_value;
use crate::{DimensionId, DimensionKind, Resolved};

/// One edit to one vertex of a ce dimension: what
/// [`vertex_edit_preview`] and [`CommandKind::EditDimensionVertex`] name.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum VertexEdit {
    /// Move the vertex at `index` by a page-space `(dx, dy)`. Re-measures.
    Move {
        /// Which vertex.
        index: usize,
        /// Page-space x displacement, points.
        dx: f64,
        /// Page-space y displacement, points.
        dy: f64,
    },
    /// Insert a new vertex immediately after `after`, at page-space `at`.
    ///
    /// `after == len - 1` appends: a point on the closing segment of a closed
    /// perimeter, or an extension of an open path.
    Insert {
        /// The index of the first vertex of the segment being split.
        after: usize,
        /// Where the new vertex goes, page space, points.
        at: Point,
    },
    /// Remove the vertex at `index`. Refuses below the minimum for the shape.
    Remove {
        /// Which vertex.
        index: usize,
    },
}

impl VertexEdit {
    /// Which of the three this is, without its payload: what an undo entry
    /// records.
    #[must_use]
    pub const fn kind(self) -> VertexEditKind {
        match self {
            Self::Move { .. } => VertexEditKind::Moved,
            Self::Insert { .. } => VertexEditKind::Inserted,
            Self::Remove { .. } => VertexEditKind::Removed,
        }
    }

    /// The vertex index this edit names; for [`Self::Insert`], the first
    /// vertex of the segment being split.
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Move { index, .. } | Self::Remove { index } => index,
            Self::Insert { after, .. } => after,
        }
    }
}

/// What a vertex edit did, or would do.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct VertexOutcome {
    /// How many vertices the ce dimension has after the edit.
    ///
    /// Always 2 for a linear ce dimension or a centre line, whose count is
    /// structural.
    pub vertices: usize,
    /// Whether the shape closes. Always `false` for a linear ce dimension.
    pub closed: bool,
    /// The displayed value after the edit, as the baked `/AP` writes it.
    ///
    /// **Empty for a centre line**, which measures nothing and draws no label.
    pub label: String,
    /// The displayed value before the edit; empty for a centre line.
    pub previous_label: String,
}

/// Refuse an area ce dimension that encloses nothing: an open path, or fewer
/// than three vertices. Every other kind passes.
pub(super) fn check_area_kind(kind: &DimensionKind) -> Result<(), E> {
    match kind {
        DimensionKind::Perimeter {
            closed: false,
            area: true,
            ..
        } => Err(E::AreaNeedsClosedOutline),
        DimensionKind::Perimeter {
            points, area: true, ..
        } if points.len() < 3 => Err(E::AreaNeedsThreeVertices {
            vertices: points.len(),
        }),
        _ => Ok(()),
    }
}

/// Commit one vertex edit, with the ce dimensions anchored to it following.
///
/// # Errors
///
/// As `pdfcer_core::edit::DimensionsMut::move_dimension_vertex`,
/// `insert_dimension_vertex` and `remove_dimension_vertex`.
pub fn apply_vertex_edit<H: SessionHost + ?Sized>(
    host: &mut H,
    dimension: DimensionId,
    edit: VertexEdit,
) -> Result<(VertexOutcome, Vec<Resolved>), E> {
    let core = host.core();
    let (outcome, kind) = plan(core, dimension, edit)?;
    let mut model = read_model(core);
    if let Some(d) = model.dimension_mut(dimension) {
        d.kind = kind;
        reindex_anchors(&mut d.anchors, edit);
    }
    let (ids, followed) = follow_anchors(core, &mut model, dimension);
    let kind = CommandKind::EditDimensionVertex {
        edit: edit.kind(),
        index: edit.index(),
    };
    commit_model(host, &model, &ids, kind)?;
    Ok((outcome, followed))
}

/// What a vertex edit would do, refusals included.
///
/// # Errors
///
/// As [`apply_vertex_edit`].
pub fn vertex_edit_preview(
    core: &SessionCore,
    dimension: DimensionId,
    edit: VertexEdit,
) -> Result<VertexOutcome, E> {
    plan(core, dimension, edit).map(|(outcome, _)| outcome)
}

/// A vertex edit's outcome and the geometry it leaves.
fn plan(
    core: &SessionCore,
    dimension: DimensionId,
    edit: VertexEdit,
) -> Result<(VertexOutcome, DimensionKind), E> {
    let model = open_model(core)?;
    let record = model
        .dimension(dimension)
        .ok_or(E::no_dimension(dimension))?;
    let style = style_of(core, group_of(&model, record)?, record);
    // Centre geometry measures nothing; `display_on` would still format its
    // length.
    let label_of = |kind: &DimensionKind| {
        if kind.is_centre_geometry() {
            String::new()
        } else {
            kind.display_on(style.user_unit, style.scale, style.format)
                .text
        }
    };
    let previous_label = label_of(&record.kind);
    let after = vertex_edited_kind(dimension, &record.kind, edit)?;
    let (vertices, closed) = after.polyline().map_or((2, false), |(p, c)| (p.len(), c));
    let outcome = VertexOutcome {
        vertices,
        closed,
        label: label_of(&after),
        previous_label,
    };
    Ok((outcome, after))
}

/// Apply a [`VertexEdit`] to a [`DimensionKind`], or say precisely why it
/// cannot be applied.
///
/// A free function rather than a method on the enum because its refusals name
/// a [`DimensionId`], which belongs to the record, not the geometry. Pure, so
/// [`vertex_edit_preview`] and the three vertex verbs
/// share it exactly.
///
/// # The minimum vertex counts, and why they differ
///
/// An OPEN path needs **two** vertices, because one vertex has no segment and
/// therefore no length. A CLOSED one needs **three**, because two closed
/// vertices trace a line there and back: it draws as a single stroke and
/// prints twice the distance between two points.
///
/// # Errors
///
/// [`E::DimensionHasNoVertices`] for a circular, angular or
/// centre-mark ce dimension; [`E::DimensionVertexCountFixed`] for
/// insert/remove on a linear ce dimension or a centre line;
/// [`E::VertexIndexOutOfRange`]; [`E::VertexNotPlaceable`] for
/// a non-finite or absurd coordinate; [`E::PerimeterWouldBeDegenerate`]
/// for a removal below the minimum; [`E::CentreGeometryDegenerate`]
/// for a centre line whose ends would coincide.
fn vertex_edited_kind(
    id: DimensionId,
    kind: &DimensionKind,
    edit: VertexEdit,
) -> Result<DimensionKind, E> {
    match kind {
        DimensionKind::Perimeter {
            points,
            closed,
            area,
            offset,
            text_along,
        } => Ok(DimensionKind::Perimeter {
            points: perimeter_edited(id, points, *closed, edit)?,
            closed: *closed,
            area: *area,
            offset: *offset,
            text_along: *text_along,
        }),
        DimensionKind::Linear {
            a,
            b,
            constraint,
            offset,
            text_along,
            extension_gap,
        } => {
            let (a, b) = two_ends_edited(id, *a, *b, edit)?;
            Ok(DimensionKind::Linear {
                a,
                b,
                // Untouched: the constraint is the operator's decision at
                // placement, and dragging one end is not a request to revoke
                // it. A Horizontal ce dimension re-measures its new span.
                constraint: *constraint,
                offset: *offset,
                text_along: *text_along,
                extension_gap: *extension_gap,
            })
        }
        DimensionKind::CentreLine { a, b } => {
            let (a, b) = two_ends_edited(id, *a, *b, edit)?;
            let edited = DimensionKind::CentreLine { a, b };
            check_centre_kind(&edited)?;
            Ok(edited)
        }
        DimensionKind::Circular { .. }
        | DimensionKind::Angular { .. }
        | DimensionKind::CentreMark { .. } => Err(E::DimensionHasNoVertices { id: id.0 }),
    }
}

/// The guard every written coordinate must pass. `usable_page_value` is the
/// sidecar reader's own test, so a coordinate the reader would reject is one
/// the writer refuses (R92).
fn placeable(id: DimensionId, p: Point) -> Result<Point, E> {
    if usable_page_value(p.x) && usable_page_value(p.y) {
        Ok(p)
    } else {
        Err(E::VertexNotPlaceable {
            id: id.0,
            x: p.x,
            y: p.y,
        })
    }
}

fn out_of_range(id: DimensionId, index: usize, count: usize) -> E {
    E::VertexIndexOutOfRange {
        id: id.0,
        index,
        count,
    }
}

fn perimeter_edited(
    id: DimensionId,
    points: &[Point],
    closed: bool,
    edit: VertexEdit,
) -> Result<Vec<Point>, E> {
    let mut points = points.to_vec();
    let count = points.len();
    match edit {
        VertexEdit::Move { index, dx, dy } => {
            let slot = points
                .get_mut(index)
                .ok_or_else(|| out_of_range(id, index, count))?;
            *slot = placeable(id, Point::new(slot.x + dx, slot.y + dy))?;
        }
        VertexEdit::Insert { after, at } => {
            if after >= count {
                return Err(out_of_range(id, after, count));
            }
            points.insert(after.saturating_add(1), placeable(id, at)?);
        }
        VertexEdit::Remove { index } => {
            if index >= count {
                return Err(out_of_range(id, index, count));
            }
            let minimum = if closed { 3 } else { 2 };
            let remaining = count.saturating_sub(1);
            if remaining < minimum {
                return Err(E::PerimeterWouldBeDegenerate {
                    id: id.0,
                    shape: if closed { "closed" } else { "open" },
                    remaining,
                    minimum,
                });
            }
            points.remove(index);
        }
    }
    Ok(points)
}

/// A two-point kind (linear ce dimension, centre line): index 0 is `a` and 1
/// is `b`, the pick order, so handles drawn in vertex order sit where the
/// operator clicked. The count is structural, so insert and remove refuse.
fn two_ends_edited(
    id: DimensionId,
    a: Point,
    b: Point,
    edit: VertexEdit,
) -> Result<(Point, Point), E> {
    match edit {
        VertexEdit::Move { index: 0, dx, dy } => {
            Ok((placeable(id, Point::new(a.x + dx, a.y + dy))?, b))
        }
        VertexEdit::Move { index: 1, dx, dy } => {
            Ok((a, placeable(id, Point::new(b.x + dx, b.y + dy))?))
        }
        VertexEdit::Move { index, .. } => Err(out_of_range(id, index, 2)),
        VertexEdit::Insert { .. } | VertexEdit::Remove { .. } => {
            Err(E::DimensionVertexCountFixed { id: id.0, count: 2 })
        }
    }
}
