//! Cut lines stroked onto a rendered sheet, shared by posters and booklets.

/// Stroke `segments`, in points, onto `sheet` at the poster cut-mark width.
pub(super) fn stroke_cut_marks(
    sheet: &mut pdfcer_render::tiny_skia::Pixmap,
    segments: &[pdfcer_print::imposition::MarkSegment],
    device_scale: f64,
) {
    use pdfcer_render::tiny_skia::{Paint, PathBuilder, Stroke, Transform};

    #[allow(clippy::cast_possible_truncation)]
    let dev = |pt: f64| (pt * device_scale) as f32;
    let mut pb = PathBuilder::new();
    for seg in segments {
        pb.move_to(dev(seg.from.0), dev(seg.from.1));
        pb.line_to(dev(seg.to.0), dev(seg.to.1));
    }
    if let Some(path) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color_rgba8(0, 0, 0, 255);
        let stroke = Stroke {
            width: dev(super::POSTER_CUT_MARK_WIDTH_PT).max(1.0),
            ..Stroke::default()
        };
        sheet.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
}
