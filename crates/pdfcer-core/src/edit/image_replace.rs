//! Replace a placed image's pixels in place (pdfcer-gui request G156).

use super::{CommandKind, EditError, EditSession, ImageFit, ObjectWrite, PermissionBit};
use crate::image_import::ImportedImage;
use crate::object::{ObjId, Object};
use crate::vector::{ImageObject, ImageSource, VectorObject};
pub use pdfcer_deskew::ImageReplaceOutcome;

/// The `/XObject` resource-name prefix a replacement is bound under.
const XOBJECT_PREFIX: &str = "pdfcerIm";

impl EditSession {
    /// **Replace the pixels of a placed image**, keeping where it is drawn,
    /// its size and its stacking order — one undo entry
    /// ([`CommandKind::ReplaceImage`]).
    ///
    /// `object_index` indexes [`Self::page_objects`]. The image's `Do` (or
    /// its whole inline `BI … EI`, §8.9.7) is replaced by a `Do` of a new
    /// image XObject at the same point in the content stream, so the CTM in
    /// force — position, size, rotation, clip, opacity and layer — is the
    /// one the old image had. An image occupies the unit square under that
    /// CTM (ISO 32000-1 §8.9.4), so the new image is fitted to the same
    /// unit square:
    ///
    /// - [`ImageFit::Stretch`] fills it exactly, distorting a different
    ///   aspect ratio;
    /// - [`ImageFit::Contain`] keeps the new image's displayed aspect ratio,
    ///   measured against the old image's extent on the page, and centres
    ///   it. The image is then drawn under an extra `q … cm … Q`.
    ///
    /// The source's EXIF orientation is applied as [`Self::add_image`]
    /// applies it. Only this placement changes: other placements of the old
    /// XObject keep drawing it, and its bytes remain in an incremental save
    /// (redaction is the verb that removes content from a file).
    ///
    /// # Errors
    ///
    /// - [`EditError::ReplaceImageOnOther`] when the object is a path, text
    ///   or a form XObject.
    /// - [`EditError::ImageRectDegenerate`] when the old image's extent has
    ///   no area.
    /// - [`crate::vector::VectorEditError::ObjectOutOfRange`],
    ///   [`EditError::PageOutOfRange`], [`EditError::VectorEditNoContents`],
    ///   [`EditError::DocumentEncrypted`],
    ///   [`EditError::CertificationForbidsChange`],
    ///   [`EditError::ObjectCreationWouldExposeHiddenObjects`].
    pub fn replace_image(
        &mut self,
        page_index: usize,
        object_index: usize,
        image: &ImportedImage,
        fit: ImageFit,
    ) -> Result<ImageReplaceOutcome, EditError> {
        pdfcer_deskew::replace_image(self, page_index, object_index, image, fit)
    }

    /// The image placement `object_index` on `page_index`, after the gates
    /// every image edit shares: encryption, certification and hidden
    /// objects. Paths, text and form XObjects are refused.
    pub(super) fn editable_placed_image(
        &mut self,
        page_index: usize,
        object_index: usize,
    ) -> Result<ImageObject, EditError> {
        if crate::encryption_gate::forbids(&self.core.base, &[PermissionBit::ModifyContents]) {
            return Err(EditError::DocumentEncrypted);
        }
        self.check_certification()?;
        let suppressed = self.core.base.suppressed_object_count();
        if suppressed > 0 {
            return Err(EditError::ObjectCreationWouldExposeHiddenObjects { count: suppressed });
        }
        let model = self.objects_mut().page_objects(page_index)?;
        placed_image(&model, object_index)
    }

    /// Replace the placement at `span` (a `Do`, or a whole inline image) by
    /// `invocation(name)`, where `name` is a fresh `/XObject` resource name
    /// bound to `image_id` on the page. `prior` holds the writes that created
    /// the image. One undo entry of `kind`; returns `name`.
    pub(super) fn repoint_image_placement(
        &mut self,
        kind: CommandKind,
        page_index: usize,
        span: crate::span::ByteSpan,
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
        self.commit(command);
        Ok(name)
    }
}

/// The placed (non-form) image `object_index` of `model`.
pub(super) fn placed_image(
    model: &crate::vector::PageObjects,
    object_index: usize,
) -> Result<ImageObject, EditError> {
    match model.objects.get(object_index) {
        None => Err(crate::vector::VectorEditError::ObjectOutOfRange {
            index: object_index,
            count: model.objects.len(),
        }
        .into()),
        Some(VectorObject::Image(img)) if img.source != ImageSource::Form => Ok(img.clone()),
        Some(other) => Err(EditError::ReplaceImageOnOther {
            index: object_index,
            kind: kind_of(other),
        }),
    }
}

const fn kind_of(o: &VectorObject) -> &'static str {
    match o {
        VectorObject::Path(_) => "path",
        VectorObject::Text(_) => "text",
        VectorObject::Image(_) => "form",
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
        span: crate::span::ByteSpan,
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
