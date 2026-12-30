//! A sampled image painted under a non-separable blend mode (ISO 32000-1
//! §11.3.5.3): an image is an elementary object like any other, so the
//! current blend mode applies to it (§11.6.3).

use pdfcer_model::object::{Dict, ObjId};

use super::{ImageOrigin, Interpreter};
use crate::canvas::{Canvas, LayerPaint};

/// Paint one image, compositing it through the graphics state's
/// non-separable blend mode when one is set.
pub(super) fn draw(
    it: &mut Interpreter<'_>,
    dict: &Dict,
    raw: &[u8],
    canvas: &mut Canvas<'_>,
    origin: (ImageOrigin, Option<ObjId>),
) {
    let Some(mode) = it.gs.current.nonseparable else {
        return it.draw_image(dict, raw, canvas, origin);
    };
    if canvas.exporting() || canvas.caching() {
        it.diag
            .note(b"Do(image under a non-separable blend mode: recorded as Normal)");
        return it.draw_image(dict, raw, canvas, origin);
    }
    let paint = LayerPaint {
        opacity: 1.0,
        blend: tiny_skia::BlendMode::SourceOver,
        nonseparable: Some(mode),
    };
    it.gs.current.nonseparable = None;
    let drawn = canvas.layer(paint, |sub| it.draw_image(dict, raw, sub, origin));
    it.gs.current.nonseparable = Some(mode);
    if drawn.is_some() {
        it.diag.nonseparable_composited += 1;
    } else {
        it.diag
            .note(b"Do(image under a non-separable blend mode: no buffer, painted as Normal)");
        it.draw_image(dict, raw, canvas, origin);
    }
}

/// [`draw`] for an inline image (`BI … ID … EI`).
pub(super) fn draw_inline(
    it: &mut Interpreter<'_>,
    dict: &Dict,
    raw: &[u8],
    canvas: &mut Canvas<'_>,
) {
    draw(it, dict, raw, canvas, (ImageOrigin::Inline, None));
}
