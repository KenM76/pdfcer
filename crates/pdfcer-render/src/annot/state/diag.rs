//! The annotation counters of [`Diagnostics`]: their merge, and the count of
//! annotations whose `/CA` the render left off their appearance stream.

use pdfcer_annot::annot::Annotation;
use pdfcer_annot::verbs::ap_opacity;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{ObjId, Object};
use pdfcer_model::view::DocumentView;

use crate::font::RenderPolicy;
use crate::interpret::Diagnostics;

impl Diagnostics {
    /// The annotation counters of [`Self::merge`]. They are page-level, so a
    /// nested form's contribute zero; merged so none is ever dropped.
    pub(crate) fn merge_annotations(&mut self, other: &mut Self) {
        self.annotations_total += other.annotations_total;
        self.annotations_painted += other.annotations_painted;
        self.annotations_hidden += other.annotations_hidden;
        self.annotations_appearance_state_missing += other.annotations_appearance_state_missing;
        self.annotations_widget += other.annotations_widget;
        self.annotations_placement_degenerate += other.annotations_placement_degenerate;
        self.annotations_out_of_scope += other.annotations_out_of_scope;
        self.annotations_opacity_not_applied += other.annotations_opacity_not_applied;
        for (subtype, count) in std::mem::take(&mut other.annotations_without_ap) {
            *self.annotations_without_ap.entry(subtype).or_insert(0) += count;
        }
        for (subtype, count) in std::mem::take(&mut other.annotations_geometry_drawn) {
            *self.annotations_geometry_drawn.entry(subtype).or_insert(0) += count;
        }
    }
}

/// Count `annot` in [`Diagnostics::annotations_opacity_not_applied`] when it
/// is translucent by its `/CA`, the render paints its appearance stream
/// `stream_id` without that opacity (ISO 32000-1 Table 170), and the stream
/// is not one that draws the opacity itself.
pub(super) fn note_opacity_not_applied(
    doc: &DocumentView<'_>,
    annot: &Annotation,
    stream_id: Option<ObjId>,
    policy: RenderPolicy<'_>,
    diag: &mut Diagnostics,
) {
    let translucent = annot.constant_alpha.is_some_and(|a| a < 1.0);
    let applied = policy
        .annotation_opacity
        .over_appearance_stream(annot.constant_alpha)
        < 1.0;
    if !translucent || applied {
        return;
    }
    let draws_it = match stream_id.and_then(|id| doc.value(id)) {
        Some(Object::Stream(ap)) => ap_opacity::opacity_group_of(doc, &ap.dict).is_some(),
        _ => false,
    };
    if !draws_it {
        diag.annotations_opacity_not_applied += 1;
    }
}
