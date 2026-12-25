//! Page content-stream access and the text-edit command helper.

use super::*;

impl EditSession {
    /// Paste `clip` at `at` on the page, with no optional-content layer assignment.
    pub(super) fn paste_objects_unlayered(
        &mut self,
        page_index: usize,
        clip: &crate::vector::ObjectClip,
        at: crate::vector::Matrix,
    ) -> Result<(PasteOutcome, Vec<pdfcer_dimension::Resolved>), EditError> {
        paste::paste_objects_unlayered(self, page_index, clip, at).map_err(EditError::from)
    }

    /// Moved: [`ObjectsMut::page_content_generation`](crate::edit::ObjectsMut).
    #[deprecated(
        since = "0.201.0",
        note = "use session.objects_mut().page_content_generation(..); forwarder: gui"
    )]
    pub fn page_content_generation(&mut self, page_index: usize) -> Result<u64, EditError> {
        self.objects_mut().page_content_generation(page_index)
    }

    /// The cache lookup shared by [`Self::page_objects`] and the editing
    /// verbs, so both populate and both benefit from one entry.
    ///
    /// A second implementation of this would be a second answer to "is the
    /// cached model current", and the two would eventually disagree — which
    /// for a cache keyed to object INDICES means an edit addressing the wrong
    /// objects.
    ///
    /// Returns the decoded stream as well as the model: the decode is the
    /// expensive half and both callers need it.
    /// A page's decoded content and its text-edit operator records, memoised
    /// (`Pass 366.0`). Reuses `page_memo`'s decode when it is
    /// current.
    pub(super) fn page_text_walk(
        &self,
        page: &Page,
    ) -> Result<
        (
            std::sync::Arc<pdfcer_model::content::ContentStream>,
            std::sync::Arc<Vec<crate::text_edit::edit::OpRec>>,
        ),
        crate::text_edit::EditError,
    > {
        pdfcer_text_edit::walk_cache::page_text_walk(
            &self.core,
            &self.page_memo,
            &self.text_walk_cache,
            page,
        )
    }

    /// The page's parsed content stream and its object list, memoised per page.
    pub(super) fn page_content_and_objects(
        &mut self,
        page: &Page,
    ) -> Result<
        (
            std::sync::Arc<pdfcer_model::content::ContentStream>,
            std::sync::Arc<crate::vector::PageObjects>,
        ),
        EditError,
    > {
        self.page_content_and_objects_memo(page)
            .map_err(EditError::VectorEditContent)
    }

    /// The page's content and decomposition through the memo; the body of
    /// the `ObjectHost` method of the same name.
    pub(crate) fn page_content_and_objects_memo(
        &mut self,
        page: &Page,
    ) -> Result<
        (
            std::sync::Arc<pdfcer_model::content::ContentStream>,
            std::sync::Arc<crate::vector::PageObjects>,
        ),
        pdfcer_model::content::ContentError,
    > {
        self.page_memo.content_and_objects(&self.core, page)
    }

    /// The command that rewrites `content_id` (a stream of `page`) to
    /// `new_content`, with the `prior` writes riding in it
    /// (`pdfcer_text_edit::verbs::splice::text_edit_command`).
    pub(super) fn text_edit_command(
        &mut self,
        kind: CommandKind,
        content_id: ObjId,
        page: &Page,
        new_content: Vec<u8>,
        prior: Vec<ObjectWrite>,
        disclosures: &mut Vec<String>,
    ) -> Result<(Command, Option<DecoupledContent>), EditError> {
        pdfcer_text_edit::verbs::splice::text_edit_command(
            &mut self.core,
            kind,
            content_id,
            page,
            new_content,
            prior,
            disclosures,
        )
        .map_err(EditError::from)
    }

    /// The shared scan behind `find_text` and the find-and-mark redaction
    /// path, over the SESSION's view rather than the base revision so page
    /// indices agree with `page_slots`. See
    /// [`pdfcer_text_edit::scan::scan_text_matches`].
    pub(super) fn scan_text_matches(
        &mut self,
        matcher: &dyn Fn(&str) -> Vec<(usize, usize)>,
        whole_word: Option<WordBoundary>,
    ) -> Result<TextSearch, EditError> {
        Ok(pdfcer_text_edit::scan::scan_text_matches(
            &self.view(),
            matcher,
            whole_word,
        )?)
    }

    /// The effective `/Rotate` of page `page_index`; 0 past the end, where
    /// the caller reports the range error.
    pub(super) fn page_rotation_at(&self, page_index: usize) -> Result<u16, EditError> {
        Ok(self.pages()?.get(page_index).map_or(0, |p| p.rotate))
    }

    /// `{prefix}{n}` for the least `n >= 1` not in `resources`' `category`.
    pub(super) fn free_name_in(&self, resources: &Dict, category: &[u8], prefix: &str) -> Vec<u8> {
        pdfcer_vector::verbs::resources::free_name_in(&self.core, resources, category, prefix)
    }
}
