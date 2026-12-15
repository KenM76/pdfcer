//! Replacing a button's foreign appearance whole, under
//! `WidgetEdit::foreign_appearance` (§12.7.4.2.2, §12.7.4.2.3).
//!
//! The ownership test in `regen_button_appearance` refuses to redraw artwork
//! pdfcer did not draw. This is the opt-in past it: the widget gets pdfcer's
//! own `Off` and on-state streams under NEW object ids, keyed by the on-state
//! name the foreign artwork already used, so `/AS`, `/V` and every sibling
//! widget's state names stay valid. The foreign streams are left unreferenced
//! rather than overwritten, and `/D` and `/R` are dropped with them: a down
//! or rollover state drawn in the old style would contradict the new one. A
//! push button, which has no states, gets one new `/N` stream.

use super::{EditError, EditSession, ObjectWrite};
use crate::annot_author::CheckBoxStateAppearance;
use crate::object::ObjId;

impl EditSession {
    /// Stage `redrawn` as new streams and point `widget_id`'s `/AP` at them;
    /// see `pdfcer_forms::verbs::button_redraw::replace_foreign_button`.
    pub(super) fn replace_foreign_button(
        &mut self,
        widget_id: ObjId,
        on: Option<&[u8]>,
        redrawn: Vec<CheckBoxStateAppearance>,
        objects: &mut Vec<ObjectWrite>,
    ) -> Result<(), EditError> {
        Ok(pdfcer_forms::verbs::button_redraw::replace_foreign_button(
            &mut self.core,
            widget_id,
            on,
            redrawn,
            objects,
        )?)
    }
}
