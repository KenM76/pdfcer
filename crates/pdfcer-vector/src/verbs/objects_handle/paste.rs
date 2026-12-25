//! Pasting page objects.

use super::*;
use crate::{Matrix, ObjectClip};
use pdfcer_model::object::ObjId;

impl<H: ObjectsHost> ObjectsMut<'_, H> {
    /// **Paste a clipboard payload onto a page** (`Pass 120.0`).
    ///
    /// `at` is a **page-space** matrix, the same contract
    /// `Self::transform_objects` takes: `Matrix::IDENTITY` is paste-in-place,
    /// `Matrix::translate` is paste-with-offset, and `Matrix::about` gives
    /// paste-scaled and paste-rotated. One verb, four gestures.
    ///
    /// The clip's resources are imported at fresh object numbers, bound to
    /// fresh names on the destination page, and the copied bytes are rewritten
    /// to use them — see [`crate::clip::plan_paste`] for why every
    /// binding gets a fresh name even when the source's spelling is free.
    ///
    /// ONE undoable command, however many objects arrive.
    ///
    /// A pasted ce dimension anchored to a target pasted with it follows the
    /// copy of the target; one whose target was not in the clip loses that
    /// anchor, is listed detached by [`crate::edit::Dimensions::last_anchor_resolutions`] and
    /// gets a `paste:` disclosure. A clip carrying anchors pastes as one undo
    /// entry with its annotations, so undo restores the anchors exactly.
    ///
    /// # Errors
    ///
    /// [`EditError::Clip`] for a payload from a newer build or an inconsistent
    /// one; the session-level guards this shares with every content-appending
    /// verb — encryption, an enforced certification, a missing page.
    pub fn paste_objects(
        &mut self,
        page_index: usize,
        clip: &ObjectClip,
        at: Matrix,
    ) -> Result<PasteOutcome, H::Error> {
        self.paste_objects_on_layer(page_index, clip, at, None)
    }

    /// [`Self::paste_objects`], placing everything pasted on `layer`
    /// (`Pass 358.5`).
    ///
    /// The pasted page content is wrapped in one `/OC /name BDC … EMC`
    /// section (§8.11.3.2), binding `name` in the page's `/Properties` when
    /// the page has no name for the group yet; every pasted annotation gets
    /// `/OC` (§12.5.2 Table 164). `layer: None` is exactly
    /// [`Self::paste_objects`]. With a layer, the paste and everything it
    /// placed is ONE undo entry, labelled as the paste. A layered image or
    /// form XObject in the clip keeps its own `/OC`, which the section
    /// intersects (§8.11.3.3).
    ///
    /// # Errors
    ///
    /// Those of [`Self::paste_objects`], and [`EditError::LayerNotFound`]
    /// before any write when `layer` is not registered in `/OCProperties
    /// /OCGs`.
    pub fn paste_objects_on_layer(
        &mut self,
        page_index: usize,
        clip: &ObjectClip,
        at: Matrix,
        layer: Option<ObjId>,
    ) -> Result<PasteOutcome, H::Error> {
        self.session.paste_on_layer(page_index, clip, at, layer)
    }
}
