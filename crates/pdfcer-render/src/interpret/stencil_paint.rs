//! Painting a stencil mask (ISO 32000-1 §8.9.6.2): its marked samples "mark
//! the page with the current colour", and the current nonstroking colour
//! may be a pattern (§8.7.2).

use std::sync::Arc;

use tiny_skia::{FillRule, Mask, Pixmap};

use super::Interpreter;
use crate::canvas::Canvas;
use crate::device_clip::FitPaint;
use crate::display_list::PoisonReason;

/// Paint a decoded stencil (`texels`: opaque where the mask marks)
/// through a route that keeps the current colour whole. Returns
/// `false`, having painted nothing, when the ordinary image route
/// already paints it correctly.
pub(super) fn paint(
    it: &mut Interpreter<'_>,
    texels: &Pixmap,
    interpolate: bool,
    canvas: &mut Canvas<'_>,
) -> bool {
    if it.color.pattern(false).is_some() {
        return paint_with_pattern(it, texels, interpolate, canvas);
    }
    it.paint_stencil_as_fill(texels, interpolate, canvas)
}

/// The stencil's coverage becomes the clip, and the pattern is painted
/// over the image square through it, exactly as a path fill would be.
fn paint_with_pattern(
    it: &mut Interpreter<'_>,
    texels: &Pixmap,
    interpolate: bool,
    canvas: &mut Canvas<'_>,
) -> bool {
    if canvas.exporting() {
        it.diag
            .note(b"Do(stencil mask under a pattern colour: exported in one flat colour)");
        return false;
    }
    // A coverage mask has no path form for a cached replay to carry.
    canvas.refuse(PoisonReason::SoftMask);
    if canvas.caching() {
        return false;
    }
    let Some(geom) = it.image_geometry(texels.width(), texels.height(), interpolate, true) else {
        return true;
    };
    let (w, h) = (canvas.width(), canvas.height());
    let (Some(mut scratch), Some(mut coverage)) = (Pixmap::new(w, h), Mask::new(w, h)) else {
        return false;
    };
    let ctm = geom.ctm;
    let (texels, to_path) =
        crate::deep_zoom::sampled(texels, geom.image_to_user, &geom.path, ctm, (w, h));
    let paint = tiny_skia::Paint {
        shader: tiny_skia::Pattern::new(
            texels.as_ref().as_ref(),
            tiny_skia::SpreadMode::Pad,
            geom.quality,
            1.0,
            to_path,
        ),
        blend_mode: tiny_skia::BlendMode::SourceOver,
        anti_alias: geom.anti_alias,
        force_hq_pipeline: false,
    };
    let clip = it.gs.current.clip.as_deref();
    scratch.fill_path_fit(&geom.path, &paint, FillRule::Winding, ctm, clip);
    for (dst, px) in coverage.data_mut().iter_mut().zip(scratch.pixels()) {
        *dst = px.alpha();
    }
    drop(scratch);

    let outer = it.gs.current.clip.replace(Arc::new(coverage));
    let outer_bbox = it.gs.current.clip_bbox.take();
    it.paint_with_pattern(&geom.path, FillRule::Winding, ctm, false, canvas);
    it.gs.current.clip = outer;
    it.gs.current.clip_bbox = outer_bbox;
    true
}
