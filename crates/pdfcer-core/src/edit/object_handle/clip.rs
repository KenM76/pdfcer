//! The session-bound half of pasting page objects: layers and the anchor report.

use crate::edit::*;

impl EditSession {
    /// The body of `ObjectsHost::paste_on_layer`.
    pub(super) fn paste_on_layer_session(
        &mut self,
        page_index: usize,
        clip: &crate::vector::ObjectClip,
        at: crate::vector::Matrix,
        layer: Option<ObjId>,
    ) -> Result<PasteOutcome, EditError> {
        let run = |s: &mut EditSession| {
            s.on_layer_if(page_index, layer, |s| {
                s.paste_objects_unlayered(page_index, clip, at)
            })
        };
        // A clip carrying ce-dimension anchors pastes as ONE undo entry, so
        // the anchors' re-pointing or detaching undoes with the paste.
        let (outcome, report) = if pdfcer_vector::verbs::copy::clip_carries_anchors(clip) {
            self.grouped(CommandKind::PasteObjects, run)?
        } else {
            run(self)?
        };
        self.anchor_report = report;
        Ok(outcome)
    }
}
