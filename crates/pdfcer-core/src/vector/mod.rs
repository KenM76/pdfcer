//! # `vector` — the read-only vector object / selection model (Pass 9a)
//!
//! The first buildable slice of the operator's first beta — the scaled
//! measurement/dimensioning tool
//! (`docs/decisions/011-first-beta-scaled-measurement-dimensioning-tool.md`).
//! This module is a **read-only decomposition layer that indexes** the
//! lossless content-token model ([`crate::content`]); it never rewrites a
//! byte (Pass 9a is byte-inert, R46). It provides three things the
//! dimensioning subsystem, the snapping engine (12.M1), and the GUI
//! selection all consume:
//!
//! 1. **Object decomposition** ([`fn@decompose`], [`decompose_page`]) — the
//!    page content walked into selectable [`VectorObject`]s: path objects
//!    with user-space node lists, an effective CTM, paint style, and the
//!    content-token index range that is the future editing handle; text and
//!    image/form objects as bbox-only selectables.
//! 2. **Hit-test geometry** ([`hit`]) — point→object and marquee→objects in
//!    page space.
//! 3. **Centerline derivation** ([`centerline`]) — the "line center, not
//!    thickness" requirement: a filled thin bar's midline, offered as a
//!    confirmable fuzzy candidate (rule 4), never auto-applied.
//! 4. **Snapping engine** ([`snap`], Pass 12.M1) — over the same object
//!    geometry, [`snap::snap_candidates`] computes the fixed-priority snap
//!    targets (nodes, endpoints, circle centres, midpoints, intersections,
//!    on-segment projections, page axes) within a zoom-invariant tolerance,
//!    plus the H/V alignment constraint ([`snap::constrained_second_point`]).
//!    A shared, GUI-free service consumed by the 12.M2 dimension tools and
//!    the future 9c-min node-drag alike.
//!
//! ## Crate placement (GUI-core separation, binding invariant)
//!
//! Everything here lives in `pdfcer-core` and has **no GUI/windowing
//! dependency** (no egui/eframe/winit/wgpu, and — unlike `pdfcer-render` —
//! not even `tiny-skia`): the object model, hit-test math, and centerline
//! derivation are pure geometry over the token model. The GUI's
//! `CanvasTargetProvider` (Pass 12.0) is a thin `pdfce-gui` adapter that
//! calls into this module and only translates coordinate spaces. This is
//! what keeps the eventual WASM engine fork a shell-crate swap
//! (`docs/ARCHITECTURE.md` §3).
//!
//! ## Agreement with the renderer (decision 011 Z2)
//!
//! The decomposition reuses the SAME construction primitives
//! ([`geometry::cubic_from_v`]/[`geometry::cubic_from_y`]/
//! [`geometry::rect_corners`]) `pdfcer-render`'s interpreter calls, and the
//! same `cm` composition ([`geometry::Matrix::post_concat`]). A cross-check
//! acceptance test in `pdfcer-render` compares the full page-space geometry
//! the two pipelines produce on the vector fixtures, so the object model
//! and the render agree by construction — the geometry analogue of the
//! R49/R60 "one pipeline" discipline.

pub mod centerline;
pub mod clip;
pub use pdfcer_vector::decompose;
pub mod edit;
pub use pdfcer_geom::geometry;
mod group;
pub mod hit;
mod image_hit;
/// Picking a straight LINE (two endpoints) rather than a point, and deciding
/// whether two of them are parallel or meet at an angle — the pick model a
/// CAD-style "dimension between these two edges" workflow needs.
pub mod linepick;
pub(crate) mod path_geom;
pub(crate) mod rename;
mod restack;
mod restack_reset;
mod restack_state;
pub mod snap;
mod snap_annot;
mod snap_coincide;
mod snap_page;
mod snap_source;
mod stroke_style;
use pdfcer_vector::text_inherited;
pub mod text_locate;

// Re-export the primary surface at `crate::vector::…` so callers do not
// reach through the submodule paths for the everyday types.
pub use centerline::{
    CENTERLINE_ASPECT_THRESHOLD, CenterlineCandidate, derive_from_path, page_candidates,
};
pub use clip::{
    CLIP_MAGIC, CLIP_VERSION, CLIP_VERSION_PRE_ANCHORS, CLIP_VERSION_PRE_DIMENSION_CARRY,
    CLIP_VERSION_PRE_LABEL_OVERRIDE, CLIP_VERSION_PRE_MARKUP_CARRY, CLIP_VERSION_PRE_REPLY_COUNT,
    ClipAnnotation, ClipBinding, ClipError, ClipItem, ClipObject, ClipPdf, ObjectClip, PastePlan,
    plan_paste,
};
#[allow(unused_imports)]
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
pub use group::GroupError;
pub use group::is_group_form;
pub(crate) use group::{
    MARKER_KEY, ResourceKey, form_box, inlined, is_group_dict, marker, marker_date, paint_outset,
    plan_group, used_resources,
};
pub use hit::{
    FLATTEN_STEPS, FormMarquee, HitTarget, MarqueeMode, hit_test_point, hit_test_point_all,
    hit_test_point_all_with, hit_test_point_deep, hit_test_point_deep_with, hit_test_point_with,
    hit_test_rect, hit_test_rect_deep, hit_test_subpaths, hit_test_subpaths_of, hit_test_text_runs,
    hit_test_text_runs_of, subpath_bounds,
};
pub use image_hit::{DocumentImageAlpha, ImageAlpha, ImageAlphaCache, NoImageAlpha};
pub use pdfcer_vector::stroke::Dash;
pub(crate) use restack::{GsResources, plan_restack};
pub use restack::{RestackLimit, RestackLimitReason, RestackOutcome, StackMove};
pub use snap::{
    AxisConstraint, MAX_CANDIDATES, MAX_NEIGHBOURHOOD_SEGMENTS, SNAP_FLATTEN_STEPS, SnapCandidate,
    SnapConfig, SnapKind, constrained_second_point, measured_length, polygon_area, polyline_length,
    snap_candidates,
};
pub(crate) use snap_annot::OutlineKind;
pub use snap_annot::{
    MAX_MARKUP_SNAP_POINTS, MarkupSnapGeometry, SnapGeometry, markup_snap_geometry,
    snap_candidates_skipping, snap_candidates_with_markups,
};
pub(crate) use snap_page::is_hidden as annotation_is_hidden;
pub use snap_page::{annotation_snap_geometry, content_snap_geometry, hidden_objects};
pub use snap_source::{CeDimensionTarget, SnapSource};
pub use stroke_style::{StrokeStyle, StrokeUnits};
pub use text_inherited::TextInherited;
pub use text_locate::{TextRunRef, locate_text_run, locate_text_runs};
