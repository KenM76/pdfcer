//! Vector objects: the page's content as selectable path, image and text
//! objects, hit testing, snapping and the pure edit planners. Implemented
//! in `pdfcer-vector` and re-exported here; [`crate::edit::EditSession`]
//! applies the plans.

pub use pdfcer_vector::{
    centerline, clip, decompose, edit, geometry, hit, linepick, snap, text_locate,
};

pub use pdfcer_vector::{
    AxisConstraint, Bounds, CENTERLINE_ASPECT_THRESHOLD, CLIP_MAGIC, CLIP_VERSION,
    CLIP_VERSION_PRE_ANCHORS, CLIP_VERSION_PRE_DIMENSION_CARRY, CLIP_VERSION_PRE_LABEL_OVERRIDE,
    CLIP_VERSION_PRE_MARKUP_CARRY, CLIP_VERSION_PRE_REPLY_COUNT, CeDimensionTarget,
    CenterlineCandidate, ClipAnnotation, ClipBinding, ClipError, ClipItem, ClipObject, ClipPdf,
    Dash, DecomposeDiagnostics, DevicePaintSpace, DocumentFonts, DocumentImageAlpha,
    DocumentXObjects, FLATTEN_STEPS, FillRule, FontResolver, FormLeaf, FormMarquee, GroupError,
    Handle, HitTarget, ImageAlpha, ImageAlphaCache, ImageObject, ImageSource, LineSplitOptions,
    MAX_CANDIDATES, MAX_FONT_NAME_BYTES, MAX_MARKUP_SNAP_POINTS, MAX_NEIGHBOURHOOD_SEGMENTS,
    MAX_NODES, MAX_OBJECTS, MAX_TEXT_PREVIEW_CHARS, MAX_TEXT_PREVIEW_PAGE_CHARS,
    MarkupSnapGeometry, MarqueeMode, Matrix, MixedSelection, NoFonts, NoImageAlpha, NoXObjects,
    NodeKind, ObjectClip, PageObjects, PaintStyle, PastePlan, PathObject, PathPaint, PlannedEdit,
    Point, RestackLimit, RestackLimitReason, RestackOutcome, Rgb, RunPositioning,
    SNAP_FLATTEN_STEPS, Segment, SegmentKind, SingularPolicy, SnapCandidate, SnapConfig,
    SnapGeometry, SnapKind, SnapSource, SplitGranularity, StackMove, StrokeStyle, StrokeUnits,
    Subpath, TextBoundsBasis, TextFont, TextInherited, TextObject, TextPreview, TextRun,
    TextRunRef, TokenRange, TransformOptions, VectorEditError, VectorObject, XObjectResolver,
    XObjectShape, anchor_count, annotation_snap_geometry, constrained_second_point,
    content_snap_geometry, cubic_from_v, cubic_from_y, decompose_page, decompose_with_fonts,
    derive_from_path, hidden_objects, hit_test_point, hit_test_point_all, hit_test_point_all_with,
    hit_test_point_deep, hit_test_point_deep_with, hit_test_point_with, hit_test_rect,
    hit_test_rect_deep, hit_test_subpaths, hit_test_subpaths_of, hit_test_text_runs,
    hit_test_text_runs_of, is_group_form, locate_text_run, locate_text_runs, markup_snap_geometry,
    measured_length, object_move_refusal, page_candidates, plan_convert_node, plan_convert_segment,
    plan_delete, plan_delete_many, plan_delete_node, plan_delete_subpath, plan_delete_text_run,
    plan_extend_path, plan_insert_node, plan_move, plan_move_handle, plan_move_many,
    plan_move_node, plan_move_nodes, plan_move_objects, plan_move_objects_each, plan_move_subpath,
    plan_move_text_object, plan_move_text_run, plan_move_text_runs, plan_open_subpath, plan_paste,
    plan_recolour, plan_set_layer, plan_split_text_object, plan_transform_each,
    plan_transform_many, polygon_area, polyline_length, rect_corners, remap_index_after_delete,
    snap_candidates, snap_candidates_skipping, snap_candidates_with_markups, subpath_bounds,
    text_merge_refusal, text_object_line_split_points, text_object_split_points,
    text_run_move_refusal, text_run_move_refusal_of_set, text_run_width_refusal,
    text_runs_share_a_line, text_split_refusal,
};

pub(crate) use pdfcer_vector::group::{
    MARKER_KEY, ResourceKey, form_box, inlined, is_group_dict, marker, marker_date, paint_outset,
    plan_group, used_resources,
};
pub(crate) use pdfcer_vector::rename;
pub(crate) use pdfcer_vector::restack::{GsResources, plan_restack};
pub(crate) use pdfcer_vector::snap_annot::OutlineKind;
pub(crate) use pdfcer_vector::snap_page::is_hidden as annotation_is_hidden;
