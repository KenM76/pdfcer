//! Path node editing verb bodies over the session base (decision 230).
//!
//! Workspace-internal: `pdfcer_core::edit::NodesMut` is the public surface,
//! and each method there is a one-line delegator mapping [`ObjectEditError`]
//! onto `pdfcer_core::edit::EditError` variant for variant. Every verb is a
//! planner from this crate run through the shared surgery bodies, so the
//! wrapper's commit hooks and decomposition memo run as when the body lived
//! in core.

use pdfcer_model::content::ContentStream;
use pdfcer_session::kind::CommandKind;

use super::ObjectEditError;
use super::host::ObjectHost;
use super::surgery::{form_plan, form_surgery_inner, vector_surgery, vector_surgery_inner};
use crate::outcome::FormSurgeryOutcome;
use crate::{
    Handle, NodeKind, PageObjects, PathObject, PlannedEdit, Point, Segment, SegmentKind,
    VectorEditError, VectorObject, plan_convert_node, plan_convert_segment, plan_delete_node,
    plan_delete_subpath, plan_extend_path, plan_insert_node, plan_move_handle, plan_move_node,
    plan_move_nodes, plan_move_subpath, plan_open_subpath,
};

type Planner<'a> = &'a dyn Fn(&ContentStream, &PathObject) -> Result<PlannedEdit, VectorEditError>;

/// A path object by index, or the planner's own refusal. A leaf index inside
/// a form is reported as that in-form index, never as a page paint order.
fn path_at(model: &PageObjects, index: usize) -> Result<&PathObject, VectorEditError> {
    let count = model.objects.len();
    match model
        .objects
        .get(index)
        .ok_or(VectorEditError::ObjectOutOfRange { index, count })?
    {
        VectorObject::Path(p) => Ok(p),
        VectorObject::Text(_) => Err(VectorEditError::NotAPath {
            index,
            kind: "text",
        }),
        VectorObject::Image(_) => Err(VectorEditError::NotAPath {
            index,
            kind: "image",
        }),
    }
}

/// A one-segment path used to ask a planner whether a node can be extended.
fn probe() -> [Segment; 1] {
    [Segment::Line {
        to: Point::new(0.0, 0.0),
    }]
}

fn on_page<H: ObjectHost + ?Sized>(
    host: &mut H,
    kind: CommandKind,
    page_index: usize,
    object_index: usize,
    plan: Planner<'_>,
) -> Result<Vec<String>, ObjectEditError> {
    vector_surgery(host, kind, page_index, |stream, model| {
        Ok(plan(stream, path_at(model, object_index)?)?)
    })
}

fn in_form<H: ObjectHost + ?Sized>(
    host: &mut H,
    kind: CommandKind,
    page_index: usize,
    leaf_index: usize,
    plan: Planner<'_>,
) -> Result<FormSurgeryOutcome, ObjectEditError> {
    form_surgery_inner(host, kind, page_index, leaf_index, |stream, model, i| {
        Ok(plan(stream, path_at(model, i)?)?)
    })
}

fn check_on_page<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    object_index: usize,
    plan: Planner<'_>,
) -> Result<(), ObjectEditError> {
    vector_surgery_inner(host, None, page_index, |stream, model| {
        Ok(plan(stream, path_at(model, object_index)?)?)
    })
    .map(drop)
}

fn check_in_form<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    leaf_index: usize,
    plan: Planner<'_>,
) -> Result<(), ObjectEditError> {
    form_plan(host, page_index, leaf_index, None, |stream, model, i| {
        Ok(plan(stream, path_at(model, i)?)?)
    })
    .map(drop)
}

/// Body of `NodesMut::delete_node`.
///
/// # Errors
///
/// As that verb.
pub fn delete_node<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    object_index: usize,
    node_index: usize,
) -> Result<Vec<String>, ObjectEditError> {
    on_page(
        host,
        CommandKind::DeleteNode,
        page_index,
        object_index,
        &|s, p| plan_delete_node(s, p, node_index),
    )
}

/// Body of `NodesMut::delete_node_in_form`.
///
/// # Errors
///
/// As that verb.
pub fn delete_node_in_form<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    leaf_index: usize,
    node_index: usize,
) -> Result<FormSurgeryOutcome, ObjectEditError> {
    in_form(
        host,
        CommandKind::DeleteNode,
        page_index,
        leaf_index,
        &|s, p| plan_delete_node(s, p, node_index),
    )
}

/// Body of `NodesMut::delete_subpath`.
///
/// # Errors
///
/// As that verb.
pub fn delete_subpath<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    object_index: usize,
    subpath_index: usize,
) -> Result<Vec<String>, ObjectEditError> {
    on_page(
        host,
        CommandKind::DeleteSubpath,
        page_index,
        object_index,
        &|s, p| plan_delete_subpath(s, p, subpath_index),
    )
}

/// Body of `NodesMut::delete_subpath_in_form`.
///
/// # Errors
///
/// As that verb.
pub fn delete_subpath_in_form<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    leaf_index: usize,
    subpath_index: usize,
) -> Result<FormSurgeryOutcome, ObjectEditError> {
    in_form(
        host,
        CommandKind::DeleteSubpath,
        page_index,
        leaf_index,
        &|s, p| plan_delete_subpath(s, p, subpath_index),
    )
}

/// Body of `NodesMut::move_subpath`.
///
/// # Errors
///
/// As that verb.
pub fn move_subpath<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    object_index: usize,
    subpath_index: usize,
    dx: f64,
    dy: f64,
) -> Result<Vec<String>, ObjectEditError> {
    on_page(
        host,
        CommandKind::MoveSubpath,
        page_index,
        object_index,
        &|s, p| plan_move_subpath(s, p, subpath_index, dx, dy),
    )
}

/// Body of `NodesMut::move_subpath_in_form`.
///
/// # Errors
///
/// As that verb.
pub fn move_subpath_in_form<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    leaf_index: usize,
    subpath_index: usize,
    dx: f64,
    dy: f64,
) -> Result<FormSurgeryOutcome, ObjectEditError> {
    in_form(
        host,
        CommandKind::MoveSubpath,
        page_index,
        leaf_index,
        &|s, p| plan_move_subpath(s, p, subpath_index, dx, dy),
    )
}

/// Body of `NodesMut::move_node`.
///
/// # Errors
///
/// As that verb.
pub fn move_node<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    object_index: usize,
    node_index: usize,
    to: Point,
) -> Result<Vec<String>, ObjectEditError> {
    on_page(
        host,
        CommandKind::MoveNode,
        page_index,
        object_index,
        &|s, p| plan_move_node(s, p, node_index, to),
    )
}

/// Body of `NodesMut::move_node_in_form`.
///
/// # Errors
///
/// As that verb.
pub fn move_node_in_form<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    leaf_index: usize,
    node_index: usize,
    to: Point,
) -> Result<FormSurgeryOutcome, ObjectEditError> {
    in_form(
        host,
        CommandKind::MoveNode,
        page_index,
        leaf_index,
        &|s, p| plan_move_node(s, p, node_index, to),
    )
}

/// Body of `NodesMut::move_nodes`.
///
/// # Errors
///
/// As that verb.
pub fn move_nodes<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    object_index: usize,
    moves: &[(usize, Point)],
) -> Result<Vec<String>, ObjectEditError> {
    on_page(
        host,
        CommandKind::MoveNode,
        page_index,
        object_index,
        &|s, p| plan_move_nodes(s, p, moves),
    )
}

/// Body of `NodesMut::move_nodes_in_form`.
///
/// # Errors
///
/// As that verb.
pub fn move_nodes_in_form<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    leaf_index: usize,
    moves: &[(usize, Point)],
) -> Result<FormSurgeryOutcome, ObjectEditError> {
    in_form(
        host,
        CommandKind::MoveNode,
        page_index,
        leaf_index,
        &|s, p| plan_move_nodes(s, p, moves),
    )
}

/// Body of `NodesMut::move_handle`.
///
/// # Errors
///
/// As that verb.
pub fn move_handle<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    object_index: usize,
    node_index: usize,
    handle: Handle,
    to: Point,
) -> Result<Vec<String>, ObjectEditError> {
    on_page(
        host,
        CommandKind::MoveHandle,
        page_index,
        object_index,
        &|s, p| plan_move_handle(s, p, node_index, handle, to),
    )
}

/// Body of `NodesMut::move_handle_in_form`.
///
/// # Errors
///
/// As that verb.
pub fn move_handle_in_form<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    leaf_index: usize,
    node_index: usize,
    handle: Handle,
    to: Point,
) -> Result<FormSurgeryOutcome, ObjectEditError> {
    in_form(
        host,
        CommandKind::MoveHandle,
        page_index,
        leaf_index,
        &|s, p| plan_move_handle(s, p, node_index, handle, to),
    )
}

/// Body of `NodesMut::insert_node`.
///
/// # Errors
///
/// As that verb.
pub fn insert_node<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    object_index: usize,
    node_index: usize,
    t: f64,
) -> Result<Vec<String>, ObjectEditError> {
    on_page(
        host,
        CommandKind::InsertNode,
        page_index,
        object_index,
        &|s, p| plan_insert_node(s, p, node_index, t),
    )
}

/// Body of `NodesMut::insert_node_in_form`.
///
/// # Errors
///
/// As that verb.
pub fn insert_node_in_form<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    leaf_index: usize,
    node_index: usize,
    t: f64,
) -> Result<FormSurgeryOutcome, ObjectEditError> {
    in_form(
        host,
        CommandKind::InsertNode,
        page_index,
        leaf_index,
        &|s, p| plan_insert_node(s, p, node_index, t),
    )
}

/// Body of `NodesMut::convert_node`.
///
/// # Errors
///
/// As that verb.
pub fn convert_node<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    object_index: usize,
    node_index: usize,
    kind: NodeKind,
) -> Result<Vec<String>, ObjectEditError> {
    on_page(
        host,
        CommandKind::ConvertNode,
        page_index,
        object_index,
        &|s, p| plan_convert_node(s, p, node_index, kind),
    )
}

/// Body of `NodesMut::convert_node_in_form`.
///
/// # Errors
///
/// As that verb.
pub fn convert_node_in_form<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    leaf_index: usize,
    node_index: usize,
    kind: NodeKind,
) -> Result<FormSurgeryOutcome, ObjectEditError> {
    in_form(
        host,
        CommandKind::ConvertNode,
        page_index,
        leaf_index,
        &|s, p| plan_convert_node(s, p, node_index, kind),
    )
}

/// Body of `NodesMut::convert_segment`.
///
/// # Errors
///
/// As that verb.
pub fn convert_segment<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    object_index: usize,
    node_index: usize,
    kind: SegmentKind,
) -> Result<Vec<String>, ObjectEditError> {
    on_page(
        host,
        CommandKind::ConvertSegment,
        page_index,
        object_index,
        &|s, p| plan_convert_segment(s, p, node_index, kind),
    )
}

/// Body of `NodesMut::convert_segment_in_form`.
///
/// # Errors
///
/// As that verb.
pub fn convert_segment_in_form<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    leaf_index: usize,
    node_index: usize,
    kind: SegmentKind,
) -> Result<FormSurgeryOutcome, ObjectEditError> {
    in_form(
        host,
        CommandKind::ConvertSegment,
        page_index,
        leaf_index,
        &|s, p| plan_convert_segment(s, p, node_index, kind),
    )
}

/// Body of `NodesMut::extend_path`.
///
/// # Errors
///
/// As that verb.
pub fn extend_path<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    object_index: usize,
    node_index: usize,
    segments: &[Segment],
) -> Result<Vec<String>, ObjectEditError> {
    on_page(
        host,
        CommandKind::ExtendPath,
        page_index,
        object_index,
        &|s, p| plan_extend_path(s, p, node_index, segments),
    )
}

/// Body of `NodesMut::extend_path_in_form`.
///
/// # Errors
///
/// As that verb.
pub fn extend_path_in_form<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    leaf_index: usize,
    node_index: usize,
    segments: &[Segment],
) -> Result<FormSurgeryOutcome, ObjectEditError> {
    in_form(
        host,
        CommandKind::ExtendPath,
        page_index,
        leaf_index,
        &|s, p| plan_extend_path(s, p, node_index, segments),
    )
}

/// Body of `NodesMut::open_subpath`.
///
/// # Errors
///
/// As that verb.
pub fn open_subpath<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    object_index: usize,
    node_index: usize,
) -> Result<Vec<String>, ObjectEditError> {
    on_page(
        host,
        CommandKind::OpenSubpath,
        page_index,
        object_index,
        &|s, p| plan_open_subpath(s, p, node_index),
    )
}

/// Body of `NodesMut::open_subpath_in_form`.
///
/// # Errors
///
/// As that verb.
pub fn open_subpath_in_form<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    leaf_index: usize,
    node_index: usize,
) -> Result<FormSurgeryOutcome, ObjectEditError> {
    in_form(
        host,
        CommandKind::OpenSubpath,
        page_index,
        leaf_index,
        &|s, p| plan_open_subpath(s, p, node_index),
    )
}

/// Body of `NodesMut::can_extend_path`.
///
/// # Errors
///
/// As that verb.
pub fn can_extend_path<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    object_index: usize,
    node_index: usize,
) -> Result<(), ObjectEditError> {
    check_on_page(host, page_index, object_index, &|s, p| {
        plan_extend_path(s, p, node_index, &probe())
    })
}

/// Body of `NodesMut::can_extend_path_in_form`.
///
/// # Errors
///
/// As that verb.
pub fn can_extend_path_in_form<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    leaf_index: usize,
    node_index: usize,
) -> Result<(), ObjectEditError> {
    check_in_form(host, page_index, leaf_index, &|s, p| {
        plan_extend_path(s, p, node_index, &probe())
    })
}

/// Body of `NodesMut::can_open_subpath`.
///
/// # Errors
///
/// As that verb.
pub fn can_open_subpath<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    object_index: usize,
    node_index: usize,
) -> Result<(), ObjectEditError> {
    check_on_page(host, page_index, object_index, &|s, p| {
        plan_open_subpath(s, p, node_index)
    })
}

/// Body of `NodesMut::can_open_subpath_in_form`.
///
/// # Errors
///
/// As that verb.
pub fn can_open_subpath_in_form<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    leaf_index: usize,
    node_index: usize,
) -> Result<(), ObjectEditError> {
    check_in_form(host, page_index, leaf_index, &|s, p| {
        plan_open_subpath(s, p, node_index)
    })
}
