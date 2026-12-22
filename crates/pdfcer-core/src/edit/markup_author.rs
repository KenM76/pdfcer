//! `EditSession`'s side of markup authoring: the host the verbs in
//! `pdfcer_forms::verbs::markup_author` run over, and the thin methods that
//! forward to them.

use pdfcer_forms::verbs::markup_author::{
    self as ma, FreeTextRebake, MarkupAuthorFault, MarkupAuthorHost, MarkupAuthorOptions,
};

use super::*;

impl MarkupOptions {
    /// The borrowed view the authoring verbs take.
    pub(super) fn as_author_options(&self) -> MarkupAuthorOptions<'_> {
        MarkupAuthorOptions {
            opacity: self.opacity,
            note: self.note.as_ref(),
            dash: self.dash.as_ref(),
            highlighter: self.highlighter,
        }
    }
}

impl MarkupAuthorHost for EditSession {
    fn quad_point_order(&self) -> QuadPointOrder {
        self.quad_point_order
    }

    fn is_ce_dimension(&self, annot_id: ObjId, dict: &Dict) -> bool {
        markup_style::is_ce_dimension(&self.core, annot_id, dict)
    }

    fn belongs_to_dimension_verb(
        &self,
        annot_id: ObjId,
        target: &crate::annot::Annotation,
    ) -> bool {
        matches!(
            self.delegated_route_for(annot_id, target),
            Some(AnnotationDeletionRoute::Dimension)
        )
    }

    fn rebake_free_text(
        &mut self,
        annot_id: ObjId,
        before: &Dict,
        after: &Dict,
        new_text: &str,
    ) -> Option<FreeTextRebake> {
        let regen = self.rebake_free_text_appearance(annot_id, before, after, new_text)?;
        Some(FreeTextRebake {
            updated: regen.updated,
            ap_id: regen.ap_id,
            ap_stream: regen.ap_stream,
        })
    }
}

impl EditSession {
    /// Author one geometric markup on `page_index`; the verb is
    /// `pdfcer_forms::verbs::markup_author::add_markup`.
    pub(super) fn add_markup_inner(
        &mut self,
        page_index: usize,
        spec: &MarkupSpec,
        options: &MarkupOptions,
    ) -> Result<ObjId, EditError> {
        ma::add_markup(self, page_index, spec, &options.as_author_options())
            .map_err(EditError::from)
    }

    /// Author a `/Text`, `/FreeText` or `/Stamp` annotation, optionally as a reply
    /// with extra keys; the verb is
    /// `pdfcer_forms::verbs::markup_author::add_text_annotation`.
    pub(super) fn add_text_annotation_inner(
        &mut self,
        page_index: usize,
        spec: &TextAnnotSpec,
        options: &MarkupOptions,
        reply_to: Option<ObjId>,
        extra: &[(Name, Object)],
    ) -> Result<TextAnnotOutcome, EditError> {
        ma::add_text_annotation(
            self,
            page_index,
            spec,
            &options.as_author_options(),
            reply_to,
            extra,
        )
        .map_err(EditError::from)
    }

    /// Add a reply to `parent_id` carrying `extra` keys; the verb is
    /// `pdfcer_forms::verbs::markup_author::add_reply_with`.
    pub(super) fn add_reply_with(
        &mut self,
        parent_id: ObjId,
        note: &MarkupNote,
        extra: &[(Name, Object)],
    ) -> Result<ReplyAdded, EditError> {
        ma::add_reply_with(self, parent_id, note, extra).map_err(EditError::from)
    }

    /// Write or clear the note on an existing annotation; the verb is
    /// `pdfcer_forms::verbs::markup_author::write_markup_note`.
    pub(super) fn write_markup_note(
        &mut self,
        annot_id: ObjId,
        note: Option<&MarkupNote>,
    ) -> Result<MarkupNoteChange, EditError> {
        ma::write_markup_note(self, annot_id, note).map_err(EditError::from)
    }
}

/// [`ma::validate_geometry`] in `EditError` terms.
pub(super) fn validate_geometry(spec: &MarkupSpec) -> Result<(), EditError> {
    ma::validate_geometry(spec).map_err(|e: MarkupAuthorFault| EditError::from(e))
}
