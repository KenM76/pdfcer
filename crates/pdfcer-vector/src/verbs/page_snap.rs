//! Snap targets for one page of a session: markups (pdfcer-gui request
//! G281), other annotations, ce dimensions and the page's content (G324).

use std::collections::BTreeSet;

use pdfcer_annot::annot::{oc_is_hidden, page_annotations};
use pdfcer_dimension::style::resolve_style;
use pdfcer_dimension::{DimensionKind, DimensionModel, DimensionRecord, DimensionStyle};
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::ObjId;
use pdfcer_session::session::SessionCore;

use crate::snap_annot::OutlineKind;
use crate::snap_page::is_hidden as annotation_is_hidden;
use crate::{
    MarkupSnapGeometry, PageObjects, SnapGeometry, SnapSource, annotation_snap_geometry,
    content_snap_geometry, markup_snap_geometry,
};

/// Every snap target on page `page_id`; `pdfcer_core`'s
/// `EditSession::page_snap_geometry` documents the sources and their order.
#[must_use]
pub fn page_snap_geometry(
    core: &SessionCore,
    page_id: ObjId,
    model: Option<&PageObjects>,
    hidden_layers: &BTreeSet<ObjId>,
) -> Vec<SnapGeometry> {
    let dims = pdfcer_dimension::verbs::read_model(core);
    let ce = ce_dimension_annots(&dims);
    let mut out = markup_snap_geometry(core, page_id, hidden_layers, &ce);
    out.extend(annotation_snap_geometry(
        core,
        page_id,
        hidden_layers,
        &ce,
    ));
    let shown: BTreeSet<ObjId> = page_annotations(core, page_id)
        .iter()
        .filter(|a| !annotation_is_hidden(core, a, hidden_layers))
        .filter_map(|a| a.id)
        .collect();
    out.extend(
        dims.dimensions()
            .iter()
            .filter(|d| d.annot.is_some_and(|id| shown.contains(&id)))
            .filter(|d| group_shown(core, &dims, d, hidden_layers))
            .map(|d| {
                let style = dims.group(d.group).map(|group| {
                    resolve_style(group, &d.style)
                        .on_user_unit(pdfcer_dimension::verbs::user_unit(core, d))
                });
                ce_dimension_geometry(d, style)
            })
            .filter(|g| !g.is_empty()),
    );
    if let Some(model) = model {
        out.extend(content_snap_geometry(core, model, hidden_layers));
    }
    out
}

/// The markup snap targets on page `page_id`, ce dimensions' own `/Line`
/// annotations excluded (they snap as [`SnapSource::CeDimension`]).
#[must_use]
pub fn page_markup_snap_geometry(
    core: &SessionCore,
    page_id: ObjId,
    hidden_layers: &BTreeSet<ObjId>,
) -> Vec<MarkupSnapGeometry> {
    markup_snap_geometry(
        core,
        page_id,
        hidden_layers,
        &ce_dimension_annots(&pdfcer_dimension::verbs::read_model(core)),
    )
}

fn ce_dimension_annots(dims: &DimensionModel) -> BTreeSet<ObjId> {
    dims.dimensions().iter().filter_map(|d| d.annot).collect()
}

fn group_shown<G: ObjectGraph + ?Sized>(
    graph: &G,
    dims: &DimensionModel,
    d: &DimensionRecord,
    hidden_layers: &BTreeSet<ObjId>,
) -> bool {
    dims.group(d.group).is_none_or(|g| {
        g.visible
            && !g
                .ocg
                .is_some_and(|oc| oc_is_hidden(graph, oc, hidden_layers))
    })
}

/// One ce dimension's targets. A new [`DimensionKind`] adds its arm here.
/// `style` is the one the baker draws `d` with; `None` leaves out the
/// extension lines, whose drawn extent depends on it.
fn ce_dimension_geometry(d: &DimensionRecord, style: Option<DimensionStyle>) -> SnapGeometry {
    let mut g = SnapGeometry::new(SnapSource::CeDimension, d.annot, None);
    g.set_dimension(d.id);
    g.set_anchor_targets(
        match &d.kind {
            DimensionKind::CentreLine { a, b } => Some((*a, *b)),
            _ => None,
        },
        d.kind.centre_mark_centre().is_some() || matches!(d.kind, DimensionKind::Circular { .. }),
    );
    match &d.kind {
        DimensionKind::Linear { .. } => {
            if let Some((dim_a, dim_b, _, _)) = d.kind.linear_geometry() {
                g.push_points(&[dim_a, dim_b], false, OutlineKind::Polygonal);
            }
            let drawn = style.and_then(|s| d.kind.extension_segments(s));
            for (start, end) in drawn.into_iter().flatten().flatten() {
                g.push_points(&[start, end], false, OutlineKind::EndsOnly);
            }
        }
        DimensionKind::Circular {
            fit, show_circle, ..
        } => {
            g.push_center_point(fit.center);
            g.push_circle(fit.center, fit.radius, *show_circle);
        }
        DimensionKind::Angular { apex, .. } => g.push_node(*apex),
        DimensionKind::Perimeter { points, .. } => {
            g.push_points(points, false, OutlineKind::EndsOnly);
        }
        DimensionKind::CentreLine { a, b } => {
            g.push_points(&[*a, *b], false, OutlineKind::Polygonal);
        }
        DimensionKind::CentreMark { fit, .. } => {
            g.push_center_point(fit.center);
            g.push_circle(fit.center, fit.radius, false);
        }
    }
    // A centre mark's cross arms and extension lines, standalone or on a
    // radius/diameter; their length depends on the style.
    if !matches!(d.kind, DimensionKind::CentreLine { .. })
        && let Some(s) = style
    {
        for (start, end) in d.kind.centre_snap_segments(s) {
            g.push_points(&[start, end], false, OutlineKind::EndsOnly);
        }
    }
    g
}
