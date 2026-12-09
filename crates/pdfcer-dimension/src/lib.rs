//! # `dimension` — the scaled measurement/dimensioning subsystem (Pass 12.M2)
//!
//! The headline capability of decision 011's first beta
//! (`docs/decisions/011-first-beta-scaled-measurement-dimensioning-tool.md`
//! §2.3–2.4): linear + radius/diameter dimensions, named groups with per-group
//! scale + units, the tri-state scale, and the **hybrid storage** that makes a
//! dimensioned PDF self-contained and interoperable at once. Since extended
//! with ANGULAR ce dimensions (`Pass 68.0`) and **PERIMETER / path-length**
//! ones (`Pass 107.0`) — the first variable-arity geometry, and the reason
//! [`group::DimensionKind`] is no longer `Copy`.
//!
//! ## Crate placement (GUI-core separation, binding invariant)
//!
//! No GUI, windowing or network dependency: the best-fit geometry, the
//! scale/units math, the group model and the PDF-object authoring are pure.
//! Depends on model, foundation and feature crates only (decision 230);
//! `pdfcer-core` re-exports it as `pdfcer_core::dimension`, and
//! `pdfcer_core::edit` wires the authored objects into a document
//! (`docs/ARCHITECTURE.md` §3).
//!
//! ## The five pieces
//!
//! 1. [`fit`] — the **Taubin** best-fit circle (chosen for the short-arc
//!    regime where Kåsa is biased — proven by test), with a fit residual and
//!    an optional Gauss-Newton refine. ZERO new dependency (rule 13).
//! 2. [`units`] — the six unit modes (mm/cm/m/inch/decimal-ft/**ft-in**), the
//!    ISO §12.9 Table 263 number-format algorithm (incl. feet-inches), scale
//!    back-calculation, and the **tri-state** scale (never-set / explicit-1:1 /
//!    calibrated).
//! 3. [`group`] — the authoritative model: named groups (scale + units + OCG +
//!    membership) and immutable per-dimension geometry (the value model:
//!    geometry stored, displayed value derived).
//! 4. [`measure_dict`] — the portable §12.9 `/Measure` dict + §8.11 `/OCG` /
//!    `/OCProperties` optional-content builders (the reader-visible interop
//!    mirror + toggleable layer).
//! 5. [`author`] — the annotation with a fully-baked `/AP` (leader +
//!    arrowheads + value label), additive (overlay-append, R46
//!    zero-exception), in the form [`annot_form`] tabulates per kind.
//! 6. [`sidecar`] — the authoritative §14.5 `/PieceInfo /pdfcer /Private` model
//!    serialization (round-trips the whole [`group::DimensionModel`]).
//! 7. [`style`] — the **style cascade** (`Pass 69.0`): factory default →
//!    group default → per-ce-dimension override, one independent
//!    inherit-flag per property, mirroring how the reference tool models it
//!    (`D:\Dev\Rag-Specialized\SolidWorks_Dimensions\` §F.3) rather than a
//!    single all-or-nothing "detached from the group" bit.
//!
//! ## Hybrid storage (decision 011 §2.4 "binding answer 1")
//!
//! Three coordinated layers, authored together by `pdfcer_core::edit`:
//! (a) native measurement annotations ([`annot_form`]) with baked `/AP`
//! ([`author`]); (b) a per-annotation `/Measure` scale mirror ([`measure_dict`])
//! — the interop projection; (c) the **authoritative** `/PieceInfo` sidecar
//! ([`sidecar`]) — pdfcer's own model, its survival guaranteed by R34, not by
//! §14.5. On load, native-vs-sidecar disagreement ⇒ disclose + prefer the
//! sidecar. Each group's dimensions sit on a per-group `/OCG` layer honoured by
//! pdfcer's render (authored-annotation `/OC` only) and any OCG-aware reader.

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

/// Associative anchors: a measured point bound to another ce dimension's
/// centre geometry.
pub mod anchor;
/// The annotation each kind is written as; the polyline angle form.
pub mod annot_form;
/// Area formatting for an area ce dimension: the value scales by the group
/// scale squared (ISO 32000-1 §12.9 Table 262 `/A`).
pub mod area;
pub mod author;
pub mod caption_symbols;
/// Centre lines and centre marks (`Pass 739.0`, `Pass 740.0`).
pub mod centre;
pub(crate) mod centre_author;
/// Centre lines and centre marks read from their `/PCMeasureKind`.
pub mod centre_form;
/// A centre line's and centre mark's own stroke, and which style fields each
/// kind reads.
pub mod centre_style;
/// Folding one ce-dimension model into another, for merge and insert.
#[doc(hidden)] // workspace-internal: used by pdfcer-core's edit session, not API
pub mod combine;
/// A ce dimension's stroke dash pattern (`Pass 541.0`).
pub mod dash;
pub mod fit;
mod format_bounds;
pub mod group;
mod ids;
mod label_block;
/// Parse a real-world length written the way a drawing writes it
/// (`55 5/8"`, `4'-7 1/2"`), for the scale-by-known-dimension workflow.
pub mod length_parse;
/// Named drafting line types, derived per standard, width and scale.
pub mod line_type;
pub mod measure_dict;
/// A typed scaled length back to page user space.
pub mod measurement_parse;
pub(crate) mod own_measure;
/// The stroke of one drawn part of a ce dimension (a circle), cascaded per
/// field.
pub mod part_stroke;
/// Where the sidecar sits in a document.
#[doc(hidden)] // workspace-internal: used by pdfcer-core and pdfcer-pageops
pub mod piece_info;
#[doc(hidden)] // workspace-internal: used by pdfcer-core's edit session, not API
pub mod reconcile;
pub mod sidecar;
mod sidecar_centre;
/// The factory -> group -> ce-dimension STYLE CASCADE (`Pass 69.0`): the
/// per-property override model behind the operator's group-default-plus-
/// override-checkbox request.
pub mod style;
/// The ce-dimension TOLERANCE model (`Pass 69.1`): the SolidWorks-style
/// notation set, carried as one more property of the `Pass 69.0` cascade.
pub mod tolerance;
/// Turn two picked lines into the ce dimension they call for — the single
/// implementation shared by the CLI's `--kind two-lines` and the GUI gesture.
pub mod two_lines;
pub mod units;
/// ce dimension verb bodies, called by `pdfcer_core::edit`.
#[doc(hidden)] // workspace-internal
pub mod verbs;

// Re-export the everyday surface at `crate::…`.
pub use anchor::{
    Anchor, AnchorOutcome, AnchorRole, AnchorState, ArcCondition, Resolved, Unsolvable,
    solve_anchors, would_cycle,
};
#[doc(hidden)] // workspace-internal: used by pdfcer-core's edit session, not API
pub use anchor::{decode_clip_anchors, encode_clip_anchors};
pub use area::{area_places, area_unit_label, format_area_measurement};
pub use author::{
    AUTHORED_ANNOT_KEYS, AUTHORED_MEASURE_KEY, AuthoredDimension, DIM_PLACEHOLDER,
    DimensionPreview, DimensionStyle, author_dimension, author_dimension_with_label,
};
pub use centre::{
    CentreLineAuthoring, CentreLineRefusal, CentreMarkSize, CentreMarkSpec, CentreSnapPoint,
    CentreSnapRole, DEFAULT_CENTRE_LINE_OVERSHOOT, author_centre_line,
};
pub use centre_style::{CentreStyle, DashFit};
pub use dash::{DimDash, MAX_DASH_RUNS, opacity_in_range};
pub use fit::{FitCircle, fit_circle_taubin, fit_circle_taubin_refined};
pub use format_bounds::{MAX_DENOMINATOR, MAX_PLACES};
pub use group::{
    DEFAULT_GROUP_ID, DimStandard, DimensionEnd, DimensionId, DimensionKind, DimensionModel,
    DimensionRecord, Group, GroupId, transform_kind,
};
pub use ids::ModelError;
pub use length_parse::{
    LengthParseError, MAX_LENGTH_INPUT_CHARS, MAX_LENGTH_VALUE, ParsedLength, parse_length,
};
pub use line_type::{LineType, LineTypeRef, line_type_scale_in_range};
pub use measure_dict::{build_measure_dict, build_ocg, build_ocproperties};
pub use measurement_parse::user_units_from_measurement_on;
pub use part_stroke::{PartStroke, ResolvedStroke};
pub use sidecar::{SIDECAR_VERSION, deserialize_model, serialize_model, sidecar_version};
pub use style::{
    ArrowForm, GroupStyle, StyleDefaults, StyleOverrides, StyleProvenance, StyleSource,
    resolve_style, style_provenance,
};
pub use tolerance::{Tolerance, ToleranceError};
pub use two_lines::{TwoLineAuthoring, TwoLinePlacement, TwoLineRefusal, author_from_two_lines};
pub use units::{
    DecimalMarker, FractionMode, MeasurementDisplay, NO_SCALE_DISCLOSURE, NumberFormat, ScaleEntry,
    ScalePreview, ScaleState, Unit, format_angle_degrees, format_measurement,
    format_measurement_on, preview_group_scale,
};
