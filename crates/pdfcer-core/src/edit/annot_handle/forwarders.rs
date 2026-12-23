//! Deprecated `EditSession` forwarders for the annotation verbs.

use crate::annot_author::{FreeTextPreview, Quad};
use crate::edit::*;
use crate::emf_import::ImportedEmf;
use crate::page_tree::Rect;
#[cfg(feature = "svg-import")]
use crate::svg_import::ImportedSvg;
use crate::vector::MarkupSnapGeometry;

// Deprecated forwarders: counted by `tools/check-forwarders.py`, not by the
// type-size gate.
impl EditSession {
    /// Forwarder for [`Annotations::copy_annotations`](pdfcer_vector::verbs::annot_handle::Annotations::copy_annotations).
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations().copy_annotations`; forwarder: gui"
    )]
    pub fn copy_annotations(
        &self,
        page_index: usize,
        annotation_indices: &[usize],
    ) -> Result<crate::vector::ObjectClip, EditError> {
        self.annotations()
            .copy_annotations(page_index, annotation_indices)
    }

    /// Forwarder for [`AnnotationsMut::cut_annotations`](pdfcer_vector::verbs::annot_handle::AnnotationsMut::cut_annotations).
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().cut_annotations`; forwarder: gui"
    )]
    pub fn cut_annotations(
        &mut self,
        page_index: usize,
        annotation_indices: &[usize],
    ) -> Result<crate::vector::ObjectClip, EditError> {
        self.annotations_mut()
            .cut_annotations(page_index, annotation_indices)
    }

    /// Forwarder for [`AnnotationsMut::add_markup`](pdfcer_vector::verbs::annot_handle::AnnotationsMut::add_markup).
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().add_markup`; forwarder: gui"
    )]
    pub fn add_markup(&mut self, page_index: usize, spec: &MarkupSpec) -> Result<ObjId, EditError> {
        self.annotations_mut().add_markup(page_index, spec)
    }

    /// Forwarder for [`AnnotationsMut::add_markup_with`](pdfcer_vector::verbs::annot_handle::AnnotationsMut::add_markup_with).
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().add_markup_with`; forwarder: gui"
    )]
    pub fn add_markup_with(
        &mut self,
        page_index: usize,
        spec: &MarkupSpec,
        options: &MarkupOptions,
    ) -> Result<ObjId, EditError> {
        self.annotations_mut()
            .add_markup_with(page_index, spec, options)
    }

    /// Forwarder for [`AnnotationsMut::add_markup_as_content`](pdfcer_vector::verbs::annot_handle::AnnotationsMut::add_markup_as_content).
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().add_markup_as_content`; forwarder: gui"
    )]
    pub fn add_markup_as_content(
        &mut self,
        page_index: usize,
        spec: &MarkupSpec,
        options: &MarkupOptions,
    ) -> Result<MarkupContentOutcome, EditError> {
        self.annotations_mut()
            .add_markup_as_content(page_index, spec, options)
    }

    /// Forwarder for [`AnnotationsMut::add_file_attachment_annotation`](pdfcer_vector::verbs::annot_handle::AnnotationsMut::add_file_attachment_annotation).
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().add_file_attachment_annotation`; forwarder: gui"
    )]
    pub fn add_file_attachment_annotation(
        &mut self,
        page_index: usize,
        spec: &FileAttachmentSpec,
        options: &MarkupOptions,
    ) -> Result<ObjId, EditError> {
        self.annotations_mut()
            .add_file_attachment_annotation(page_index, spec, options)
    }

    /// Forwarder for [`AnnotationsMut::add_sound_annotation`](pdfcer_vector::verbs::annot_handle::AnnotationsMut::add_sound_annotation).
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().add_sound_annotation`; forwarder: gui"
    )]
    pub fn add_sound_annotation(
        &mut self,
        page_index: usize,
        spec: &SoundSpec,
        options: &MarkupOptions,
    ) -> Result<ObjId, EditError> {
        self.annotations_mut()
            .add_sound_annotation(page_index, spec, options)
    }

    /// Forwarder for [`AnnotationsMut::add_screen_annotation`](pdfcer_vector::verbs::annot_handle::AnnotationsMut::add_screen_annotation).
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().add_screen_annotation`; forwarder: gui"
    )]
    pub fn add_screen_annotation(
        &mut self,
        page_index: usize,
        spec: &ScreenSpec,
        options: &MarkupOptions,
    ) -> Result<ObjId, EditError> {
        self.annotations_mut()
            .add_screen_annotation(page_index, spec, options)
    }

    /// Forwarder for [`AnnotationsMut::add_caret_annotation`](pdfcer_vector::verbs::annot_handle::AnnotationsMut::add_caret_annotation).
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().add_caret_annotation`; forwarder: gui"
    )]
    pub fn add_caret_annotation(
        &mut self,
        page_index: usize,
        spec: &CaretSpec,
        options: &MarkupOptions,
    ) -> Result<ObjId, EditError> {
        self.annotations_mut()
            .add_caret_annotation(page_index, spec, options)
    }

    /// Forwarder for [`AnnotationsMut::rotate_annotation`](pdfcer_vector::verbs::annot_handle::AnnotationsMut::rotate_annotation).
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().rotate_annotation`; forwarder: gui"
    )]
    pub fn rotate_annotation(
        &mut self,
        annot_id: ObjId,
        anchor: (f64, f64),
        degrees: f64,
    ) -> Result<AnnotationRotate, EditError> {
        self.annotations_mut()
            .rotate_annotation(annot_id, anchor, degrees)
    }

    /// Forwarder for [`AnnotationsMut::set_annotation_rotation`](pdfcer_vector::verbs::annot_handle::AnnotationsMut::set_annotation_rotation).
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().set_annotation_rotation`; forwarder: gui"
    )]
    pub fn set_annotation_rotation(
        &mut self,
        annot_id: ObjId,
        anchor: (f64, f64),
        degrees: f64,
    ) -> Result<AnnotationRotate, EditError> {
        self.annotations_mut()
            .set_annotation_rotation(annot_id, anchor, degrees)
    }

    /// Forwarder for [`AnnotationsMut::resize_annotation`](pdfcer_vector::verbs::annot_handle::AnnotationsMut::resize_annotation).
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().resize_annotation`; forwarder: gui"
    )]
    pub fn resize_annotation(
        &mut self,
        annot_id: ObjId,
        anchor: (f64, f64),
        sx: f64,
        sy: f64,
        opts: &ResizeOptions,
    ) -> Result<AnnotationResize, EditError> {
        self.annotations_mut()
            .resize_annotation(annot_id, anchor, sx, sy, opts)
    }

    /// Forwarder for [`AnnotationsMut::reorder_annotations`](pdfcer_vector::verbs::annot_handle::AnnotationsMut::reorder_annotations).
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().reorder_annotations`; forwarder: gui"
    )]
    pub fn reorder_annotations(
        &mut self,
        page_index: usize,
        new_order: &[ObjId],
    ) -> Result<AnnotsReorder, EditError> {
        self.annotations_mut()
            .reorder_annotations(page_index, new_order)
    }

    /// Forwarder for [`AnnotationsMut::move_annotation`](pdfcer_vector::verbs::annot_handle::AnnotationsMut::move_annotation).
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().move_annotation`; forwarder: gui"
    )]
    pub fn move_annotation(
        &mut self,
        annot_id: ObjId,
        dx: f64,
        dy: f64,
    ) -> Result<AnnotationMove, EditError> {
        self.annotations_mut().move_annotation(annot_id, dx, dy)
    }

    /// Forwarder for [`AnnotationsMut::delete_annotation`](pdfcer_vector::verbs::annot_handle::AnnotationsMut::delete_annotation).
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().delete_annotation`; forwarder: gui"
    )]
    pub fn delete_annotation(&mut self, annot_id: ObjId) -> Result<AnnotationDeletion, EditError> {
        self.annotations_mut().delete_annotation(annot_id)
    }

    /// Forwarder for [`AnnotationsMut::set_markup_note`](pdfcer_vector::verbs::annot_handle::AnnotationsMut::set_markup_note).
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().set_markup_note`; forwarder: gui"
    )]
    pub fn set_markup_note(
        &mut self,
        annot_id: ObjId,
        note: &MarkupNote,
    ) -> Result<MarkupNoteChange, EditError> {
        self.annotations_mut().set_markup_note(annot_id, note)
    }

    /// Forwarder for [`AnnotationsMut::clear_markup_note`](pdfcer_vector::verbs::annot_handle::AnnotationsMut::clear_markup_note).
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().clear_markup_note`; forwarder: gui"
    )]
    pub fn clear_markup_note(&mut self, annot_id: ObjId) -> Result<MarkupNoteChange, EditError> {
        self.annotations_mut().clear_markup_note(annot_id)
    }

    /// Forwarder for [`AnnotationsMut::add_review_state`](pdfcer_vector::verbs::annot_handle::AnnotationsMut::add_review_state).
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().add_review_state`; forwarder: gui"
    )]
    pub fn add_review_state(
        &mut self,
        target_id: ObjId,
        state: ReviewState,
        author: &str,
        modified: Option<&str>,
    ) -> Result<ReviewStateAdded, EditError> {
        self.annotations_mut()
            .add_review_state(target_id, state, author, modified)
    }

    /// Forwarder for [`AnnotationsMut::add_reply`](pdfcer_vector::verbs::annot_handle::AnnotationsMut::add_reply).
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().add_reply`; forwarder: gui"
    )]
    pub fn add_reply(
        &mut self,
        parent_id: ObjId,
        note: &MarkupNote,
    ) -> Result<ReplyAdded, EditError> {
        self.annotations_mut().add_reply(parent_id, note)
    }

    /// Forwarder for [`AnnotationsMut::set_text_annot_style`](pdfcer_vector::verbs::annot_handle::AnnotationsMut::set_text_annot_style).
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().set_text_annot_style`; forwarder: gui"
    )]
    pub fn set_text_annot_style(
        &mut self,
        annot_id: ObjId,
        style: &TextAnnotStyle,
    ) -> Result<TextAnnotStyleChange, EditError> {
        self.annotations_mut().set_text_annot_style(annot_id, style)
    }

    /// Forwarder for [`AnnotationsMut::set_stamp_label`](pdfcer_vector::verbs::annot_handle::AnnotationsMut::set_stamp_label).
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().set_stamp_label`; forwarder: gui"
    )]
    pub fn set_stamp_label(
        &mut self,
        annot_id: ObjId,
        label: &str,
    ) -> Result<TextAnnotStyleChange, EditError> {
        self.annotations_mut().set_stamp_label(annot_id, label)
    }

    /// Forwarder for [`AnnotationsMut::set_annotation_flags`](pdfcer_vector::verbs::annot_handle::AnnotationsMut::set_annotation_flags).
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().set_annotation_flags`; forwarder: gui"
    )]
    pub fn set_annotation_flags(
        &mut self,
        annot_id: ObjId,
        flags: crate::annot::AnnotFlags,
    ) -> Result<AnnotationFlagsChange, EditError> {
        self.annotations_mut().set_annotation_flags(annot_id, flags)
    }

    /// Forwarder for [`AnnotationsMut::set_annotation_open`](pdfcer_vector::verbs::annot_handle::AnnotationsMut::set_annotation_open).
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().set_annotation_open`; forwarder: gui"
    )]
    pub fn set_annotation_open(
        &mut self,
        annot_id: ObjId,
        open: bool,
    ) -> Result<AnnotationOpenChange, EditError> {
        self.annotations_mut().set_annotation_open(annot_id, open)
    }

    /// Forwarder for [`AnnotationsMut::set_markup_style`](pdfcer_vector::verbs::annot_handle::AnnotationsMut::set_markup_style).
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().set_markup_style`; forwarder: gui"
    )]
    pub fn set_markup_style(
        &mut self,
        annot_id: ObjId,
        style: &MarkupStyle,
    ) -> Result<MarkupStyleChange, EditError> {
        self.annotations_mut().set_markup_style(annot_id, style)
    }

    /// Forwarder for [`Annotations::stamp_label_parameters`](pdfcer_vector::verbs::annot_handle::Annotations::stamp_label_parameters).
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations().stamp_label_parameters`; forwarder: gui"
    )]
    pub fn stamp_label_parameters(
        &self,
        annot_id: ObjId,
    ) -> Result<Option<StampLabelParameters>, EditError> {
        self.annotations().stamp_label_parameters(annot_id)
    }

    /// Forwarder for [`Annotations::annotation_deletion_preview`](pdfcer_vector::verbs::annot_handle::Annotations::annotation_deletion_preview).
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations().annotation_deletion_preview`; forwarder: gui"
    )]
    pub fn annotation_deletion_preview(
        &self,
        annot_id: ObjId,
    ) -> Result<AnnotationDeletion, EditError> {
        self.annotations().annotation_deletion_preview(annot_id)
    }

    /// Forwarder for [`Annotations::annotation_deletion_refusal`](pdfcer_vector::verbs::annot_handle::Annotations::annotation_deletion_refusal).
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations().annotation_deletion_refusal`; forwarder: gui"
    )]
    pub fn annotation_deletion_refusal(&self) -> Option<EditError> {
        self.annotations().annotation_deletion_refusal()
    }

    /// Forwarder for [`AnnotationsMut::add_text_annotation`](pdfcer_vector::verbs::annot_handle::AnnotationsMut::add_text_annotation).
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().add_text_annotation`; forwarder: gui"
    )]
    pub fn add_text_annotation(
        &mut self,
        page_index: usize,
        spec: &TextAnnotSpec,
    ) -> Result<ObjId, EditError> {
        self.annotations_mut().add_text_annotation(page_index, spec)
    }

    /// Forwarder for [`AnnotationsMut::add_text_annotation_with`](pdfcer_vector::verbs::annot_handle::AnnotationsMut::add_text_annotation_with).
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().add_text_annotation_with`; forwarder: gui"
    )]
    pub fn add_text_annotation_with(
        &mut self,
        page_index: usize,
        spec: &TextAnnotSpec,
        options: &MarkupOptions,
    ) -> Result<ObjId, EditError> {
        self.annotations_mut()
            .add_text_annotation_with(page_index, spec, options)
    }

    /// Forwarder for [`AnnotationsMut::add_text_annotation_reporting`](pdfcer_vector::verbs::annot_handle::AnnotationsMut::add_text_annotation_reporting).
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().add_text_annotation_reporting`; forwarder: gui"
    )]
    pub fn add_text_annotation_reporting(
        &mut self,
        page_index: usize,
        spec: &TextAnnotSpec,
        options: &MarkupOptions,
    ) -> Result<TextAnnotOutcome, EditError> {
        self.annotations_mut()
            .add_text_annotation_reporting(page_index, spec, options)
    }

    /// Forwarder for [`AnnotationsMut::flatten_annotations`](pdfcer_vector::verbs::annot_handle::AnnotationsMut::flatten_annotations).
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().flatten_annotations`; forwarder: gui"
    )]
    pub fn flatten_annotations(
        &mut self,
        page_index: usize,
        ids: Option<&[ObjId]>,
    ) -> Result<AnnotFlattenOutcome, EditError> {
        self.annotations_mut().flatten_annotations(page_index, ids)
    }

    /// Forwarder for [`Annotations::annotation_flatten_refusals`](pdfcer_vector::verbs::annot_handle::Annotations::annotation_flatten_refusals).
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations().annotation_flatten_refusals`; forwarder: gui"
    )]
    pub fn annotation_flatten_refusals(
        &self,
        page_index: usize,
    ) -> Result<Vec<AnnotFlattenRefusal>, EditError> {
        self.annotations().annotation_flatten_refusals(page_index)
    }

    /// Forwarder for [`AnnotationsMut::set_annotation_layer`](pdfcer_vector::verbs::annot_handle::AnnotationsMut::set_annotation_layer).
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().set_annotation_layer`; forwarder: gui"
    )]
    pub fn set_annotation_layer(
        &mut self,
        annot_id: ObjId,
        layer: Option<ObjId>,
    ) -> Result<AnnotationLayerChange, EditError> {
        self.annotations_mut().set_annotation_layer(annot_id, layer)
    }

    /// Forwarder for [`AnnotationsMut::group_annotations`].
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().group_annotations`; forwarder: gui"
    )]
    pub fn group_annotations(
        &mut self,
        primary: ObjId,
        members: &[ObjId],
    ) -> Result<AnnotationGroupChange, EditError> {
        self.annotations_mut().group_annotations(primary, members)
    }

    /// Forwarder for [`AnnotationsMut::merge_annotation_groups`].
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().merge_annotation_groups`; forwarder: gui"
    )]
    pub fn merge_annotation_groups(
        &mut self,
        primary: ObjId,
        others: &[ObjId],
        nesting: GroupNesting,
    ) -> Result<AnnotationGroupChange, EditError> {
        self.annotations_mut()
            .merge_annotation_groups(primary, others, nesting)
    }

    /// Forwarder for [`AnnotationsMut::ungroup_annotations`].
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().ungroup_annotations`; forwarder: gui"
    )]
    pub fn ungroup_annotations(
        &mut self,
        annotation: ObjId,
    ) -> Result<AnnotationGroupChange, EditError> {
        self.annotations_mut().ungroup_annotations(annotation)
    }

    /// Forwarder for [`AnnotationsMut::set_annot_opacity`].
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().set_annot_opacity`; forwarder: gui"
    )]
    pub fn set_annot_opacity(
        &mut self,
        annot_id: ObjId,
        opacity: StyleEdit<f64>,
    ) -> Result<AnnotOpacityChange, EditError> {
        self.annotations_mut().set_annot_opacity(annot_id, opacity)
    }

    /// Forwarder for [`AnnotationsMut::set_marker_style`].
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().set_marker_style`; forwarder: gui"
    )]
    pub fn set_marker_style(
        &mut self,
        annot_id: ObjId,
        style: &MarkerStyle,
    ) -> Result<MarkerStyleChange, EditError> {
        self.annotations_mut().set_marker_style(annot_id, style)
    }

    /// Forwarder for [`Annotations::marker_color`].
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations().marker_color`; forwarder: gui"
    )]
    pub fn marker_color(&self, annot_id: ObjId) -> Result<MarkerColor, EditError> {
        self.annotations().marker_color(annot_id)
    }

    /// Forwarder for [`AnnotationsMut::move_annotations_each`].
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().move_annotations_each`; forwarder: gui"
    )]
    pub fn move_annotations_each(
        &mut self,
        moves: &[(ObjId, f64, f64)],
    ) -> Result<Vec<AnnotationBatchMove>, EditError> {
        self.annotations_mut().move_annotations_each(moves)
    }

    /// Forwarder for [`AnnotationsMut::delete_annotations`].
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().delete_annotations`; forwarder: gui"
    )]
    pub fn delete_annotations(
        &mut self,
        ids: &[ObjId],
    ) -> Result<Vec<AnnotationDeletion>, EditError> {
        self.annotations_mut().delete_annotations(ids)
    }

    /// Forwarder for [`AnnotationsMut::resize_annotations`].
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().resize_annotations`; forwarder: gui"
    )]
    pub fn resize_annotations(
        &mut self,
        targets: &[(ObjId, ResizeOptions)],
        anchor: (f64, f64),
        sx: f64,
        sy: f64,
    ) -> Result<AnnotationBatchOutcome<AnnotationResize>, EditError> {
        self.annotations_mut()
            .resize_annotations(targets, anchor, sx, sy)
    }

    /// Forwarder for [`AnnotationsMut::rotate_annotations`].
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().rotate_annotations`; forwarder: gui"
    )]
    pub fn rotate_annotations(
        &mut self,
        ids: &[ObjId],
        pivot: (f64, f64),
        degrees: f64,
    ) -> Result<AnnotationBatchOutcome<AnnotationRotate>, EditError> {
        self.annotations_mut()
            .rotate_annotations(ids, pivot, degrees)
    }

    /// Forwarder for [`AnnotationsMut::resize_annotations_preview`].
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().resize_annotations_preview`; forwarder: gui"
    )]
    pub fn resize_annotations_preview(
        &mut self,
        targets: &[(ObjId, ResizeOptions)],
        anchor: (f64, f64),
        sx: f64,
        sy: f64,
    ) -> Result<AnnotationBatchOutcome<AnnotationResize>, EditError> {
        self.annotations_mut()
            .resize_annotations_preview(targets, anchor, sx, sy)
    }

    /// Forwarder for [`AnnotationsMut::rotate_annotations_preview`].
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().rotate_annotations_preview`; forwarder: gui"
    )]
    pub fn rotate_annotations_preview(
        &mut self,
        ids: &[ObjId],
        pivot: (f64, f64),
        degrees: f64,
    ) -> Result<AnnotationBatchOutcome<AnnotationRotate>, EditError> {
        self.annotations_mut()
            .rotate_annotations_preview(ids, pivot, degrees)
    }

    /// Forwarder for [`AnnotationsMut::add_emf_stamp`].
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().add_emf_stamp`; forwarder: gui"
    )]
    pub fn add_emf_stamp(
        &mut self,
        page_index: usize,
        rect: Rect,
        emf: &ImportedEmf,
        options: &MarkupOptions,
    ) -> Result<PlacedEmf, EditError> {
        self.annotations_mut()
            .add_emf_stamp(page_index, rect, emf, options)
    }

    /// Forwarder for [`Annotations::free_text_note_preview`].
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations().free_text_note_preview`; forwarder: gui"
    )]
    pub fn free_text_note_preview(
        &self,
        annot_id: ObjId,
        new_text: &str,
    ) -> Result<Option<FreeTextPreview>, EditError> {
        self.annotations()
            .free_text_note_preview(annot_id, new_text)
    }

    /// Forwarder for [`AnnotationsMut::add_image_stamp`].
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().add_image_stamp`; forwarder: gui"
    )]
    pub fn add_image_stamp(
        &mut self,
        page_index: usize,
        rect: Rect,
        image: &ImportedImage,
        options: &MarkupOptions,
    ) -> Result<ObjId, EditError> {
        self.annotations_mut()
            .add_image_stamp(page_index, rect, image, options)
    }

    /// Forwarder for [`AnnotationsMut::respan_text_markup`].
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().respan_text_markup`; forwarder: gui"
    )]
    pub fn respan_text_markup(
        &mut self,
        annot_id: ObjId,
        quads: &[Quad],
        modified: Option<&str>,
    ) -> Result<TextMarkupRespan, EditError> {
        self.annotations_mut()
            .respan_text_markup(annot_id, quads, modified)
    }

    /// Forwarder for [`Annotations::markup_snap_geometry`].
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations().markup_snap_geometry`; forwarder: gui"
    )]
    pub fn markup_snap_geometry(
        &self,
        page_index: usize,
        hidden_layers: &BTreeSet<ObjId>,
    ) -> Result<Vec<MarkupSnapGeometry>, EditError> {
        self.annotations()
            .markup_snap_geometry(page_index, hidden_layers)
    }

    /// Forwarder for [`AnnotationsMut::add_svg_stamp`].
    #[cfg(feature = "svg-import")]
    #[deprecated(
        since = "0.194.0",
        note = "use `annotations_mut().add_svg_stamp`; forwarder: gui"
    )]
    pub fn add_svg_stamp(
        &mut self,
        page_index: usize,
        rect: Rect,
        svg: &ImportedSvg,
        options: &MarkupOptions,
    ) -> Result<PlacedSvg, EditError> {
        self.annotations_mut()
            .add_svg_stamp(page_index, rect, svg, options)
    }
}
