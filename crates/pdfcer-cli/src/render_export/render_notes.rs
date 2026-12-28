//! The renderer's operator and render notes, printed to stderr.

/// Print the distinct operator names and render notes `d` collected: a
/// count of unknown or deferred operators when there are any, otherwise the
/// notes alone, so a page cut short or approximated is never silent.
pub(super) fn report(d: &pdfcer_render::Diagnostics) {
    if (d.unknown_ops > 0 || d.deferred_ops > 0) && !d.sample_ops.is_empty() {
        eprintln!(
            "pdfcer: note: {} unknown and {} deferred content operator(s); \
first distinct names: {}",
            d.unknown_ops,
            d.deferred_ops,
            d.sample_ops.join(", ")
        );
    } else if !d.sample_ops.is_empty() {
        eprintln!("pdfcer: note: render notes: {}", d.sample_ops.join(", "));
    }
}
