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

/// When a widget edit may replace button artwork another producer drew
/// ([`WidgetEdit::foreign_appearance`](super::WidgetEdit::foreign_appearance)).
///
/// pdfcer always redraws artwork it drew itself. Foreign artwork is replaced
/// whole: a check box or radio button gets pdfcer's own on and off states
/// from its `/MK` and `/BS`, a push button one new `/AP /N`, and foreign `/D`
/// (down) and `/R` (rollover) states are dropped.
/// [`WidgetEditOutcome::foreign_appearance_replaced`](super::WidgetEditOutcome::foreign_appearance_replaced)
/// reports it. A check box whose `/AP /N` names more than one on state is
/// never replaced. Kept artwork is reported as
/// [`AppearanceOutcome::RecordedNotPainted`](super::AppearanceOutcome::RecordedNotPainted).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum ForeignAppearance {
    /// Never replace foreign artwork; the edit is recorded in `/MK` only.
    Keep,
    /// Replace a foreign push button when the edit sets or clears its icon
    /// or sets its caption position: viewers paint `/AP`, not `/MK /I`, so
    /// an icon kept out of the appearance never shows. Other edits keep
    /// foreign artwork, which pdfcer's plain style would otherwise discard.
    #[default]
    ReplaceOnIconEdit,
    /// Replace foreign artwork whenever the edit needs a redraw.
    Replace,
}

impl ForeignAppearance {
    /// Whether an edit that does (`touches_icon`) or does not touch the
    /// icon layout replaces foreign artwork.
    pub(super) const fn replaces(self, touches_icon: bool) -> bool {
        match self {
            Self::Keep => false,
            Self::ReplaceOnIconEdit => touches_icon,
            Self::Replace => true,
        }
    }
}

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
