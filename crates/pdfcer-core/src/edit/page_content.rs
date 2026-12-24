//! Page content-stream access and the text-edit command helper.

use super::*;

impl EditSession {
    // -- basic vector editing (Pass 9c-min, decision 011 §2.5) --------

    /// Paste `clip` at `at` on the page, with no optional-content layer assignment.
    pub(super) fn paste_objects_unlayered(
        &mut self,
        page_index: usize,
        clip: &crate::vector::ObjectClip,
        at: crate::vector::Matrix,
    ) -> Result<(PasteOutcome, Vec<crate::dimension::Resolved>), EditError> {
        paste::paste_objects_unlayered(self, page_index, clip, at).map_err(EditError::from)
    }

    /// **A cheap number that changes whenever a page's drawable content
    /// changes**, so a front end can tell that its own decomposition has gone
    /// stale without paying for a second one (`Pass 186.0`).
    ///
    /// # Why this exists
    ///
    /// `pdfcer-gui` asked for it by name, and the reason is a real class of
    /// defect rather than an optimisation. A shell maintains its own object
    /// model of the page — it must, because that is what the operator clicks
    /// on — and every geometry verb here is addressed by an **index into a
    /// decomposition**. If the two models disagree by one object, a drag
    /// lands on the wrong object and returns `Ok`. Nothing in either process
    /// can notice: the index is in range on both sides.
    ///
    /// So the shell needs a continuous, cheap agreement check. Comparing
    /// object *counts* means decomposing twice; comparing this number means
    /// comparing two `u64`s. Its own words: *"our funnel already bumps an
    /// edit epoch on every successful edit, and a per-page generation from
    /// your side is what would let us assert agreement continuously rather
    /// than in a test."*
    ///
    /// # What it is, exactly
    ///
    /// A 64-bit FNV-1a hash of the [`PageModelKey`](pdfcer_vector::page_memo::PageModelKey) the internal decomposition
    /// cache is keyed on — the page's identity, every `/Contents` entry with
    /// its staged span, and the page's effective `/Resources` — **plus the
    /// descended-form set that key cannot contain**.
    ///
    /// This paragraph used to end *"because it is literally the cache key"*,
    /// and that sentence was the defect stated as a reassurance. The cache
    /// compares the key AND then re-reads the form spans separately, because
    /// which forms a page reaches is an output of the walk rather than an input
    /// to it. Publishing the key alone therefore made this number STRICTLY
    /// WEAKER than the crate's own staleness test, and an edit inside a form
    /// XObject left it unchanged (`Pass 197.0`).
    ///
    /// # What it does NOT promise, and this matters to a caller
    ///
    /// - **It is not a content digest.** Two *different* pages can collide,
    ///   as any 64-bit hash can. It answers "has this page's model changed
    ///   since I last looked", not "are these two pages the same".
    /// - **It is not stable across sessions or across saves.** A staged span
    ///   is an offset into this session's staging buffer. Reopen the document
    ///   and the same visual page yields a different number. Compare it only
    ///   against a value from the same [`EditSession`].
    /// - **It changes on edits that do not change the picture.** Re-staging
    ///   byte-identical content moves the span. False "changed" is the safe
    ///   direction: it costs a redundant re-decomposition, where a false
    ///   "unchanged" costs an edit to the wrong object.
    /// - **It says nothing about annotations.** Those are addressed by
    ///   [`ObjId`] and never by index, so they cannot skew this way
    ///   (`request_edit_verbs_read_the_base_not_the_overlay` §7 verified the
    ///   whole group).
    ///
    /// # Errors
    ///
    /// [`EditError::PageOutOfRange`] for a page index outside the document
    /// **as this session has it** — which, since `Pass 186.0`, is the same
    /// page set every editing verb resolves against.
    pub fn page_content_generation(&mut self, page_index: usize) -> Result<u64, EditError> {
        let pages = self.pages()?;
        let count = pages.len();
        let page = pages
            .get(page_index)
            .ok_or(EditError::PageOutOfRange {
                index: page_index,
                count,
            })?
            .clone();

        // The memo runs the decomposition so the DESCENDED-FORM set exists
        // (which forms a page reaches is an output of the walk) and folds
        // it into the digest. A page whose content will not decode has no
        // model to be stale against, so that error is deliberately
        // discarded: this accessor's contract is "has the model changed",
        // not "is the page decodable".
        Ok(self.page_memo.generation(&self.core, &page))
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
            std::sync::Arc<crate::content::ContentStream>,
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
            std::sync::Arc<crate::content::ContentStream>,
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
            std::sync::Arc<crate::content::ContentStream>,
            std::sync::Arc<crate::vector::PageObjects>,
        ),
        crate::content::ContentError,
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
