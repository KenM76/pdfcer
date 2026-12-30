//! Device-pixel arithmetic shared by the export verbs.

/// A device dimension recovered from points × scale, rounded up the way
/// `page_device_geometry` rounds — for the stable line's `WxH` on the SVG
/// route, where no pixmap exists to ask.
pub(crate) fn num_px(v: f32) -> u32 {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let n = v.round().max(0.0) as u32;
    n
}
