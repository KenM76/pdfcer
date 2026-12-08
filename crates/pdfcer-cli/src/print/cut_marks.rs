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

/// Draw printed booklet instruction lines, in points, onto `sheet`; a line
/// that fails to render is skipped, as the steps are also printed to stderr.
pub(super) fn draw_instruction_lines<'a>(
    sheet: &mut pdfcer_render::tiny_skia::Pixmap,
    lines: impl IntoIterator<Item = &'a pdfcer_print::imposition::InstructionLine>,
    device_scale: f64,
) {
    use pdfcer_render::tiny_skia::{PixmapPaint, Transform};

    for line in lines {
        let r = line.rect;
        let Ok(text) = super::render_poster_label(&line.text, r.width, r.height, device_scale)
        else {
            continue;
        };
        #[allow(clippy::cast_possible_truncation)] // a sheet is far below i32 pixels
        let (x, y) = ((r.x * device_scale) as i32, (r.y * device_scale) as i32);
        let paint = PixmapPaint::default();
        sheet.draw_pixmap(x, y, text.as_ref(), &paint, Transform::identity(), None);
    }
}

/// The appended instruction sheet as a printable-area bitmap, when `spec`
/// asks for one.
pub(super) fn instruction_face(
    spec: &pdfcer_print::imposition::BookletSpec,
    printable_pt: (f64, f64),
    device_scale: f64,
) -> Option<pdfcer_print::PageBitmap> {
    let lines = spec.instruction_page(printable_pt);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a sheet size
    let px = |pt: f64| (pt * device_scale).round().max(1.0) as u32;
    let mut face = pdfcer_render::tiny_skia::Pixmap::new(px(printable_pt.0), px(printable_pt.1))
        .filter(|_| !lines.is_empty())?;
    face.fill(pdfcer_render::tiny_skia::Color::WHITE);
    draw_instruction_lines(&mut face, &lines, device_scale);
    Some(pdfcer_print::PageBitmap {
        width: face.width(),
        height: face.height(),
        rgba: face.data().to_vec(),
        placement: pdfcer_print::Placement {
            scale: 1.0,
            offset_x_pt: 0.0,
            offset_y_pt: 0.0,
            clipped: false,
        },
        page_pt: printable_pt,
    })
}
