//! Listing a page's editable objects.

use super::ObjectsMut;
use crate::edit::*;

impl ObjectsMut<'_> {
    /// **The page's vector objects, decomposed — memoised** (`Pass 181.0`).
    ///
    /// The same model [`crate::vector::decompose_page`] returns for
    /// `self.view()`, which is what a shell calls today, but cached: a second
    /// call against unchanged content is free, and — the point — **the
    /// editing verbs consult the same cache**, so a shell that decomposed a
    /// page to obtain object indices does not then pay for the identical
    /// parse again inside `move_objects`.
    ///
    /// # What this is worth
    ///
    /// Measured on a 130k-object CAD drawing, release build
    /// (`tests/edit_latency.rs`):
    ///
    /// ```text
    ///   decompose_page                482 ms
    ///   move_objects (one object)     441 ms   <- essentially one decompose
    ///   decompose again after it      502 ms
    ///   -----------------------------------------
    ///   one drag                      942 ms of parsing
    /// ```
    ///
    /// Routing the shell's call through here removes the middle line: the
    /// verb finds the model already built. The last line cannot be removed by
    /// caching — the edit changed the content, so the post-edit model is one
    /// nobody has yet.
    ///
    /// # Why `&mut self` on a read-shaped method
    ///
    /// Populating a cache is a mutation. The alternative — interior
    /// mutability behind `&self` — would make `EditSession` no longer `Sync`,
    /// and `Send + Sync` is what lets a shell move the whole session to a
    /// worker thread and keep this cost off the UI thread entirely. That is
    /// worth more than the ergonomics of a shared borrow.
    ///
    /// # Errors
    ///
    /// [`EditError::PageOutOfRange`] for an unknown page;
    /// [`EditError::VectorEditNoContents`] for a page with no content stream;
    /// [`EditError::VectorEditContent`] if the content cannot be decoded.
    pub fn page_objects(
        &mut self,
        page_index: usize,
    ) -> Result<std::sync::Arc<crate::vector::PageObjects>, EditError> {
        pdfcer_vector::verbs::listing::list_page_objects(&mut *self.session, page_index)
            .map_err(EditError::from)
    }
}
