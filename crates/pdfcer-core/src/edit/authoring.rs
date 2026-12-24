//! Authoring helpers, number allocation, staging and the remaining small verbs.

use super::*;

impl EditSession {
    /// The object a referrer writes to name the destination `name`, or
    /// [`EditError::NamedDestinationNotFound`] when nothing defines it.
    pub(super) fn named_destination_reference(&self, name: &[u8]) -> Result<Object, EditError> {
        crate::pageops::references::DestinationResolver::new(&self.view())
            .reference_to(name)
            .ok_or_else(|| EditError::NamedDestinationNotFound {
                name: String::from_utf8_lossy(name).into_owned(),
            })
    }

    /// Set the `/QuadPoints` corner order this session authors text markup in
    /// (§12.5.6.10, ambiguity `QP-A1`).
    ///
    /// # Why this exists at all — a setting that did nothing
    ///
    /// `Settings::quad_point_order` has been parsed, defaulted, validated and
    /// written to the generated settings file since it was introduced, and
    /// **read by nothing**: `annot_author::build_appearance` called
    /// `build_appearance_with(spec, QuadPointOrder::default())` and no caller
    /// ever passed the operator's choice. An operator who switched to
    /// `counterclockwise` saw no effect anywhere — the exact failure R83 names,
    /// and `tools/check-settings-consumed.py` had been reporting it red.
    ///
    /// **A setting is a promise.** Storing one that does nothing breaks it
    /// silently, which is worse than not offering the choice.
    ///
    /// # What it changes, and what it deliberately does not
    ///
    /// Only the `/QuadPoints` ARRAY in the annotation dictionary. The baked
    /// `/AP` content stream is byte-identical under both orders — the quads
    /// are drawn from the same four corners either way — so switching this
    /// cannot change how the markup looks in a reader that honours the
    /// appearance. It changes what a consumer that **re-derives geometry from
    /// `/QuadPoints`** sees, which is precisely the population the ambiguity is
    /// about.
    ///
    /// The two orders differ only in the last two corners: reading order ends
    /// `LL, LR`, the counterclockwise walk §12.5.6.10 describes ends `LR, LL`.
    /// Getting it wrong draws a bow-tie, because swapping the bottom pair
    /// crosses the edges.
    ///
    /// # Existing annotations are NOT rewritten
    ///
    /// This governs what the session AUTHORS from now on. It does not sweep
    /// the document — a preference change is not an edit, and rewriting every
    /// markup annotation in a file because one moved is exactly the kind of
    /// unrequested normalisation `ARCHITECTURE.md` §5 forbids. A markup
    /// annotation restyled through [`annotations_mut().set_markup_style`](crate::edit::EditSession::annotations_mut) IS regenerated
    /// and picks up the current order at that point, which is correct: that
    /// call is already rewriting the keys authoring owns.
    pub const fn set_quad_point_order(&mut self, order: QuadPointOrder) {
        self.quad_point_order = order;
    }

    /// Choose which reading of `/Tabs /W`'s second pass
    /// [`page_ops().page_tab_sequence`](crate::edit::EditSession::page_ops) applies — spec ambiguity `TAB-A1`.
    ///
    /// ISO 32000-2 describes that pass twice and differently: Table 31 says
    /// the non-widget tail follows in `/Annots` order, §12.5.1 says it
    /// follows in row order. See [`WidgetTabTail`] for the measurement of
    /// the errata channels and why the default is Table 31's.
    ///
    /// **Setting this never suppresses the disclosure.** A `/W` page's
    /// [`TabSequence::notes`] names the contradiction and the reading
    /// applied whichever way this is set — the operator is choosing a
    /// reading, not choosing to stop being told there are two.
    pub const fn set_widget_tab_tail(&mut self, tail: WidgetTabTail) {
        self.widget_tab_tail = tail;
    }

    /// Which reading of `/Tabs /W`'s second pass this session applies.
    #[must_use]
    pub const fn widget_tab_tail(&self) -> WidgetTabTail {
        self.widget_tab_tail
    }

    /// Choose whether `/DS` or `/DA` supplies the font, size and colour of
    /// a rich-text run that sets none itself, when drawing a rich-text
    /// field's appearance — spec ambiguity RT-A6, which ISO 32000-1 leaves
    /// open. A run's own style wins under either. See
    /// [`RichStylePrecedence`].
    pub const fn set_rich_style_precedence(&mut self, precedence: RichStylePrecedence) {
        self.rich_style_precedence = precedence;
    }

    /// Which of `/DS` and `/DA` this session's rich-text appearances put
    /// first.
    #[must_use]
    pub const fn rich_style_precedence(&self) -> RichStylePrecedence {
        self.rich_style_precedence
    }

    /// Set how far apart two annotations' leading edges may be and still
    /// count as one row (or column) under `/Tabs /R` or `/C`, in points.
    ///
    /// Clamped to [`MIN_TAB_ROW_TOLERANCE`]..=[`MAX_TAB_ROW_TOLERANCE`]; a
    /// non-finite value leaves the current tolerance alone rather than
    /// poisoning every subsequent comparison with a `NaN` that makes no two
    /// annotations ever share a row.
    ///
    /// §12.5.1 states no tolerance at all, which is why this is adjustable
    /// rather than a constant: the number is pdfcer's, so an operator whose
    /// forms disagree with it needs somewhere to say so. Whatever it is set
    /// to is named in the [`TabSequence::notes`] of every row- or
    /// column-ordered page.
    pub const fn set_tab_row_tolerance(&mut self, points: f64) {
        if points.is_finite() {
            self.tab_row_tolerance = points.clamp(MIN_TAB_ROW_TOLERANCE, MAX_TAB_ROW_TOLERANCE);
        }
    }

    /// The row/column grouping tolerance this session derives tab order
    /// with, in points.
    #[must_use]
    pub const fn tab_row_tolerance(&self) -> f64 {
        self.tab_row_tolerance
    }

    /// The `/QuadPoints` corner order this session is authoring in.
    #[must_use]
    pub const fn quad_point_order(&self) -> QuadPointOrder {
        self.quad_point_order
    }

    /// A read view of the document **as the operator currently has it**:
    /// the base revision with every unsaved edit applied.
    ///
    /// This is what makes [`EditSession::pages`] correct after a
    /// structural edit. Pass 3.1's page list was produced by walking the
    /// base tree and patching each leaf's rotation, and its own doc
    /// comment recorded the expiry date on that shortcut: *"the moment an
    /// edit can add or remove a `Kids` entry, patching a base-derived
    /// list is not an approximation — it is wrong."* Pass 3.2 is that
    /// moment.
    #[must_use]
    pub const fn graph(&self) -> SessionGraph<'_> {
        SessionGraph { session: self }
    }

    // -- in-place page-text editing (Pass 14.3 §0.2) ------------------

    /// **Give this page its own private copy of a shared form XObject**, so a
    /// later edit to it changes this page and no other.
    ///
    /// # THIS IS THE "OPTION" HALF OF DECISION 076, AND IT WAS MISSING
    ///
    /// Decision 076 ruled that editing content inside a shared form XObject is
    /// **edit-in-place, disclosed** — a form may legally be invoked from more
    /// than one page and more than once from one page (§8.10.1 names CAD
    /// output as its own illustration), so an edit inside one necessarily
    /// changes every sheet that invokes it. pdfcer cannot prevent that
    /// structurally: there is exactly one stream object to write.
    ///
    /// `R206` says two defensible behaviours ship as **two options** with a
    /// chosen default. Decision 076 argued its own compliance on the premise
    /// that *"both are shipped"* — and that premise was **false**. This verb
    /// was filed on the same day and never built, so for a week the operator
    /// had the default and **no option at all**, which is the state `R206`
    /// exists to prevent. The claim is corrected at decision 076 itself; this
    /// is the correction.
    ///
    /// # What it does
    ///
    /// Clones the form stream to a new object and re-points **this page's**
    /// reference(s) at the copy. Every other invocation site keeps naming the
    /// original and is left byte-identical.
    ///
    /// Two things are privatised on the way, and skipping either would leak
    /// the change onto pages that did not ask for it:
    ///
    /// 1. **`/Resources`, if inherited** (§7.7.3.4). A page with no
    ///    `/Resources` of its own uses an ancestor's; re-pointing a name there
    ///    would re-point it for every page under that ancestor. The page's
    ///    **effective** resources are written onto the page dict, which is the
    ///    same inheritance-safe recipe [`text_mut().add_text`](crate::edit::EditSession::text_mut) and
    ///    [`Self::add_ocr_layer`] use.
    /// 2. **The `/XObject` subdictionary, if shared.** It is commonly an
    ///    indirect reference held by several pages. It is written back as a
    ///    **direct** dictionary on this page's own `/Resources`, so the
    ///    re-point lands on a dictionary nobody else reads.
    ///
    /// # Refusals, and why the nested one is not laziness
    ///
    /// - **[`EditError::FormNestedInAnotherForm`]** — the form is reached only
    ///   from *inside another form*, not from this page's own resources.
    ///   Re-binding there means editing the **parent** form, which may itself
    ///   be shared, so the operation's blast radius would depend on the
    ///   document's nesting structure. Decision 076's own decisive reason:
    ///   *"a default whose semantics silently depend on the document's nesting
    ///   structure is worse than one that always means the same thing."* The
    ///   same argument forbids doing it quietly here.
    /// - **[`EditError::FormNotOnPage`]** — nothing on this page names it.
    /// - The usual encryption / certification / `/Size`-suppression guards,
    ///   in the same order every structural verb uses.
    ///
    /// All refusals happen **before** anything is allocated or committed.
    ///
    /// # Granularity: one PAGE, not one invocation
    ///
    /// If this page invokes the form under several names, **all of them** are
    /// re-pointed at the one copy. The unit decision 076 speaks of is the
    /// page; splitting two invocations *on the same page* would need a
    /// per-invocation identity the object model does not carry, and would
    /// make "unshare" mean something different depending on how many times
    /// the page happened to draw it.
    ///
    /// # Errors
    ///
    /// [`EditError`] — see the refusals above, plus
    /// [`EditError::ObjectNumbersExhausted`].
    ///
    /// # Returns
    ///
    /// [`UnshareFormReport`], naming the copy and how many references moved,
    /// so a shell can say what happened rather than only that it worked.
    pub fn unshare_form(
        &mut self,
        page_index: usize,
        form: ObjId,
    ) -> Result<UnshareFormReport, EditError> {
        let (copy, references_moved) =
            pdfcer_vector::verbs::unshare::unshare_form(self, page_index, form)?;
        Ok(UnshareFormReport {
            original: form,
            copy,
            references_moved,
        })
    }

    /// Stage a file-attachment annotation through `pdfcer_attach`, with this session as the object graph.
    pub(super) fn add_file_attachment_annotation_inner(
        &mut self,
        page_index: usize,
        spec: &FileAttachmentSpec,
        options: &MarkupOptions,
    ) -> Result<ObjId, EditError> {
        Ok(pdfcer_attach::verbs::add_file_attachment_annotation(
            self,
            page_index,
            spec,
            &options.as_author_options(),
        )?)
    }

    /// The page's slots and annotation-array owner that an authored annotation attaches to.
    pub(super) fn annotation_author_target(
        &mut self,
        page_index: usize,
    ) -> Result<(Vec<page_tree::PageSlot>, ObjId), EditError> {
        Ok(pdfcer_annot::verbs::annotation_author_target(
            &self.core, page_index,
        )?)
    }

    /// Allocate and stage an icon-style annotation built by `annot_author`:
    /// its `/AP /N` stream, `/P`, `/F`, `/CA`, and `/Contents` + `/T` + `/M`
    /// from `options.note`. Returns the annotation's id, its dictionary (for
    /// the caller to extend and write) and the appearance stream's write.
    pub(super) fn stage_authored_icon(
        &mut self,
        authored: annot_author::AuthoredTextAnnot,
        page_id: ObjId,
        options: &MarkupOptions,
    ) -> Result<(ObjId, Dict, ObjectWrite), EditError> {
        let staged = pdfcer_forms::verbs::markup_author::stage_authored_icon(
            &mut self.core,
            authored,
            page_id,
            &options.as_author_options(),
        )?;
        Ok((staged.annot_id, staged.annot, staged.ap_write))
    }

    /// Author a **Replace Text** edit: a `/Caret` at `caret.rect` and a
    /// `/StrikeOut` over `struck`, grouped (§12.5.6.2, Table 170) so a reader
    /// shows, moves and deletes them as one comment. One undo entry.
    ///
    /// The standard says nothing about this pairing; the shape is what
    /// Acrobat writes, so Acrobat groups it back into one Replace Text
    /// comment:
    ///
    /// - the **caret is the group's primary** and carries `options.note`
    ///   (`/Contents` = the replacement text, `/T`, `/M`) and `/IT /Replace`;
    /// - the **strikeout is subordinate**: `/IRT` → the caret, `/RT /Group`,
    ///   `/IT /StrikeOutTextEdit`, and no note of its own (a group member's
    ///   `/Contents` and `/T` are ignored in favour of the primary's).
    ///
    /// Both use `caret.color` and `options.opacity`. `options.note` of
    /// `None` authors a replacement with no text. Page content is not
    /// changed.
    ///
    /// # Errors
    ///
    /// [`EditError::EmptyGeometry`] when `struck` is empty, then the guards
    /// of [`annotations_mut().add_file_attachment_annotation`](crate::edit::EditSession::annotations_mut).
    pub fn add_replace_text(
        &mut self,
        page_index: usize,
        caret: &CaretSpec,
        struck: &[annot_author::Quad],
        options: &MarkupOptions,
    ) -> Result<ReplaceTextAdded, EditError> {
        options.validate()?;
        validate_geometry(&review_markup::replace_text_strike_spec(caret, struck))?;
        self.on_layer_if(page_index, options.layer, |s| {
            Ok(review_markup::add_replace_text(
                s,
                page_index,
                caret,
                struck,
                &options.as_author_options(),
            )?)
        })
    }

    /// Measure a `/FreeText`'s `multiline`, which is **not in the file**.
    pub(super) fn measure_free_text_multiline(
        &self,
        on_disk: &Dict,
        spec: &annot_author::TextAnnotSpec,
    ) -> Option<bool> {
        markup_ap::measure_free_text_multiline(&self.core, on_disk, spec)
    }

    /// Re-bake a `/FreeText`'s `/AP` `/N` from the words now in its
    /// `/Contents`, when and only when the appearance on disk is one pdfcer
    /// would have drawn; the verb is
    /// `pdfcer_vector::verbs::markup_rebake::rebake_free_text_appearance`.
    pub(super) fn rebake_free_text_appearance(
        &mut self,
        annot_id: ObjId,
        before: &Dict,
        after: &Dict,
        new_text: &str,
    ) -> Option<RegeneratedMarkup> {
        markup_rebake::rebake_free_text_appearance(self, annot_id, before, after, new_text)
    }

    /// Find an annotation by object id, and hand back the whole document's
    /// annotations alongside it.
    ///
    /// One walk, two results, deliberately: the caller needs the target
    /// **and** every other annotation (a reply may be on a different page),
    /// and walking twice would let the two views disagree if anything
    /// mutated between them.
    ///
    /// # Errors
    ///
    /// [`EditError::AnnotationNotFound`] when no page's `/Annots` lists the
    /// id; [`EditError::PageTree`] when the page tree cannot be walked.
    pub(super) fn locate_annotation(
        &self,
        annot_id: ObjId,
    ) -> Result<(crate::annot::Annotation, Vec<crate::annot::Annotation>), EditError> {
        pdfcer_annot::verbs::locate_annotation(&self.core, annot_id).map_err(EditError::from)
    }

    /// Whether this annotation is a ce dimension (one pdfcer authored), as opposed to a pdf dimension.
    pub(super) fn is_ce_dimension(&self, annot_id: ObjId, current: &Dict) -> bool {
        markup_style::is_ce_dimension(&self.core, annot_id, current)
    }

    /// Which specialised verb owns this annotation, if any — the routing
    /// decision, shared between the real call and the preview.
    ///
    /// `None` means the general path handles it.
    pub(super) fn delegated_route_for(
        &self,
        annot_id: ObjId,
        target: &crate::annot::Annotation,
    ) -> Option<AnnotationDeletionRoute> {
        if target.subtype == b"Redact"
            && crate::redact::redaction_marks(&self.graph())
                .iter()
                .any(|m| m.annot_id == annot_id)
        {
            return Some(AnnotationDeletionRoute::RedactionMark);
        }
        if pdfcer_dimension::verbs::read_model(&self.core)
            .dimensions()
            .iter()
            .any(|d| d.annot == Some(annot_id))
        {
            return Some(AnnotationDeletionRoute::Dimension);
        }
        None
    }

    /// What `forms_mut().reset_form` would do, without doing any of it.
    ///
    /// # Why this is in the core rather than in each shell
    ///
    /// Because both shells need it and they were each deciding it for
    /// themselves. The CLI's dry run and the GUI's panel independently
    /// re-derived which fields are eligible and what each would become —
    /// two implementations of one rule, free to drift, with the drift
    /// showing only as "the CLI says it will clear five fields and the GUI
    /// says four". That is exactly the shape standing rule **R171** names:
    /// read the value off the one place that owns it, never restate it.
    ///
    /// The rule is owned here because `forms_mut().reset_form` enforces it, and
    /// a preview that disagreed with the act it previews would be worse than
    /// no preview at all.
    ///
    /// Rows are returned for **every** field in scope, including ineligible
    /// ones and ones already at their default. Filtering is the shell's
    /// business; a preview that silently dropped rows could not be used to
    /// explain why a field the operator expected to see is missing.
    #[must_use]
    pub fn reset_preview(&self, only: Option<&[String]>) -> Vec<ResetPreviewRow> {
        fv::reset_preview(&self.core, only)
    }

    /// Remove every stored Password-field value from the document
    /// (ISO 32000-1 §12.7.4.3 Table 228 bit 14: a reader "should never store
    /// the value of the text field in the PDF file").
    ///
    /// For each Password text field whose own dictionary holds a non-empty
    /// `/V`: removes `/V`, redraws every widget appearance empty, and removes
    /// the superseded appearance objects when nothing live references them
    /// (a full rewrite would otherwise keep them). Read-only fields are
    /// purged too and named. One undoable command; a document with nothing
    /// to purge commits nothing.
    ///
    /// This cleans the session only. An incremental save keeps every earlier
    /// revision (§7.5.6), and an ordinary full rewrite copies object streams
    /// verbatim with any stale copy inside them, so save with
    /// [`Self::to_full_bytes_decomposing_containers`] and re-check the bytes
    /// with [`crate::password_history::scan_stored_password_values`].
    ///
    /// # Errors
    ///
    /// The fill certification/encryption guards; an appearance failure as
    /// [`forms_mut().fill_text_field`](crate::edit::EditSession::forms_mut).
    pub fn purge_password_values(&mut self) -> Result<PasswordPurgeOutcome, EditError> {
        Ok(fv::password_purge::purge_password_values(self)?)
    }

    // -- Pass 7.1: export/import, regenerate, flatten -------------------

    /// Regenerate widget appearances that need it and clear
    /// `/NeedAppearances` on pdfcer's own output (Pass 7.1, R51).
    ///
    /// A save-side operation: for every text/choice field that either has no
    /// usable `/AP` or whose document sets `/NeedAppearances true`, the
    /// widget appearance is rebuilt from the field's current `/V` through the
    /// shared §12.7.3.3 generator, and the AcroForm's `/NeedAppearances` flag
    /// is **removed** — pdfcer never emits a stale "appearances need
    /// regenerating" assertion on a file it just regenerated (R51). Buttons
    /// are untouched (their appearances are pre-authored state selections,
    /// not generated). One undoable command.
    ///
    /// This is the one form operation that touches the `/AcroForm`
    /// dictionary (to clear the flag); the JS carriers it also holds (`/CO`,
    /// `/DR`, `/DA`) re-emit unchanged, and no `/JS` is stripped
    /// (decision 009).
    ///
    /// # Errors
    ///
    /// [`EditError::NoInteractiveForm`]; the shared fill guards;
    /// [`EditError::VariableText`].
    pub fn regenerate_appearances(&mut self) -> Result<RegenOutcome, EditError> {
        Ok(fv::regen::regenerate_appearances(self)?)
    }

    /// Allocate the next object number for a created object, advancing the
    /// cached counter so two creations in one session cannot collide.
    ///
    /// The counter is **not** rewound on undo — §7.5.4/§7.5.7 never reuse
    /// a number, so a skipped one is harmless, and rewinding would risk a
    /// collision with a redo. Matches [`EditSession::set_info_field`].
    pub(super) fn alloc_number(&mut self) -> Result<u32, EditError> {
        self.core
            .alloc_number()
            .ok_or(EditError::ObjectNumbersExhausted)
    }

    /// Append `content` to the session staging buffer (R45) and return its
    /// span in the combined `base.len() + local` coordinate system, so a
    /// created appearance [`Stream`](crate::object::Stream) keeps the span
    /// model rather than owning bytes.
    pub(super) fn stage_bytes(&mut self, content: &[u8]) -> ByteSpan {
        self.core.stage_bytes(content)
    }

    /// Append several annotation references to a page's `/Annots` in one
    /// command (the [`annots_writes`](EditSession::annots_writes)
    /// generalization Pass 6.2 needs: a sticky note plus its `/Popup`
    /// companion are two entries added together). Same three `/Annots`
    /// shapes and the same X7 copy-on-write handling.
    pub(super) fn annots_append(
        &mut self,
        page_id: ObjId,
        new_ids: &[ObjId],
        slots: &[PageSlot],
    ) -> Result<Vec<ObjectWrite>, EditError> {
        Ok(pdfcer_annot::verbs::annots_append(
            &mut self.core,
            page_id,
            new_ids,
            slots,
        )?)
    }

    /// [`pdfcer_pageops::verbs::import_value`] over this session.
    pub(super) fn import_value(
        &mut self,
        source: &DocumentView<'_>,
        value: &Object,
        mapping: &mut BTreeMap<ObjId, ObjId>,
        scratch: &mut BTreeMap<ObjId, Object>,
    ) -> Result<Object, EditError> {
        Ok(pdfcer_pageops::verbs::import_value(
            self, source, value, mapping, scratch,
        )?)
    }

    /// What `forms_mut().adopt_widget` **would** do, deciding nothing and writing
    /// nothing. `&self`.
    ///
    /// # Why this exists: a control whose applicability is only knowable by
    /// pressing it
    ///
    /// A merged field-widget adopts losslessly and recovers the field; a bare kid
    /// refuses, and naming it creates a new, empty, typeless field. Without this
    /// the two look alike until pressed.
    ///
    /// # What is worth knowing BEFORE the press rather than after
    ///
    /// Two of [`AdoptOutcome`]'s fields are not confirmations, they are
    /// inputs to the decision:
    ///
    /// - [`AdoptOutcome::name`] — for a widget with its own `/T`, this is a
    ///   name **the operator has never seen**. It is in the file, not on
    ///   screen. A row that reads *"Register as `Address`"* is a decision;
    ///   one that reads *"Register"* is a guess.
    /// - [`AdoptOutcome::field_type`] `== None` — the registration will
    ///   **succeed and the field still will not be fillable**, because `/FT`
    ///   is inheritable (§12.7.3.1) and a top-level field has no ancestor
    ///   left to inherit from. Reporting that afterwards tells an operator
    ///   their successful action did not achieve what they wanted.
    ///
    /// [`AdoptOutcome::acroform_created`] is genuinely after-the-fact — a
    /// consequence rather than a choice — and is returned only because the
    /// struct is shared.
    ///
    /// # It subsumes a refusal predicate
    ///
    /// The request offered a narrower `adopt_refusal(..) -> Option<EditError>`
    /// matching [`Self::fill_refusal`] and `rename_refusal`, and said a
    /// preview returning `Err` is that predicate with more in it. Correct, so
    /// only this shipped: `adopt_preview(w, n).err()` **is** the refusal
    /// predicate, and two entry points for one question is a cost paid
    /// forever.
    ///
    /// # Errors
    ///
    /// Exactly `forms_mut().adopt_widget`'s, evaluated identically — the two
    /// share one body ([`Self::adopt_plan`]) rather than agreeing by
    /// inspection, so a preview that says "this will work" and a call that
    /// then refuses is not a state this code can reach.
    ///
    /// # A CONSEQUENCE WORTH KNOWING BEFORE YOU PLACE A GUARD
    ///
    /// **Every refusal added to [`Self::adopt_plan`] becomes a BEFORE-THE-PRESS
    /// signal for free**, because this is that function with the writes
    /// dropped. That is not a happy accident; it is the point of sharing one
    /// body. But it means the *placement* of a guard inside this crate decides
    /// **which of a shell's surfaces has to explain it** — a refusal in the
    /// plan arrives in a hover before a click, and the same refusal outside it
    /// arrives in a status bar after one.
    ///
    /// Recorded because it crossed the boundary unnoticed, in both
    /// directions, on 2026-09-12. `Pass 298.0` put `reject_dotted_partial`
    /// inside `adopt_plan` for reasons entirely internal to this crate. The
    /// consuming shell's tab-order name box **had been greying on a dotted
    /// name since that day** — and neither side knew: their `G011` request
    /// stated that surface had no gate, and my reply agreed with them. They
    /// measured it afterwards and corrected us both.
    ///
    /// It also landed badly for them, which is the half that makes this worth
    /// a paragraph rather than a footnote: their hover had no wording for a
    /// refusal they did not know could arrive, so the rule was enforced
    /// correctly while the program told the operator it was confused. **No
    /// shell code changed and nobody decided it.**
    pub fn adopt_preview(
        &self,
        widget: ObjId,
        name: Option<&str>,
    ) -> Result<AdoptOutcome, EditError> {
        let dr_fonts = self.planned_dr_font_objects(&[])?;
        self.adopt_plan(widget, name, &dr_fonts)
            .map(|(outcome, _)| outcome)
    }

    /// The shared body of [`Self::adopt_widget`] and [`Self::adopt_preview`]
    /// — every guard, the resolved outcome, and the writes that would land.
    ///
    /// `&self` and side-effect-free. Splitting it out is what makes the
    /// preview honest: the alternative — a second implementation of the same
    /// guards — is two things that must agree and will eventually not, and
    /// the way it fails is a greyed-out control for an operation that would
    /// have worked, or a live one for an operation that refuses.
    pub(super) fn adopt_plan(
        &self,
        widget: ObjId,
        name: Option<&str>,
        dr_fonts: &DrFonts,
    ) -> Result<(AdoptOutcome, Vec<ObjectWrite>), EditError> {
        if crate::encryption_gate::forbids(&self.core.base, &[PermissionBit::ModifyContents]) {
            return Err(EditError::DocumentEncrypted);
        }
        self.check_certification()?;
        pdfcer_vector::verbs::adopt::adopt_plan(&self.core, widget, name, dr_fonts)
            .map_err(EditError::from)
    }

    /// The longest ce-dimension text override
    /// [`crate::edit::DimensionsMut::set_dimension_label`] accepts, in characters (`Pass 175.0`).
    ///
    /// # Where the number comes from
    ///
    /// It is a guard, not a drafting rule, and it is set where it stops being
    /// a guard and starts being a nuisance. The caption's estimated width is
    /// `chars x size x 0.5` (`dimension::author`'s `estimate_text_width`), so
    /// at the factory 9 pt text height 128 characters is roughly 576 pt — an
    /// annotation `/Rect` about eight inches wide, which is already past
    /// anything a dimension caption is for and still comfortably on a page.
    /// Twice that would put the `/Rect` off most page boxes, where readers
    /// clip differently and nothing reports it.
    ///
    /// A real caption is a number and a note (`2X <DIM> TYP`, `55 5/8 REF`).
    /// Nothing in that shape comes near this, which is the property a limit
    /// like this needs: it must be unreachable by correct use and reachable by
    /// a paste of the wrong buffer.
    pub const MAX_DIMENSION_LABEL: usize = pdfcer_dimension::verbs::MAX_DIMENSION_LABEL;

    /// Place a raster image on a page as an image XObject (§8.9.5).
    ///
    /// # What one call writes
    ///
    /// Three or four new objects and exactly one patch to the page
    /// dictionary, all as ONE undo entry ([`CommandKind::AddImage`]):
    ///
    /// 1. the **image XObject** — a stream whose dictionary is Table 89's
    ///    required set (`/Subtype /Image`, `/Width`, `/Height`,
    ///    `/ColorSpace`, `/BitsPerComponent`) plus `/Filter` and, where the
    ///    filter needs them, `/DecodeParms`;
    /// 2. optionally an **`/SMask`** image, when the source carried
    ///    transparency only a soft mask can express;
    /// 3. the **content stream** `q a b c d e f cm /Name Do Q`, appended to
    ///    the page's `/Contents` array (§7.8.2);
    /// 4. the **page dictionary**, with `/Contents` extended and
    ///    `/Resources` `/XObject` given the new name.
    ///
    /// # The one page-dictionary write, and why it is one
    ///
    /// `/Contents` and `/Resources` are two entries of the same object.
    /// Written as two [`ObjectWrite`]s they would not compose — each is
    /// built from the same pre-command state, so applying them in order
    /// **overwrites** rather than merges and the last one wins. That defect
    /// shipped once already, in `forms_mut().flatten_fields`, and produced
    /// silent visual data loss: the objects were all created, and the page
    /// referenced none of them. The rule it left behind — **at most one
    /// `ObjectWrite` per object id per command** — is why the mutation
    /// helpers used here take `&mut Dict`.
    ///
    /// # Round-trip discipline (R46, `ARCHITECTURE.md` §5)
    ///
    /// **Nothing existing is rewritten.** The page's original content
    /// streams are not re-serialized, not re-compressed, and not touched:
    /// a new stream is appended to `/Contents` and the page dictionary
    /// re-pointed. Under the default incremental save the output is the
    /// input plus an update section; under a full rewrite every untouched
    /// object is re-emitted byte-identical. This is deliberately more
    /// minimal-diff than splicing the `cm`/`Do` into the existing stream
    /// would be, and it is what keeps the content-identity gate unperturbed
    /// by a feature that adds page content.
    ///
    /// # Placement geometry (§8.9.4)
    ///
    /// An image XObject is defined on the **unit square**: *"the unit
    /// square of user space, bounded by user coordinates (0, 0) and (1, 1),
    /// corresponds to the boundary of the image in image space."* So the
    /// whole of placement is one `cm` matrix, and this method composes it
    /// from three factors, in this order applied to a point:
    ///
    /// ```text
    ///   unit square  --O-->  oriented square  --S-->  size  --T-->  position
    /// ```
    ///
    /// where `O` is the EXIF orientation
    /// ([`Orientation::unit_square_matrix`](crate::image_import::Orientation::unit_square_matrix)),
    /// `S` scales to the placed width and height, and `T` translates to the
    /// placed lower-left corner. In PDF's row-vector convention
    /// (§8.3 Table 57, `x' = a*x + c*y + e`) the composite `O × S × T` is:
    ///
    /// ```text
    ///   a = oa*w      b = ob*h      c = oc*w
    ///   d = od*h      e = oe*w + x  f = of*h + y
    /// ```
    ///
    /// For the ordinary case (`O` = identity) that collapses to
    /// `w 0 0 h x y cm` — exactly the form §8.9.4's own example uses.
    ///
    /// # Errors
    ///
    /// - [`EditError::ImageRectDegenerate`] — a rectangle with no area.
    /// - [`EditError::PageOutOfRange`] — no such page.
    /// - [`EditError::DocumentEncrypted`] — pdfcer does not author into an
    ///   encrypted document.
    /// - [`EditError::CertificationForbidsChange`] — a certified document.
    ///   Placing an image changes what the page renders, so this takes the
    ///   **strict** gate that page operations and flatten take, not the
    ///   permissive `/P >= 2` fill gate.
    /// - [`EditError::ObjectCreationWouldExposeHiddenObjects`],
    ///   [`EditError::ObjectNumbersExhausted`], [`EditError::PageTree`],
    ///   [`EditError::NotADictionary`].
    /// - [`EditError::LayerNotFound`] — [`NewImage::layer`] is not registered.
    /// - [`EditError::HandSignature`] — [`NewImage::hand_signature`] names no
    ///   field.
    pub fn add_image(&mut self, spec: &NewImage<'_>) -> Result<ImageAuthorOutcome, EditError> {
        pdfcer_import::verbs::image_add::add_image(self, spec)
    }

    /// Stage an [`ImportedImage`] as an image XObject, preceded by its
    /// `/SMask` image when it has one. Returns the image's id and the
    /// soft mask's.
    pub(super) fn stage_image_xobject(
        &mut self,
        img: &ImportedImage,
        objects: &mut Vec<ObjectWrite>,
    ) -> Result<(ObjId, Option<ObjId>), EditError> {
        Ok(pdfcer_forms::verbs::widget_icon::stage_image_xobject(
            &mut self.core,
            img,
            objects,
        )?)
    }
}
