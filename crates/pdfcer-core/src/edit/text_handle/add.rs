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
        add_text(self.session, req)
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
    ///   ([`crate::linebreak::greedy_pack`]);
    /// - the pages are created by building a scaffold document of blank pages
    ///   and splicing them in with [`EditSession::insert_pages`], so `/Count`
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
    /// [`EditSession::insert_pages`] resolves its insertion point from a sibling slot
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
    /// use pdfcer_core::document::Document;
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
        place_text(self.session, text, template, position)
    }
}

fn add_text(
    this: &mut EditSession,
    req: &crate::text_edit::AddTextRequest,
) -> Result<crate::text_edit::AddTextReport, crate::text_edit::AddTextError> {
    use crate::text_edit::AddTextError as AtError;
    use crate::text_edit::addtext::plan_add_text;
    use pdfcer_model::authoring::make_raw_stream;

    // Guards mirror the free function and `add_markup`, in the SAME order
    // (encryption → certification → /Size-hides-objects): each is a named
    // refusal made before any work.
    if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::ModifyContents]) {
        return Err(AtError::Encrypted);
    }
    // An enforced-DocMDP certification forbids adding page content
    // (ISO 32000-1 §12.8.4 Table 258). This is the add-text mirror of the
    // `this.check_certification()?` guard `EditSession::add_markup` runs
    // before authoring an annotation — the SAME census machinery, placed
    // in the SAME position relative to the encryption/suppressed guards.
    // Delegating to the shared `refuse_if_certification_forbids` (which the
    // free `add_text` also calls) keeps the GUI and CLI paths in lockstep,
    // so neither operator-facing entry can add page content to an
    // enforced-certified document unguarded.
    crate::text_edit::addtext::refuse_if_certification_forbids(&this.graph())?;
    let suppressed = this.core.base.suppressed_object_count();
    if suppressed > 0 {
        return Err(AtError::HiddenObjects { count: suppressed });
    }

    // Plan against the SESSION overlay (session-aware page dict + resources),
    // then drop the immutable graph borrow before mutating.
    let retagged = crate::text_edit::addtext::with_file_unique_tag(req, &this.view());
    let req = retagged.as_ref().unwrap_or(req);
    let prep = {
        let pages = this.pages()?;
        let page = pages
            .get(req.page_index)
            .ok_or(AtError::PageIndex(req.page_index))?;
        plan_add_text(req, page, &this.view())?
    };

    let marks = content_mark::ContentMarks {
        layer: req.layer,
        hand_signature: req.hand_signature.as_deref(),
        ocr_layer: req.ocr_layer.as_deref(),
    };
    let marked = if marks.is_empty() {
        None
    } else {
        Some(
            this.added_content_snapshot(req.page_index, marks)
                .map_err(marking_error)?,
        )
    };
    let content_num = this
        .alloc_number()
        .map_err(|_| AtError::ObjectNumbersExhausted)?;
    let font_num = this
        .alloc_number()
        .map_err(|_| AtError::ObjectNumbersExhausted)?;
    let content_id = ObjId::new(content_num, 0);
    let font_id = ObjId::new(font_num, 0);

    let content_len = prep.content_data.len();
    let span = this.stage_bytes(&prep.content_data);
    let content_stream = make_raw_stream(span, content_len);
    let page_before = this.value(prep.page_id).cloned();

    // An embedded face is five objects, not one: the content's two-byte
    // CIDs only address the right glyphs under the `/Type0` subset.
    let font_objects = match prep.embed.as_ref() {
        None => vec![(font_id, prep.font_dict.clone())],
        Some(plan) => {
            for _ in 0..4 {
                this.alloc_number()
                    .map_err(|_| AtError::ObjectNumbersExhausted)?;
            }
            crate::text_edit::addtext::embedded_font_objects(plan, font_id, |bytes| {
                this.stage_bytes(bytes)
            })?
        }
    };
    let mut objects = vec![ObjectWrite {
        id: content_id,
        before: None,
        after: Some(content_stream),
    }];
    // After the embed's four numbers, which must follow `font_id`.
    let contents = this
        .finish_overlay(&prep.append, content_id, &mut None, &mut objects)
        .map_err(|_| AtError::ObjectNumbersExhausted)?;
    let new_page = prep.build_page_dict(contents, font_id);
    objects.extend(font_objects.into_iter().map(|(id, obj)| ObjectWrite {
        id,
        before: None,
        after: Some(obj),
    }));
    objects.push(ObjectWrite {
        id: prep.page_id,
        before: page_before,
        after: Some(Object::Dict(new_page)),
    });
    this.commit(Command {
        kind: CommandKind::AddText,
        objects,
        removals: Vec::new(),
        trailer: None,
    });
    if let Some(snapshot) = &marked {
        this.mark_added_content(req.page_index, snapshot, marks)
            .map_err(marking_error)?;
    }

    let mut report = prep.report;
    report.content_object = content_num;
    report.font_object = font_num;
    Ok(report)
}

fn place_text(
    this: &mut EditSession,
    text: &str,
    template: &crate::text_edit::PageTemplate,
    position: crate::pageops::InsertPosition,
) -> Result<crate::text_edit::PlaceTextReport, crate::text_edit::PlaceTextError> {
    use crate::text_edit::{AddTextRequest, PlaceTextError, placetext};

    // Plan FIRST. Everything that can refuse refuses here, with nothing
    // created — a refusal after a partial write is not a refusal, and an
    // import is exactly the operation where a partial one is worst.
    let plan = placetext::plan(text, template)?;
    let page_count = plan.pages.len();

    let existing = this
        .pages()
        .map_err(|err| PlaceTextError::from(EditError::PageTree(err)))?
        .len();
    if existing == 0 {
        return Err(PlaceTextError::NoPageToInsertBeside);
    }
    // BEFORE the insert: `InsertPosition::slot` is defined against the
    // pre-insert document, and `insert_pages` does not return the new ids.
    let first = position.slot(existing);

    let scaffold = placetext::blank_document(template.media_box, page_count)?;
    let source_pages: Vec<usize> = (0..page_count).collect();
    {
        let view = DocumentView::new(&scaffold, scaffold.bytes(), scaffold.version());
        this.page_ops_mut()
            .insert_pages(&view, &source_pages, position)?;
    }
    // The insert is command #1 of the group. Counted here, incremented per
    // successful `add_text`, and handed to `coalesce_last` — which counts
    // commands THIS session just pushed and cannot check a miscount, so the
    // number has to come from the loop that made them, never from
    // `page_count`.
    let mut commands = 1usize;

    let column = plan.column;
    let mut report = plan.report;
    report.first_page_index = first;

    let mut extra: Vec<String> = Vec::new();
    let mut page_overflow_pt = 0.0_f64;
    for (k, page) in plan.pages.iter().enumerate() {
        if page.text.is_empty() {
            // A deliberately blank page: `add_text` would refuse it as
            // `NoWordsToWrap`, and the page is meant to be there.
            continue;
        }
        let req = AddTextRequest::new(first + k, (0.0, 0.0), page.text.clone())
            .with_font(template.face)
            .with_size(template.size)
            .with_color(template.color)
            .with_box(column.llx, column.lly, column.width(), column.height())
            .with_alignment(template.alignment)
            // The RESOLVED leading, never `None`. Passing `None` would make
            // the boxed path derive `1.2 x size` per page and disclose that
            // derivation N times; the derivation is one fact about the
            // import, disclosed once, by `plan`.
            .with_leading(Some(plan.leading));
        let page_report = this.text_mut().add_text(&req)?;
        commands += 1;
        report.box_overflow_lines += page_report.box_overflow_lines;
        page_overflow_pt += page_report.page_overflow_pt;
        // Deduplicated, and the per-page LAYOUT recap dropped.
        //
        // Two different noise problems, and only the first is obvious. The
        // face/tagging/resources lines are IDENTICAL on every page, so
        // printing "this run uses a bundled Standard-14 face" eleven times
        // teaches the reader to skip the block that also holds the line
        // that matters — `contains` handles those.
        //
        // The `"boxed add: …"` family is worse than repetitive: it is
        // per-page and therefore reads as CONTRADICTING the import's own
        // totals. A two-page import printed "wrapped to 33 line(s)" and
        // "wrapped to 24 line(s)" beside its own `lines_placed=81`, which
        // an operator has no way to reconcile (the per-page numbers omit
        // blank lines; the import's does not). Every member of that family
        // — the wrap recap, the estimated space, the overlong words, the
        // box and page overflow — is already reported document-level, with
        // correct totals, by `plan` and by the this-check below.
        //
        // The risk this takes, stated rather than hidden: a `"boxed
        // add: "` disclosure added to `addtext` LATER, describing
        // something this report does not cover, would be swallowed here.
        // The guard is `place_text_covers_everything_the_boxed_add_would_say`
        // in `tests/place_text.rs`, which drives the conditions that
        // produce each member of the family and asserts this report says
        // so itself.
        for d in page_report.disclosures {
            if d.starts_with("boxed add: ") {
                continue;
            }
            if !report.disclosures.contains(&d) && !extra.contains(&d) {
                extra.push(d);
            }
        }
    }

    report.coalesced = this.coalesce_last(commands, CommandKind::PlaceText { pages: page_count });
    report.undo_entries = if report.coalesced { 1 } else { commands };

    // The this-check, surfaced rather than trusted. The pagination exists
    // to make this impossible; if it ever fires, this module's line-fitting
    // arithmetic and the boxed placement's have diverged, and the operator
    // is the first to find out rather than the last.
    if report.box_overflow_lines > 0 || page_overflow_pt > 0.0 {
        extra.push(format!(
            "★ pdfcer's pagination and its text placement disagree: {} line(s) fell outside \
             the column they were paginated into ({page_overflow_pt:.2}pt past a page). Every \
             line is still EMITTED as real page content (R76), but the page count is wrong \
             for this input — please report it",
            report.box_overflow_lines
        ));
    }
    if !report.coalesced {
        extra.push(format!(
            "this import is {commands} undo entries, not one: it needed more commands than \
             the {MAX_UNDO_DEPTH}-deep undo history can group. Every page was still placed — \
             only the grouping failed, so undoing it takes {commands} steps"
        ));
    }
    report.disclosures.extend(extra);
    Ok(report)
}

/// The add-text error for a failure to mark the new text: a hand-signature
/// refusal as `HandSignature`, anything else as `Layer`.
fn marking_error(e: EditError) -> crate::text_edit::AddTextError {
    use crate::text_edit::AddTextError;
    if matches!(e, EditError::HandSignature(_)) {
        AddTextError::HandSignature(session_error(e))
    } else {
        AddTextError::Layer(session_error(e))
    }
}

/// `e` carried into a text-editing error, classified `NotFound` when it names
/// an unregistered layer and `Other` otherwise.
fn session_error(e: EditError) -> crate::text_edit::SessionError {
    use crate::text_edit::RefusalKind;
    let kind = if matches!(e, EditError::LayerNotFound { .. }) {
        RefusalKind::NotFound
    } else {
        RefusalKind::Other
    };
    crate::text_edit::SessionError::new(e, kind)
}

impl From<EditError> for crate::text_edit::PlaceTextError {
    fn from(e: EditError) -> Self {
        Self::Insert(session_error(e))
    }
}
