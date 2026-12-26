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

    /// Which specialised verb owns this annotation, if any — the routing
    /// decision, shared between the real call and the preview.
    ///
    /// `None` means the general path handles it.
    pub(super) fn delegated_route_for(
        &self,
        annot_id: ObjId,
        target: &pdfcer_annot::annot::Annotation,
    ) -> Option<AnnotationDeletionRoute> {
        if target.subtype == b"Redact"
            && pdfcer_redact::redaction_marks(&self.graph())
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

    /// Deprecated: use `session.forms().reset_preview(..)`.
    #[must_use]
    #[deprecated(
        since = "0.202.0",
        note = "use session.forms().reset_preview(..); forwarder: gui"
    )]
    pub fn reset_preview(&self, only: Option<&[String]>) -> Vec<ResetPreviewRow> {
        self.forms().reset_preview(only)
    }

    /// Deprecated: use `session.forms_mut().purge_password_values(..)`.
    #[deprecated(
        since = "0.202.0",
        note = "use session.forms_mut().purge_password_values(..); forwarder: gui"
    )]
    pub fn purge_password_values(&mut self) -> Result<PasswordPurgeOutcome, EditError> {
        self.forms_mut().purge_password_values()
    }

    /// Deprecated: use `session.forms_mut().regenerate_appearances(..)`.
    #[deprecated(
        since = "0.202.0",
        note = "use session.forms_mut().regenerate_appearances(..); forwarder: gui"
    )]
    pub fn regenerate_appearances(&mut self) -> Result<RegenOutcome, EditError> {
        self.forms_mut().regenerate_appearances()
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
    /// created appearance [`Stream`](pdfcer_model::object::Stream) keeps the span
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

    /// Deprecated: use `session.forms().adopt_preview(..)`.
    #[deprecated(
        since = "0.202.0",
        note = "use session.forms().adopt_preview(..); forwarder: gui"
    )]
    pub fn adopt_preview(
        &self,
        widget: ObjId,
        name: Option<&str>,
    ) -> Result<AdoptOutcome, EditError> {
        self.forms().adopt_preview(widget, name)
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

impl SessionSettings<'_> {
    /// The `/QuadPoints` corner order this session is authoring in.
    #[must_use]
    pub const fn quad_point_order(&self) -> QuadPointOrder {
        self.session.quad_point_order
    }
    /// Which reading of `/Tabs /W`'s second pass this session applies.
    #[must_use]
    pub const fn widget_tab_tail(&self) -> WidgetTabTail {
        self.session.widget_tab_tail
    }
    /// Which of `/DS` and `/DA` this session's rich-text appearances put
    /// first.
    #[must_use]
    pub const fn rich_style_precedence(&self) -> RichStylePrecedence {
        self.session.rich_style_precedence
    }
    /// The row/column grouping tolerance this session derives tab order
    /// with, in points.
    #[must_use]
    pub const fn tab_row_tolerance(&self) -> f64 {
        self.session.tab_row_tolerance
    }
}

impl SessionSettingsMut<'_> {
    /// Set the `/QuadPoints` corner order this session authors text markup in
    /// (§12.5.6.10, ambiguity `QP-A1`).
    ///
    /// # Why it exists
    ///
    /// `Settings::quad_point_order` must be read by something (R83,
    /// `tools/check-settings-consumed.py`): the session passes the operator's
    /// choice to `annot_author::build_appearance_with` rather than the
    /// default. A setting that does nothing breaks its promise silently.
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
        self.session.quad_point_order = order;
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
        self.session.widget_tab_tail = tail;
    }
    /// Choose whether `/DS` or `/DA` supplies the font, size and colour of
    /// a rich-text run that sets none itself, when drawing a rich-text
    /// field's appearance — spec ambiguity RT-A6, which ISO 32000-1 leaves
    /// open. A run's own style wins under either. See
    /// [`RichStylePrecedence`].
    pub const fn set_rich_style_precedence(&mut self, precedence: RichStylePrecedence) {
        self.session.rich_style_precedence = precedence;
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
            self.session.tab_row_tolerance =
                points.clamp(MIN_TAB_ROW_TOLERANCE, MAX_TAB_ROW_TOLERANCE);
        }
    }
}
