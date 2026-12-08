//! What a markup or text-annotation spec is: its undo label and its
//! vertex count, kept beside the `#[non_exhaustive]` enums so each match
//! stays exhaustive.

use super::{AppearanceOptions, BorderDash, MarkupSpec, TextAnnotSpec, TextMarkupKind};
use pdfcer_annot::options::QuadPointOrder;
use pdfcer_session::kind::AnnotKind;

/// How many vertices a spec has, as [`ReshapeForecast::vertices_before`]
/// counts them: `/Vertices` length, 2 for a `/Line`, every point of every
/// stroke for `/Ink`, and 0 for the rectangle- and quad-based shapes,
/// which have none.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn spec_vertex_count(spec: &MarkupSpec) -> usize {
    match spec {
        MarkupSpec::Polygon { vertices, .. }
        | MarkupSpec::Cloud { vertices, .. }
        | MarkupSpec::PolyLine { vertices, .. } => vertices.len(),
        MarkupSpec::Line { .. } => 2,
        MarkupSpec::Ink { strokes, .. } => strokes.iter().map(Vec::len).sum(),
        MarkupSpec::Square { .. } | MarkupSpec::Circle { .. } | MarkupSpec::TextMarkup { .. } => 0,
    }
}

/// The [`AnnotKind`] undo label for a markup spec.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub const fn annot_kind_of(spec: &MarkupSpec) -> AnnotKind {
    match spec {
        MarkupSpec::Square { .. } => AnnotKind::Square,
        MarkupSpec::Circle { .. } => AnnotKind::Circle,
        MarkupSpec::Line { .. } => AnnotKind::Line,
        MarkupSpec::Ink { .. } => AnnotKind::Ink,
        MarkupSpec::Polygon { .. } => AnnotKind::Polygon,
        // A cloud writes /Subtype /Polygon, so the undo label says Polygon
        // too — the label names what landed in the file, and a "Cloud"
        // label would describe an entry no reader will find there.
        MarkupSpec::Cloud { .. } => AnnotKind::Polygon,
        MarkupSpec::PolyLine { .. } => AnnotKind::PolyLine,
        MarkupSpec::TextMarkup { kind, .. } => match kind {
            TextMarkupKind::Highlight => AnnotKind::Highlight,
            TextMarkupKind::Underline => AnnotKind::Underline,
            TextMarkupKind::StrikeOut => AnnotKind::StrikeOut,
            TextMarkupKind::Squiggly => AnnotKind::Squiggly,
        },
    }
}

/// The [`AnnotKind`] undo label for a text-bearing spec (Pass 6.2).
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub const fn text_annot_kind_of(spec: &TextAnnotSpec) -> AnnotKind {
    match spec {
        TextAnnotSpec::FreeText { .. } => AnnotKind::FreeText,
        TextAnnotSpec::Sticky { .. } => AnnotKind::Text,
        TextAnnotSpec::Stamp { .. } => AnnotKind::Stamp,
    }
}

/// The shortfall of a spec's geometry: `(subtype, needed, given)` when it
/// carries fewer points than its subtype requires, `None` when it is drawable.
/// `given == 0` means no geometry at all; an `/Ink` or text-markup spec
/// reports only that case (a stroke list or quad list is either empty or not).
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
#[must_use]
pub fn vertex_shortfall(spec: &MarkupSpec) -> Option<(&'static str, usize, usize)> {
    let (subtype, needed, given) = match spec {
        MarkupSpec::Polygon { vertices, .. } => ("Polygon", 3, vertices.len()),
        MarkupSpec::Cloud { vertices, .. } => ("Cloud", 3, vertices.len()),
        MarkupSpec::PolyLine { vertices, .. } => ("PolyLine", 2, vertices.len()),
        MarkupSpec::Ink { strokes, .. } => {
            let empty = strokes.is_empty() || strokes.iter().all(Vec::is_empty);
            ("Ink", 1, usize::from(!empty))
        }
        MarkupSpec::TextMarkup { quads, .. } => ("TextMarkup", 1, usize::from(!quads.is_empty())),
        MarkupSpec::Square { .. } | MarkupSpec::Circle { .. } | MarkupSpec::Line { .. } => {
            return None;
        }
    };
    (given < needed).then_some((subtype, needed, given))
}

/// Mutable access to the points a single-index vertex edit can address.
#[doc(hidden)] // workspace-internal: matched by pdfcer-core, not API
#[derive(Debug)]
pub enum VertexGeometry<'a> {
    /// A `/Polygon`, cloud or `/PolyLine` vertex list, with its minimum count.
    Vertices(&'a mut Vec<(f64, f64)>, usize),
    /// A `/Line`'s two endpoints.
    Line(&'a mut (f64, f64), &'a mut (f64, f64)),
    /// An `/InkList`: a list of strokes, needing a (stroke, point) address.
    Ink,
    /// A `/Square` or `/Circle`, defined by its `/Rect`.
    Rect,
    /// Text-anchored `/QuadPoints`.
    TextMarkup,
}

/// The [`VertexGeometry`] of a spec.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn vertex_geometry_mut(spec: &mut MarkupSpec) -> VertexGeometry<'_> {
    match spec {
        MarkupSpec::Polygon { vertices, .. } | MarkupSpec::Cloud { vertices, .. } => {
            VertexGeometry::Vertices(vertices, 3)
        }
        MarkupSpec::PolyLine { vertices, .. } => VertexGeometry::Vertices(vertices, 2),
        MarkupSpec::Line { start, end, .. } => VertexGeometry::Line(start, end),
        MarkupSpec::Ink { .. } => VertexGeometry::Ink,
        MarkupSpec::Square { .. } | MarkupSpec::Circle { .. } => VertexGeometry::Rect,
        MarkupSpec::TextMarkup { .. } => VertexGeometry::TextMarkup,
    }
}

impl AppearanceOptions {
    /// Options from their parts, for pdfcer-core's session verbs (the struct
    /// is `#[non_exhaustive]` outside this crate).
    #[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
    #[must_use]
    pub const fn new(
        quad_order: QuadPointOrder,
        dash: Option<BorderDash>,
        highlighter: bool,
    ) -> Self {
        Self {
            quad_order,
            dash,
            highlighter,
        }
    }
}

/// The lowercase token a text-markup kind is named by.
pub(super) const fn text_markup_token(kind: TextMarkupKind) -> &'static [u8] {
    match kind {
        TextMarkupKind::Highlight => b"highlight",
        TextMarkupKind::Underline => b"underline",
        TextMarkupKind::StrikeOut => b"strikeout",
        TextMarkupKind::Squiggly => b"squiggly",
    }
}
