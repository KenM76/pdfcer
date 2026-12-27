//! The vector-object feature handle: listing, moving, transforming,
//! copying, pasting, deleting, painting, grouping and restacking page
//! objects, reached as `session.objects()` (previews and copies) or
//! `session.objects_mut()` (edits). Path node editing is on `nodes_mut()`.

mod clip;
mod host;

use crate::edit::*;
use pdfcer_vector::verbs::objects_handle as handle;

impl handle::ObjectsHost for EditSession {
    type Error = EditError;

    fn paste_on_layer(
        &mut self,
        page_index: usize,
        clip: &crate::vector::ObjectClip,
        at: crate::vector::Matrix,
        layer: Option<ObjId>,
    ) -> Result<PasteOutcome, EditError> {
        crate::edit::object_handle::clip::paste_on_layer_session(self, page_index, clip, at, layer)
    }
}

/// Read-only verbs; a `Copy` borrow from [`EditSession::objects`].
pub type Objects<'a> = handle::Objects<'a, EditSession>;

/// Edits, from [`EditSession::objects_mut`]. The verbs live on the generic
/// handle in `pdfcer_vector::verbs::objects_handle`.
pub type ObjectsMut<'a> = handle::ObjectsMut<'a, EditSession>;

impl EditSession {
    /// The read-only objects verbs of this session.
    pub const fn objects(&self) -> Objects<'_> {
        Objects::new(self)
    }

    /// Moved: [`ObjectsMut::unshare_form`](crate::edit::ObjectsMut).
    #[deprecated(
        since = "0.202.0",
        note = "use session.objects_mut().unshare_form(..); forwarder: gui"
    )]
    pub fn unshare_form(
        &mut self,
        page_index: usize,
        form: ObjId,
    ) -> Result<UnshareFormReport, EditError> {
        self.objects_mut().unshare_form(page_index, form)
    }

    /// The objects edits of this session.
    pub const fn objects_mut(&mut self) -> ObjectsMut<'_> {
        ObjectsMut::new(self)
    }
}
