//! What a text verb needs from the session beyond [`SessionHost`].

use std::sync::Arc;

use pdfcer_model::content::ContentStream;
use pdfcer_model::page_tree::Page;
use pdfcer_session::apply::SessionHost;

use crate::addtext::{AddTextError, AddTextRequest};
use crate::edit::EditRequest;
use crate::edit::{EditError, OpRec};

/// A page's current content and its operator records.
pub type TextWalk = (Arc<ContentStream>, Arc<Vec<OpRec>>);

/// A session a text edit runs on: the commit hooks of [`SessionHost`] plus two
/// facts only the wrapping session holds.
pub trait TextHost: SessionHost {
    /// What [`Self::snapshot_marks`] captures for [`Self::apply_marks`].
    type Marks;

    /// The page's current content with its operator records. The wrapper
    /// memoises it across edits, so the host owns the cache.
    fn page_text_walk(&self, page: &Page) -> Result<TextWalk, EditError>;

    /// Plan `req` as a preview against form XObject `object`'s own content and
    /// discard the plan: `Ok(())` when the edit would go through, otherwise
    /// the refusal it would raise. Reads only; the host is not modified.
    fn form_edit_check(&self, req: &EditRequest, object: u32) -> Result<(), EditError>;

    /// Move the notes the last commit's structure refresh left into `into`.
    fn take_structure_notes(&mut self, into: &mut Vec<String>);

    /// Capture the page's content and annotations before an add, when `req`
    /// asks for a layer, hand-signature or OCR-layer mark; `None` when it
    /// asks for none. Refuses an unregistered layer or a bad field name.
    ///
    /// # Errors
    ///
    /// [`AddTextError::Layer`] or [`AddTextError::HandSignature`].
    fn snapshot_marks(&mut self, req: &AddTextRequest)
    -> Result<Option<Self::Marks>, AddTextError>;

    /// Wrap what the add created since `snapshot` in the marks `req` asks for,
    /// undoing the add when the wrap fails.
    ///
    /// # Errors
    ///
    /// [`AddTextError::Layer`] or [`AddTextError::HandSignature`].
    fn apply_marks(
        &mut self,
        req: &AddTextRequest,
        snapshot: &Self::Marks,
    ) -> Result<(), AddTextError>;
}
