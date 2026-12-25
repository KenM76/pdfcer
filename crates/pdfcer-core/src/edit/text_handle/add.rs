//! Adding new text to a page, and placing text on new pages.

use super::TextEditsMut;
use crate::edit::*;

impl TextEditsMut<'_> {
    /// Add a NEW single-line text run at operator coordinates as one undo-able
    /// command — the session-integrated sibling of the
    /// free-function [`add_text`](crate::text_edit::add_text), reusing the
    /// shared [`plan_add_text`](crate::text_edit::addtext::plan_add_text)
    /// planner so the two never drift.
    ///
    /// Synthesizes a fresh `BT…ET` run and APPENDS it as a new content stream
    /// in the page `/Contents` array (§7.7.3.3), leaving every original content
    /// stream **byte-identical** (R32/R46); adds one Standard-14 font dict to
    /// the page `/Resources` `/Font` (no embedding, R79; the §7.7.3.4
    /// inheritance trap handled by the planner). It is genuine page content —
    /// editable afterward by [`Self::edit_text`] / [`Self::format_text`] —
    /// **never** a FreeText annotation (R78).
    ///
    /// Lands as ONE [`CommandKind::AddText`]: the two created objects
    /// (before `None`) and the modified page dict (before = the current value)
    /// are one undo entry, so undo removes the created objects and restores the
    /// byte-identical original page dict. The planner reads the SESSION-current
    /// page dict (via [`EditSession::graph`]), so an `/Annots` a prior op added to the
    /// same page is preserved.
    ///
    /// # Errors
    ///
    /// The same [`AddTextError`](crate::text_edit::AddTextError) the free
    /// function raises — a named font refusal (R71), an out-of-range page,
    /// empty text, an invalid size, encryption, or an object-creation/`/Size`
    /// conflict; [`AddTextError::Layer`](crate::text_edit::AddTextError::Layer)
    /// or [`AddTextError::HandSignature`](crate::text_edit::AddTextError::HandSignature)
    /// when [`AddTextRequest::layer`](crate::text_edit::AddTextRequest::layer)
    /// or [`AddTextRequest::hand_signature`](crate::text_edit::AddTextRequest::hand_signature)
    /// cannot be honoured. A refusal happens BEFORE any mutation (rule 4): the session is
    /// left untouched, because [`plan_add_text`](crate::text_edit::addtext::plan_add_text)
    /// returns `Err` before any `commit`.
    pub fn add_text(
        &mut self,
        req: &crate::text_edit::AddTextRequest,
    ) -> Result<crate::text_edit::AddTextReport, crate::text_edit::AddTextError> {
        pdfcer_text_edit::verbs::add::add_text(self.session, req)
    }

    /// **Import a plain-text document**: create as many pages as `text` needs,
    /// pour it into them, and land the whole thing as **ONE undo entry**.
    ///
    /// The import half of `export_text`. Unlike [`Self::add_text`], which
    /// emits overflow past the paper edge by design (R76), **overflow creates
    /// a page**.
    ///
    /// # What it reuses, and what it therefore cannot get wrong
    ///
    /// Everything except the pagination:
    ///
    /// - the wrap is the shipped 16.1 boxed [`Self::add_text`], measured by
    ///   §9.4.4 AFM advances through the ONE greedy breaker
    ///   ([`pdfcer_fonts::linebreak::greedy_pack`]);
    /// - the pages are created by building a scaffold document of blank pages
    ///   and splicing them in with [`page_ops_mut().insert_pages`](crate::edit::EditSession::page_ops_mut), so `/Count`
    ///   propagation, object renumbering and stream re-staging are the code
    ///   that already does those;
    /// - the fold is [`EditSession::coalesce_last`].
    ///
    /// There is no second wrapper, no second emitter and no second splice. The
    /// module documentation on [`crate::text_edit::placetext`] carries the
    /// reasoning, the sanitisation rules and the spec citations.
    ///
    /// # The undo entry, and the one case where there is more than one
    ///
    /// An import is `1 + N` commands underneath (one insert, one add per
    /// non-blank page) folded into a single
    /// [`CommandKind::PlaceText`]. The fold is **checked, not assumed**:
    /// [`EditSession::coalesce_last`] returns `false` when the undo stack is shorter
    /// than the group, which happens when an import needs more commands than
    /// [`MAX_UNDO_DEPTH`] (an import of more than 255 non-blank pages). In that
    /// case **every page was still placed** — only the grouping failed — and
    /// `PlaceTextReport::coalesced` is `false` with
    /// `PlaceTextReport::undo_entries` giving the real count, so a shell can
    /// say so instead of promising one undo it does not have.
    ///
    /// # Where the pages go
    ///
    /// `position` places them relative to the pages already open, so an import
    /// **appends into the current document** rather than demanding an empty
    /// one. It does need at least one existing page to splice beside —
    /// [`page_ops_mut().insert_pages`](crate::edit::EditSession::page_ops_mut) resolves its insertion point from a sibling slot
    /// — and says so by name
    /// ([`PlaceTextError::NoPageToInsertBeside`](crate::text_edit::PlaceTextError::NoPageToInsertBeside))
    /// rather than creating a page-less document.
    ///
    /// The created pages are
    /// `report.first_page_index .. report.first_page_index + report.pages_created`
    /// in the document as it stands after the call.
    ///
    /// # Disclosure (rule 4)
    ///
    /// The returned [`PlaceTextReport`](crate::text_edit::PlaceTextReport)
    /// carries every judgement the import made — pages created, blank pages
    /// kept, characters placed, whitespace normalised, tabs collapsed (and
    /// therefore indentation lost), form feeds honoured as page breaks,
    /// control characters dropped, characters the face could not encode, words
    /// too wide to break, and paragraphs cut across a page boundary — plus
    /// ready-to-print `disclosures`. A shell that prints the disclosures has
    /// discharged the obligation.
    ///
    /// # Errors
    ///
    /// [`PlaceTextError`](crate::text_edit::PlaceTextError): empty or
    /// whitespace-only text, an invalid size, margins that leave no column, a
    /// column too short for one line, a character the face cannot encode under
    /// the default [`Unmappable::Refuse`](crate::text_edit::Unmappable::Refuse)
    /// policy, a page-less document, or a failure from the underlying insert /
    /// add. **Every refusal happens before any page exists**: the whole plan is
    /// computed, and can refuse, without touching the session.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use pdfcer_model::document::Document;
    /// use pdfcer_core::edit::EditSession;
    /// use pdfcer_core::pageops::InsertPosition;
    /// use pdfcer_core::text_edit::PageTemplate;
    ///
    /// let doc = Document::load(std::path::Path::new("in.pdf"))?;
    /// let mut session = EditSession::new(doc);
    /// let text = std::fs::read_to_string("notes.txt")?;
    /// let report = session.text_mut().place_text(&text, &PageTemplate::new(), InsertPosition::End)?;
    /// println!("{} page(s) from {} characters", report.pages_created, report.chars_placed);
    /// for d in &report.disclosures {
    ///     eprintln!("{d}");
    /// }
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn place_text(
        &mut self,
        text: &str,
        template: &crate::text_edit::PageTemplate,
        position: crate::pageops::InsertPosition,
    ) -> Result<crate::text_edit::PlaceTextReport, crate::text_edit::PlaceTextError> {
        pdfcer_text_edit::verbs::add::place_text(
            self.session,
            text,
            template,
            |session| {
                let existing = session.pages().map_err(EditError::PageTree)?.len();
                Ok((existing, position.slot(existing)))
            },
            |session, scaffold, pages| {
                let view = DocumentView::new(scaffold, scaffold.bytes(), scaffold.version());
                session
                    .page_ops_mut()
                    .insert_pages(&view, pages, position)?;
                Ok(())
            },
        )
    }
}
