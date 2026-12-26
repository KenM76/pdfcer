//! Replace a placed image's pixels in place (pdfcer-gui request G156).

use super::{CommandKind, EditError, EditSession, ImageFit, ObjectWrite};
use crate::vector::ImageObject;
pub use pdfcer_deskew::ImageReplaceOutcome;
use pdfcer_import::image_import::ImportedImage;
use pdfcer_model::object::{ObjId, Object};

/// The `/XObject` resource-name prefix a replacement is bound under.
const XOBJECT_PREFIX: &str = "pdfcerIm";

impl EditSession {
    /// Moved: [`DeskewMut::replace_image`](crate::edit::DeskewMut).
    #[deprecated(
        since = "0.202.0",
        note = "use session.deskew_mut().replace_image(..); forwarder: gui"
    )]
    pub fn replace_image(
        &mut self,
        page_index: usize,
        object_index: usize,
        image: &ImportedImage,
        fit: ImageFit,
    ) -> Result<ImageReplaceOutcome, EditError> {
        self.deskew_mut()
            .replace_image(page_index, object_index, image, fit)
    }

    /// The image placement `object_index` on `page_index`, after the gates
    /// every image edit shares: encryption, certification and hidden
    /// objects. Paths, text and form XObjects are refused.
    pub(super) fn editable_placed_image(
        &mut self,
        page_index: usize,
        object_index: usize,
    ) -> Result<ImageObject, EditError> {
        self.check_content_edit()?;
        let suppressed = self.core.base.suppressed_object_count();
        if suppressed > 0 {
            return Err(EditError::ObjectCreationWouldExposeHiddenObjects { count: suppressed });
        }
        let model = self.objects_mut().page_objects(page_index)?;
        Ok(pdfcer_deskew::placed_image(&model, object_index)?)
    }

    /// Replace the placement at `span` (a `Do`, or a whole inline image) by
    /// `invocation(name)`, where `name` is a fresh `/XObject` resource name
    /// bound to `image_id` on the page. `prior` holds the writes that created
    /// the image. One undo entry of `kind`; returns `name`.
    pub(super) fn repoint_image_placement(
        &mut self,
        kind: CommandKind,
        page_index: usize,
        span: pdfcer_model::span::ByteSpan,
        image_id: ObjId,
        mut prior: Vec<ObjectWrite>,
        invocation: impl FnOnce(&[u8]) -> Vec<u8>,
    ) -> Result<Vec<u8>, EditError> {
        let pages = self.pages()?;
        let page = pages.get(page_index).ok_or(EditError::PageOutOfRange {
            index: page_index,
            count: pages.len(),
        })?;
        let content_id = *page
            .contents
            .first()
            .ok_or(EditError::VectorEditNoContents { page_index })?;
        let (stream, _) = self.page_content_and_objects(page)?;
        let name = self.free_name_in(&page.resources, b"XObject", XOBJECT_PREFIX);
        let (writes, shared) = crate::text_edit::addtext::bind_resource(
            &self.graph(),
            page.id,
            true,
            b"XObject",
            &name,
            Object::Reference(image_id),
        );
        prior.extend(writes.into_iter().map(|(id, value)| ObjectWrite {
            id,
            before: self.core.state.get(&id).cloned(),
            after: Some(value),
        }));
        let mut disclosures = Vec::new();
        if shared {
            disclosures.push(SHARED_RESOURCES_NOTE.to_owned());
        }
        let mut edits = vec![(span.start, span.end(), invocation(&name))];
        let content = crate::text_edit::edit::splice(&stream.buf, &mut edits);
        let (command, _) =
            self.text_edit_command(kind, content_id, page, content, prior, &mut disclosures)?;
        self.revision_mut().commit(command);
        Ok(name)
    }
}

const SHARED_RESOURCES_NOTE: &str = "replace image: the new /XObject entry was added to a \
     /Resources dictionary shared with other pages or forms; it is unreferenced there and \
     changes nothing about how they render";

impl pdfcer_deskew::ImageReplaceHost for EditSession {
    fn editable_placed_image(
        &mut self,
        page_index: usize,
        object_index: usize,
    ) -> Result<ImageObject, EditError> {
        Self::editable_placed_image(self, page_index, object_index)
    }

    fn repoint_replacement(
        &mut self,
        page_index: usize,
        span: pdfcer_model::span::ByteSpan,
        image_id: ObjId,
        prior: Vec<ObjectWrite>,
        invocation: impl FnOnce(&[u8]) -> Vec<u8>,
    ) -> Result<Vec<u8>, EditError> {
        Self::repoint_image_placement(
            self,
            CommandKind::ReplaceImage,
            page_index,
            span,
            image_id,
            prior,
            invocation,
        )
    }
}
