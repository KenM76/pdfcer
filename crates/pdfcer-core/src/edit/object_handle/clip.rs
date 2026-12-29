//! The session-bound half of pasting page objects: layers and the anchor report.

use crate::edit::*;

/// The body of `ObjectsHost::paste_on_layer`.
pub(super) fn paste_on_layer_session(
    session: &mut EditSession,
    page_index: usize,
    clip: &pdfcer_vector::ObjectClip,
    at: pdfcer_vector::Matrix,
    layer: Option<ObjId>,
) -> Result<PasteOutcome, EditError> {
    let run = |s: &mut EditSession| {
        crate::edit::content_mark::on_layer_if(s, page_index, layer, |s| {
            crate::edit::page_content::paste_objects_unlayered(s, page_index, clip, at)
        })
    };
    // A clip carrying ce-dimension anchors pastes as ONE undo entry, so
    // the anchors' re-pointing or detaching undoes with the paste.
    let (outcome, report) = if pdfcer_vector::verbs::copy::clip_carries_anchors(clip) {
        crate::edit::undo_group::grouped(session, CommandKind::PasteObjects, run)?
    } else {
        run(session)?
    };
    session.anchor_report = report;
    Ok(outcome)
}
