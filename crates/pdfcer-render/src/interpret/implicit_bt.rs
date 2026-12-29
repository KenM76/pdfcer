//! Text operators outside `BT`…`ET`.

use super::Interpreter;
use crate::text::TextObject;

/// The live text object, or a new one as if a `BT` had preceded the
/// operator. §9.4.2/§9.4.3 say positioning and showing operators "shall
/// only appear within text objects" and leave the rest undefined; other
/// readers draw such text, from `Tm = Tlm = identity` as `BT` sets them.
/// Disclosed as a render note and counted as tolerated.
pub(super) fn open<'t>(interp: &'t mut Interpreter<'_>) -> &'t mut TextObject {
    if interp.text.is_none() {
        interp.diag.tolerated += 1;
        interp
            .diag
            .note(b"text operator outside BT (drawn as if BT preceded it)");
        interp.bt_serial = interp.bt_serial.wrapping_add(1);
    }
    interp.text.get_or_insert_with(TextObject::new)
}
