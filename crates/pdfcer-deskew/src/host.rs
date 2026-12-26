//! What the deskew and upscale verbs need from the editing session.

use pdfcer_model::object::{Dict, ObjId};
use pdfcer_model::span::ByteSpan;
use pdfcer_session::apply::SessionHost;
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::kind::CommandKind;
use pdfcer_vector::ImageObject;

/// Why a deskew or upscale was refused, one for one with the
/// `pdfcer_core::edit::EditError` variants of the same name.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DeskewFault {
    /// `EditError::DeskewUnsupported`: the image cannot be rotated.
    #[error("the image cannot be deskewed: {reason}")]
    Unsupported {
        /// One clause.
        reason: String,
    },
    /// `EditError::ImageUpscaleUnsupported`: the image cannot be enlarged.
    #[error("the image cannot be upscaled: {reason}")]
    UpscaleUnsupported {
        /// One clause.
        reason: String,
    },
    /// `EditError::ObjectNumbersExhausted`.
    #[error("no object numbers are left")]
    ObjectNumbersExhausted,
}

/// The session operations the verbs share with image replacement; the
/// editing session implements it.
pub trait DeskewHost: SessionHost + Sized {
    /// The session's error, which every [`DeskewFault`] converts into.
    type Error: From<DeskewFault>;

    /// Placed image `object_index` on page `page_index`, after the
    /// edit-permission, certification and hidden-object refusals.
    ///
    /// # Errors
    ///
    /// The session's refusals; an object that is not an image.
    fn editable_placed_image(
        &mut self,
        page_index: usize,
        object_index: usize,
    ) -> Result<ImageObject, Self::Error>;

    /// The index of the page's largest placed image, or `None`.
    fn largest_page_image(&mut self, page_index: usize) -> Result<Option<usize>, Self::Error>;

    /// Page `page_index`'s inherited `/Resources`, empty when it has none.
    ///
    /// # Errors
    ///
    /// A page tree that cannot be read.
    fn page_resources(&mut self, page_index: usize) -> Result<Dict, Self::Error>;

    /// Replace the placement at `span` (its `Do`) with `invocation` of new
    /// XObject `image_id`, committing `prior` and the content change as one
    /// `kind` undo entry; returns the resource name used.
    ///
    /// # Errors
    ///
    /// The session's content-edit refusals.
    fn repoint_image_placement(
        &mut self,
        kind: CommandKind,
        page_index: usize,
        span: ByteSpan,
        image_id: ObjId,
        prior: Vec<ObjectWrite>,
        invocation: fn(&[u8]) -> Vec<u8>,
    ) -> Result<Vec<u8>, Self::Error>;

    /// Delete `old` in the same undo entry when nothing else on the page
    /// may still draw it; returns whether it was deleted.
    ///
    /// # Errors
    ///
    /// A page that cannot be decomposed.
    fn drop_replaced_image(
        &mut self,
        kind: CommandKind,
        page_index: usize,
        old: ObjId,
    ) -> Result<bool, Self::Error>;
}
