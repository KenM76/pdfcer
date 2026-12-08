//! Editing a text span in place, its preview, and the capability check.

use super::{TextEdits, TextEditsMut};
use crate::edit::*;

impl<'a> TextEdits<'a> {
    /// Lay out `req`'s replacement exactly as [`TextEditsMut::edit_text`] would
    /// commit it, writing nothing (`Pass 366.0`).
    ///
    /// For a shell drawing typed text in the run's own font while the
    /// operator types: the codes, positions, refusals and disclosures come
    /// from the same plan the commit runs, so what is drawn is what Enter
    /// produces. `pdfcer_render::edit_preview::preview_outlines` turns the
    /// result into page-space outlines through the renderer's own font
    /// loading.
    ///
    /// **Cost.** The first call on a page decodes its content and walks it
    /// (hundreds of milliseconds on a large CAD page); later calls reuse
    /// that and cost a few milliseconds, until an edit changes the page.
    /// A shell may call this once when its editor opens to pay the first
    /// cost up front. `&self`: a shell may call it while a render worker
    /// holds a shared handle to the session. The cache sits behind a lock
    /// inside the session, which stays `Send + Sync`.
    ///
    /// **Scope.** Page content only. Text inside a form XObject returns the
    /// page's own error (usually [`crate::text_edit::EditError::NoMatch`])
    /// although [`TextEditsMut::edit_text`] with [`crate::text_edit::EditTarget::Auto`]
    /// would go on to edit it; a [`crate::text_edit::EditTarget::Form`]
    /// request is refused as unsupported.
    ///
    /// Nothing is staged, no command is recorded, and the undo stack does
    /// not change.
    ///
    /// # Errors
    ///
    /// The same [`crate::text_edit::EditError`] [`TextEditsMut::edit_text`] returns
    /// for the page's content: a refused character, no match, an
    /// unsupported run, an encrypted document, a bad page index.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// # use pdfcer_core::{document::Document, edit::EditSession};
    /// use pdfcer_core::text_edit::{EditOptions, EditRequest};
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let mut session = EditSession::new(Document::load(std::path::Path::new("drawing.pdf"))?);
    /// // The operator has typed "Howdy" over "Hello" so far.
    /// let req = EditRequest::find_replace(0, "Hello", "Howdy");
    /// let preview = session.text().edit_text_preview(&req, &EditOptions::default())?;
    /// for g in &preview.glyphs {
    ///     println!("{:?} code {} at {:?}", g.ch, g.code, g.matrix);
    /// }
    /// assert!(!session.can_undo());
    /// # Ok(())
    /// # }
    /// ```
    pub fn edit_text_preview(
        self,
        req: &crate::text_edit::EditRequest,
        opts: &crate::text_edit::EditOptions,
    ) -> Result<crate::text_edit::TextEditPreview, crate::text_edit::EditError> {
        let this = self.session;
        use crate::text_edit::EditError as TeError;
        use crate::text_edit::edit::{EditPlanTarget, PlanMode, plan_edit_with_records};

        if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::ModifyContents]) {
            return Err(TeError::Encrypted);
        }
        if matches!(req.target, crate::text_edit::EditTarget::Form { .. }) {
            return Err(TeError::Unsupported(
                crate::text_edit::UnsupportedCause::InsideFormXObject { object: None },
            ));
        }
        let pages = this.pages()?;
        let page = pages
            .get(req.page_index)
            .ok_or(TeError::PageIndex(req.page_index))?
            .clone();
        let target = EditPlanTarget::page(&page)?;
        let (stream, recs) = this.page_text_walk(&page)?;
        let plan = plan_edit_with_records(
            &this.view(),
            &target,
            &stream,
            &recs,
            req,
            opts,
            PlanMode::Preview,
        )?;
        let mut preview = crate::text_edit::edit::preview_from_layout(
            req.page_index,
            plan.layout,
            plan.report.disclosures,
            plan.rewritten,
            plan.font_program,
        );
        preview.cid_to_gid = plan.cid_to_gid;
        Ok(preview)
    }

    /// Whether the run whose show operator `span` names can be edited at all
    /// — asked at caret placement, before the operator types anything.
    ///
    /// Plans a deletion of the whole operator through the same path as
    /// [`Self::edit_text_preview`] and discards the plan, so every run-level
    /// refusal [`TextEditsMut::edit_text`] would give (vertical writing, an
    /// unreadable font map, a rotated run, an encrypted file, …) arrives here
    /// first, with the same value. Per-character refusals are not run-level
    /// and are answered by [`Self::run_repertoire`]. Page content only; a
    /// run inside a form XObject is asked with [`Self::edit_capability_for`].
    ///
    /// # Errors
    ///
    /// The [`crate::text_edit::EditError`] an edit of this run would raise;
    /// [`crate::text_edit::EditError::PinnedSpanNotFound`] when `span` names
    /// no show operator on the page.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// # use pdfcer_core::{document::Document, edit::EditSession, span::ByteSpan};
    /// use pdfcer_core::text_edit::{EditError, UnsupportedCause};
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let session = EditSession::new(Document::load(std::path::Path::new("drawing.pdf"))?);
    /// let span = ByteSpan { start: 120, len: 14 };
    /// match session.text().edit_capability(0, span) {
    ///     Ok(()) => println!("editable"),
    ///     Err(EditError::Unsupported(UnsupportedCause::VerticalWriting)) => {
    ///         println!("vertical text cannot be edited yet")
    ///     }
    ///     Err(e) => println!("{e}"),
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub fn edit_capability(
        self,
        page_index: usize,
        span: crate::span::ByteSpan,
    ) -> Result<(), crate::text_edit::EditError> {
        let this = self.session;
        let req = crate::text_edit::EditRequest::whole_operator(page_index, span, "");
        this.text()
            .edit_text_preview(&req, &crate::text_edit::EditOptions::default())
            .map(|_| ())
    }
}

impl TextEditsMut<'_> {
    /// Apply one in-place page-text REPLACE edit as a single undo-able command
    /// — the session-integrated sibling of
    /// [`text_edit::edit_text`](crate::text_edit::edit_text), sharing its
    /// locate / re-encode / relayout / font-on-edit-gate surgery (`plan_edit`)
    /// and returning the same [`EditReport`](crate::text_edit::EditReport).
    /// Bytes are produced later, at Save.
    ///
    /// Both exist because the free function returns saved bytes (right for the
    /// one-shot CLI) while an interactive shell needs each edit as one undo entry
    /// without a save-and-reparse per keystroke.
    ///
    /// The surgery walks the page's CURRENT content (a prior edit's staged stream,
    /// see [`EditSession::current_page_content`], else the base), so sequential
    /// edits compose and each `before` restores the exact prior value. Saved
    /// output is minimal-diff (R32/R46): only the content stream object (and any
    /// collapsed extras) differs from the base.
    ///
    /// # Errors
    ///
    /// The same [`text_edit::EditError`](crate::text_edit::EditError) the free
    /// function raises: a named font-on-edit refusal, no match, an unsupported
    /// run, an encrypted document, or a content-parse failure. A refusal happens
    /// BEFORE any mutation (rule 4).
    pub fn edit_text(
        &mut self,
        req: &crate::text_edit::EditRequest,
        opts: &crate::text_edit::EditOptions,
    ) -> Result<crate::text_edit::EditReport, crate::text_edit::EditError> {
        let this = &mut *self.session;
        use crate::text_edit::EditError as TeError;
        use crate::text_edit::EditTarget;
        use crate::text_edit::edit::{EditPlanTarget, PlanMode, plan_edit_with_records};

        if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::ModifyContents]) {
            return Err(TeError::Encrypted);
        }
        let pages = this.pages()?;
        let page = pages
            .get(req.page_index)
            .ok_or(TeError::PageIndex(req.page_index))?
            .clone();

        // The page's own `/Contents` first, exactly as before `Pass 119.0`.
        // Kept as its own branch rather than folded into the shared candidate
        // search for one specific reason: this path reads the session's
        // ALREADY-EDITED raw stream through `current_page_content`, which is
        // what makes five sequential edits accumulate, and that read is not
        // interchangeable with a fresh decode.
        let mut page_attempt = if matches!(req.target, EditTarget::Auto | EditTarget::PageContents)
        {
            match page.contents.first().copied() {
                Some(content_id) => {
                    let (stream, recs) = this.page_text_walk(&page)?;
                    let planned = EditPlanTarget::page(&page).and_then(|target| {
                        plan_edit_with_records(
                            &this.view(),
                            &target,
                            &stream,
                            &recs,
                            req,
                            opts,
                            PlanMode::Commit,
                        )
                    });
                    match planned {
                        Ok(plan) => return this.commit_page_text_edit(content_id, &page, plan),
                        Err(e) => Some(e),
                    }
                }
                None => None,
            }
        } else {
            None
        };
        // A refusal that describes the RUN — a font-coverage refusal, an
        // unsupported anchor — is the answer, and searching a second stream
        // would replace a precise diagnosis with a vague one. Only "not in
        // this buffer" lets the search continue. Same rule as the free
        // function's `plan_edit_anywhere`, and it is spelled out in both
        // places because the two paths must not drift on it.
        if let Some(e) = page_attempt {
            if crate::text_edit::edit::is_locational_error(&e) {
                page_attempt = Some(e);
            } else {
                return Err(e);
            }
        }
        if matches!(req.target, EditTarget::PageContents) {
            return Err(page_attempt.unwrap_or({
                TeError::Unsupported(crate::text_edit::UnsupportedCause::NoContents)
            }));
        }

        this.edit_text_in_form(&page, req, opts, page_attempt)
    }
}
