//! `B`, `B*`, `b`, `b*` as one graphics object (ISO 32000-1 §11.7.4.4).
//!
//! Outside the overprint case, "a non-isolated knockout group shall be
//! established. Within the group, the fill and stroke shall be performed with
//! their respective prevailing alpha constants and the prevailing blend mode.
//! The group results shall then be composited with the backdrop, using an
//! alpha value of 1.0 and the Normal blend mode." So a translucent stroke
//! composites with the backdrop, not with the fill beneath it (§11.4.6).

use tiny_skia::{BlendMode, FillRule, Path, Transform};

use super::Interpreter;
use crate::canvas::{BrushSpec, Canvas, ClipRef, LayerPaint};

/// Paint the fill (`fill`, already resolved) and the current stroke of
/// `path` as §11.7.4.4's non-isolated knockout group, when that can
/// differ from painting them in turn. The caller has already excluded
/// overprint, non-separable blending and pattern fills. `false` means
/// nothing was painted and the caller paints as usual.
pub(super) fn knockout_pair(
    it: &Interpreter<'_>,
    canvas: &mut Canvas<'_>,
    path: &Path,
    fill: &BrushSpec,
    rule: FillRule,
    ctm: Transform,
    clip: ClipRef<'_>,
) -> bool {
    let gs = &it.gs.current;
    // With an opaque `Normal` stroke both orders give the stroke's colour
    // under full coverage and the same lerp at its edges, so the group
    // (a backdrop copy) is skipped.
    let differs = gs.stroke_alpha < 1.0 || gs.blend_mode != BlendMode::SourceOver;
    if !differs || !it.color.paints(true) || gs.soft_mask.is_some() {
        return false;
    }
    let brush = it.solid_authored(true, gs.stroke_alpha, gs.blend_mode);
    let stroke = it.stroke_params();
    let composite = LayerPaint {
        opacity: 1.0,
        blend: BlendMode::SourceOver,
        nonseparable: None,
    };
    canvas
        .group(composite, false, true, None, None, |c| {
            c.fill(path, fill, rule, ctm, clip);
            c.stroke(path, &brush, &stroke, ctm, clip);
            ((), false)
        })
        .is_some()
}
