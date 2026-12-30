//! A pending clip over an empty path (ISO 32000-1 §8.5.4): it admits
//! nothing, so it is modelled as an all-zero mask.

use tiny_skia::{FillRule, Mask, Transform};

use super::Interpreter;
use crate::canvas::Canvas;
use crate::display_list::ClipDef;

/// Clip everything out of `it`'s current graphics state.
pub(super) fn clip_out(it: &mut Interpreter<'_>, ctm: Transform, canvas: &mut Canvas<'_>) {
    let Some(mask) = Mask::new(canvas.width(), canvas.height()) else {
        return;
    };
    // Recorded as a clip with NO path, which is what an empty clip IS: it
    // admits nothing, and it does not multiply by whatever was in force
    // before it. See `ClipDef::path`.
    it.gs.current.clip_id = canvas.record_clip(ClipDef {
        path: None,
        rule: FillRule::Winding,
        ctm,
        parent: it.gs.current.clip_id,
    });
    let mask = std::sync::Arc::new(mask);
    // The clip a later `/SMask /None` reinstates admits nothing either.
    if let Some(mask_free) = it.gs.current.clip_before_smask.as_mut() {
        *mask_free = Some(mask.clone());
    }
    it.gs.current.clip = Some(mask);
    // An all-zero mask admits nothing, so the bbox is EMPTY, not `None`
    // (which means "no clip at all"). Left > right, so every paint tests
    // as outside.
    it.gs.current.clip_bbox = Some((f32::MAX, f32::MAX, f32::MIN, f32::MIN));
    crate::profile::note_clip(0.0, 0.0);
}
