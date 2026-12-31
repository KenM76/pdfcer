//! The device colour operators `g`/`G`/`rg`/`RG`/`k`/`K` (Table 74,
//! §8.6.4), with a default colour space in the current resources taking the
//! device space's place (§8.6.5.6).

use super::Interpreter;
use crate::color::DeviceSpace;
use crate::gstate::Rgb;

/// Run one device colour operator. Operands of the wrong count leave the
/// colour unchanged.
pub(super) fn operator(interp: &mut Interpreter<'_>, name: &[u8], nums: &[f32]) {
    let (space, stroking, count) = match name {
        b"g" => (DeviceSpace::Gray, false, 1),
        b"G" => (DeviceSpace::Gray, true, 1),
        b"rg" => (DeviceSpace::Rgb, false, 3),
        b"RG" => (DeviceSpace::Rgb, true, 3),
        b"k" => (DeviceSpace::Cmyk, false, 4),
        b"K" => (DeviceSpace::Cmyk, true, 4),
        _ => return,
    };
    if nums.len() != count {
        return;
    }
    let intent = interp.policy.cmyk_intent;
    if let Some(rgb) = interp.color.set_device_remapped(
        interp.doc,
        interp.resources,
        space,
        nums,
        stroking,
        intent,
        &mut interp.diag.color,
    ) {
        let rgb = interp.display_managed_rgb(stroking).unwrap_or(rgb);
        interp.set_current_color(rgb, stroking);
        return;
    }
    let rgb = match *nums {
        [v] => Rgb::from_gray(v),
        [r, g, b] => Rgb::from_rgb(r, g, b),
        [c, m, y, k] => Rgb::from_cmyk(intent, c, m, y, k),
        _ => return,
    };
    if stroking {
        interp.gs.current.stroke_color = rgb;
    } else {
        interp.gs.current.fill_color = rgb;
    }
    interp.color.set_device(space, nums, stroking);
}
