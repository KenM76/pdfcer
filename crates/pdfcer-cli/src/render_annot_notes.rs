//! The annotation notes a render prints to stderr after its counters.

use pdfcer_render::Diagnostics;

/// Print the placement notes and the count of annotations whose `/CA` was
/// not applied over their appearance stream (ISO 32000-2 §12.5.2).
pub(crate) fn report(d: &Diagnostics) {
    if !d.annotation_notes.is_empty() {
        eprintln!(
            "pdfcer: note: annotation placement notes: {}",
            d.annotation_notes.join("; ")
        );
    }
    if d.annotations_opacity_not_applied > 0 {
        eprintln!(
            "pdfcer: note: {} annotation(s) carry /CA that was not applied over their \
             appearance stream; they are painted as the stream draws them (ISO 32000-2 \
             12.5.2). --annotation-opacity over-appearance-stream applies it",
            d.annotations_opacity_not_applied
        );
    }
}
