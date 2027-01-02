//! Replay of a recorded transparency layer.

use std::sync::Arc;

use tiny_skia::{Mask, Pixmap};

use super::{DeviceBounds, MaskBuilder, Op, replay_ops};
use crate::canvas::LayerPaint;

/// Replays `ops` into a transparent buffer the size of `pixmap` (the
/// isolated backdrop of ISO 32000-2 §11.4.7, as `Canvas::layer` allocates
/// it in paint mode), applies `mask` to the result (§11.4.5, export
/// recordings only) and composites it with `paint`.
pub(super) fn replay(
    paint: &LayerPaint,
    ops: &[Op],
    mask: Option<&Arc<Mask>>,
    pixmap: &mut Pixmap,
    masks: &mut MaskBuilder<'_>,
    region: DeviceBounds,
) {
    let Some(mut buf) = Pixmap::new(pixmap.width(), pixmap.height()) else {
        return;
    };
    replay_ops(ops, &mut buf, masks, region);
    if let Some(mask) = mask {
        crate::canvas::apply_mask(&mut buf, mask);
    }
    // No clip: the contents were already clipped while being drawn.
    crate::exact_over::layer(pixmap, &buf, paint.blend, paint.opacity);
}
