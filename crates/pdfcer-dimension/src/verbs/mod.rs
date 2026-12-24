//! ce dimension verb bodies over the session base (decision 230).
//!
//! Workspace-internal: `pdfcer_core::edit::Dimensions` and `DimensionsMut`
//! are the public surface, and each of their methods is a delegator mapping
//! `DimensionEditError` onto `pdfcer_core::edit::EditError` variant for
//! variant. An edit takes any
//! [`SessionHost`](pdfcer_session::apply::SessionHost), so the wrapper's
//! commit hooks run exactly as they do for any other command.
//!
//! An edit that moves or removes geometry other ce dimensions are anchored
//! to returns what became of those anchors beside its own result.

mod anchors;
mod author;
mod centre;
pub mod dimension_handle;
mod edits;
mod error;
mod groups;
mod label;
mod model;
mod paste_anchors;
mod read;
mod vertex;

pub use anchors::{
    add_dimension_anchored, check_anchor, detach_for_delete, dimension_anchors, dimension_page,
    measured_label, set_dimension_anchor, solve_record,
};
pub use author::{add_dimension, delete_dimension, place_dimension};
pub use centre::{
    CentreMarkHost, CentreMarkOutcome, centre_mark_host, set_centre_mark, set_circular_circle_shown,
};
pub use edits::{
    DimensionRotate, move_dimension, rotate_dimension, set_dimension_area, set_dimension_display,
    set_dimension_extension_gap, set_dimension_style,
};
pub use error::DimensionEditError;
pub use groups::{
    GroupDeletion, add_dimension_group_like, add_dimension_group_with_format,
    add_dimension_group_with_scale, delete_dimension_group_with, rename_dimension_group,
    set_dimension_group, set_group_scale, set_group_standard, set_group_style, set_group_unit,
    toggle_dimension_layer,
};
pub use label::{DimensionLabelChange, MAX_DIMENSION_LABEL, set_dimension_label};
pub use model::{
    catalog_write, check_sidecar, read_model, regenerate_writes, try_read_model, user_unit,
};
pub use paste_anchors::attach_pasted_anchors;
pub use read::{
    dimension_display, dimension_for_annotation, dimension_groups_on_page, dimension_preview,
    dimension_rects, is_measure_kind_form, new_dimension_preview, new_dimension_preview_on,
};
pub use vertex::{VertexEdit, VertexOutcome, apply_vertex_edit, vertex_edit_preview};

/// The smallest arc radius a placement drag may leave an angular ce
/// dimension with, in points.
///
/// A drag is a delta, so an operator can pull an arc inward past its own
/// vertex. A zero or negative radius collapses the mark onto the apex with no
/// handle left to drag it back out; clamped rather than refused, because
/// overshooting a drag is not a request that deserves an error.
pub const MIN_DIMENSION_ARC_RADIUS: f64 = 4.0;
