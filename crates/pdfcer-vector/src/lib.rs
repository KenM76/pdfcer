//! Vector objects for pdfcer: reading a page's content as selectable
//! objects, and planning every edit made to them.
//!
//! - [`decompose`](mod@decompose) reads a content stream (ISO 32000-1 §8) into
//!   path, image and text objects with user-space nodes, effective CTM, paint
//!   state and the content-token range that is each object's editing handle.
//!   It never rewrites a byte.
//! - [`hit`] and [`linepick`] answer point and marquee picks in page space;
//!   [`snap`] computes the fixed-priority snap targets and the H/V
//!   constraint; [`centerline`] derives a thin bar's midline (an inferred
//!   candidate, disclosed, never auto-applied).
//! - [`edit`] plans node, path, text-run, transform, paint and layer edits as
//!   byte splices over the content stream; [`clip`] is the object clipboard
//!   format; grouping, restacking and stroke-style planning sit beside them.
//!   Plans are pure: `pdfcer-core`'s `EditSession` applies them, so undo,
//!   save and the dirty set stay in one place.
//! - [`stroke`] holds the dash pattern and stroke-scale measures;
//!   [`hand_sig`] finds the hand-signature marks a page paints.
//!
//! The decomposition uses the same construction primitives
//! ([`geometry::cubic_from_v`], [`geometry::cubic_from_y`],
//! [`geometry::rect_corners`]) and `cm` composition as `pdfcer-render`'s
//! interpreter, and a cross-check test there compares the two on the vector
//! fixtures, so the object model and the render agree by construction.
//!
//! `pdfcer-core` re-exports this crate's surface at `pdfcer_core::vector`
//! and `hand_sig` as `pdfcer_core::hand_sig`. No GUI or network dependency.

#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented
)]

pub mod annot_outcome;
pub mod annot_review;
pub mod centerline;
pub mod clip;
pub mod decompose;
pub mod edit;
pub use pdfcer_geom::geometry;
#[doc(hidden)] // workspace-internal: pdfcer-core's grouping verbs, not API
pub mod group;
#[doc(hidden)] // workspace-internal: pdfcer-core's grouping verbs
pub mod group_shape;
pub mod hand_sig;
pub mod hit;
mod image_hit;
pub use pdfcer_geom::lines;
/// Picking a straight LINE (two endpoints) rather than a point, and deciding
/// whether two of them are parallel or meet at an angle — the pick model a
/// CAD-style "dimension between these two edges" workflow needs.
pub mod linepick;
pub mod markup_options;
pub mod outcome;
pub mod page_memo;
mod path_geom;
#[doc(hidden)] // workspace-internal: resource renaming for pdfcer-core, not API
pub mod rename;
#[doc(hidden)] // workspace-internal: pdfcer-core's restack verb, not API
pub mod restack;
mod restack_reset;
mod restack_state;
pub mod snap;
#[doc(hidden)] // workspace-internal: pdfcer-core's markup snapping, not API
pub mod snap_annot;
mod snap_coincide;
#[doc(hidden)] // workspace-internal: pdfcer-core's hidden-annotation test, not API
pub mod snap_page;
mod snap_source;
pub mod stroke;
mod stroke_style;
#[doc(hidden)] // workspace-internal: pdfcer-core's stroke-style verbs
pub mod style_wrap;
#[doc(hidden)] // workspace-internal: used by pdfcer-core's vector module, not API
pub mod text_inherited;
pub mod text_locate;
#[doc(hidden)]
pub mod verbs;

pub use centerline::{
    CENTERLINE_ASPECT_THRESHOLD, CenterlineCandidate, derive_from_path, page_candidates,
};
pub use clip::{
    CLIP_MAGIC, CLIP_VERSION, CLIP_VERSION_PRE_ANCHORS, CLIP_VERSION_PRE_DIMENSION_CARRY,
    CLIP_VERSION_PRE_LABEL_OVERRIDE, CLIP_VERSION_PRE_MARKUP_CARRY, CLIP_VERSION_PRE_REPLY_COUNT,
    ClipAnnotation, ClipBinding, ClipError, ClipItem, ClipObject, ClipPdf, ObjectClip, PastePlan,
    plan_paste,
};
pub use decompose::{
    DecomposeDiagnostics, DevicePaintSpace, DocumentFonts, DocumentXObjects, FillRule,
    FontResolver, FormLeaf, ImageObject, ImageSource, MAX_FONT_NAME_BYTES, MAX_NODES, MAX_OBJECTS,
    MAX_TEXT_PREVIEW_CHARS, MAX_TEXT_PREVIEW_PAGE_CHARS, NoFonts, NoXObjects, PageObjects,
    PaintStyle, PathObject, PathPaint, RunPositioning, Segment, Subpath, TextBoundsBasis, TextFont,
    TextObject, TextPreview, TextRun, TokenRange, VectorObject, XObjectResolver, XObjectShape,
    decompose, decompose_page, decompose_with_fonts,
};
pub use edit::{
    Handle, LineSplitOptions, MixedSelection, NodeKind, PlannedEdit, SegmentKind, SingularPolicy,
    SplitGranularity, TransformOptions, VectorEditError, anchor_count, object_move_refusal,
    plan_convert_node, plan_convert_segment, plan_delete, plan_delete_many, plan_delete_node,
    plan_delete_subpath, plan_delete_text_run, plan_extend_path, plan_insert_node, plan_move,
    plan_move_handle, plan_move_many, plan_move_node, plan_move_nodes, plan_move_objects,
    plan_move_objects_each, plan_move_subpath, plan_move_text_object, plan_move_text_run,
    plan_move_text_runs, plan_open_subpath, plan_recolour, plan_set_layer, plan_split_text_object,
    plan_transform_each, plan_transform_many, remap_index_after_delete, text_merge_refusal,
    text_object_line_split_points, text_object_split_points, text_run_move_refusal,
    text_run_move_refusal_of_set, text_run_width_refusal, text_runs_share_a_line,
    text_split_refusal,
};
pub use geometry::{Bounds, Matrix, Point, Rgb, cubic_from_v, cubic_from_y, rect_corners};
pub use group::{GroupError, is_group_form};
pub use hit::{
    FLATTEN_STEPS, FormMarquee, HitTarget, MarqueeMode, hit_test_point, hit_test_point_all,
    hit_test_point_all_with, hit_test_point_deep, hit_test_point_deep_with, hit_test_point_with,
    hit_test_rect, hit_test_rect_deep, hit_test_subpaths, hit_test_subpaths_of, hit_test_text_runs,
    hit_test_text_runs_of, subpath_bounds,
};
pub use image_hit::{DocumentImageAlpha, ImageAlpha, ImageAlphaCache, NoImageAlpha};
pub use outcome::{
    FormExtras, FormSurgeryOutcome, PaintOutcome, PaintRefusal, PaintRefusalReason,
    TransformOutcome,
};
pub use restack::{RestackLimit, RestackLimitReason, RestackOutcome, StackMove};
pub use snap::{
    AxisConstraint, MAX_CANDIDATES, MAX_NEIGHBOURHOOD_SEGMENTS, SNAP_FLATTEN_STEPS, SnapCandidate,
    SnapConfig, SnapKind, constrained_second_point, measured_length, polygon_area, polyline_length,
    snap_candidates,
};
pub use snap_annot::{
    MAX_MARKUP_SNAP_POINTS, MarkupSnapGeometry, SnapGeometry, markup_snap_geometry,
    snap_candidates_skipping, snap_candidates_with_markups,
};
pub use snap_page::{annotation_snap_geometry, content_snap_geometry, hidden_objects};
pub use snap_source::{CeDimensionTarget, SnapSource};
pub use stroke::Dash;
pub use stroke_style::{StrokeStyle, StrokeUnits};
pub use text_inherited::TextInherited;
pub use text_locate::{TextRunRef, locate_text_run, locate_text_runs};
