//! A filled glyph drawn from its cached mask without building its outline.
//!
//! [`Interpreter::paint_glyph`] clones the glyph's outline and transforms it
//! to user space before it knows whether anything will read the points. For
//! plain filled text under [`GlyphRaster::Fast`](crate::GlyphRaster::Fast)
//! only the outline's bounds are read (the coverage charge) unless the mask
//! route declines the paint, so here the bounds are computed from the cached
//! outline in place and the path is built only on that decline.

use super::{Interpreter, coverage, paint_is_cullable, text_clip};
use crate::canvas::Canvas;
use crate::deep_zoom::glyph_placement;
use crate::font::program::FontProgram;
use crate::glyph_mask::{Glyph, stamps};
use crate::gstate::Mat64;
use crate::interpret::Diagnostics;
use crate::text::LoadedFont;

/// Paint glyph `gid` shown at text matrix `tm`, when it is a plain
/// fill no step of [`Interpreter::paint_glyph`] needs the outline's points
/// for. `false` with nothing done, counted or charged when it is not;
/// the caller then paints it the long way.
pub(super) fn paint_stamped_glyph(
    it: &mut Interpreter<'_>,
    font: &LoadedFont,
    program: &FontProgram<'_>,
    (gid, tm): (u32, Mat64),
    canvas: &mut Canvas<'_>,
) -> bool {
    if !reads_only_glyph_bounds(it, canvas) {
        return false;
    }
    let to_user = it.gs.current.text.glyph_to_user(tm, program.upem());
    let Some(bounds) = font.data.placed_bounds(gid, to_user.to_f32()) else {
        return false;
    };
    let ctm = it.gs.current.ctm;
    text_clip::note_glyph_source(it, font);
    let over_coverage = coverage::fill_bounds_coverage_spent(it, bounds, ctm, canvas);
    let clip = it.gs.current.clip_ref();
    crate::profile::note_paint(
        false,
        paint_is_cullable(bounds, ctm, it.gs.current.clip_bbox),
    );
    if over_coverage {
        return true;
    }
    let paint = it.solid_authored(false, it.gs.current.fill_alpha, it.gs.current.blend_mode);
    let glyph = Glyph(&font.data, program, gid, tm);
    let (gs, mode) = (&it.gs.current, it.policy.glyph_raster);
    if !glyph.paint(&paint, clip, canvas, gs, mode, &mut it.diag) {
        // The outline is cached (`placed_bounds` read it), so neither
        // step can fail or count anything.
        let placed = font
            .data
            .outline(program, gid, &mut Diagnostics::default())
            .and_then(|outline| glyph_placement(outline, to_user, gs));
        if let Some((path, ctm)) = placed {
            let stamp = glyph.stamp(canvas, gs, mode);
            canvas.fill_glyph((&path, ctm), &paint, clip, stamp);
        }
    }
    true
}

/// Whether a glyph painted now is a plain solid fill straight into a
/// pixmap: every other route (stroke, clip, reveal, pattern, overprint,
/// non-separable blend, clip mask, deep zoom, a recording) reads the
/// outline's points.
fn reads_only_glyph_bounds(it: &Interpreter<'_>, canvas: &Canvas<'_>) -> bool {
    let gs = &it.gs.current;
    matches!(canvas, Canvas::Paint(_))
        && stamps(gs, it.policy.glyph_raster)
        && gs.text.fills()
        && !gs.ctm64.needs_precise_paths()
        && gs.clip_ref().mask.is_none()
        && gs.nonseparable.is_none()
        && it.color.paints(false)
        && !crate::profile::skip_paint()
        && !it.oc_hidden()
        && !it.only_invisible_text()
        && !it.overprint_would_change(false, it.overprint_spot_planes(canvas))
}
