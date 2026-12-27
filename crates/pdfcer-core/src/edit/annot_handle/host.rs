//! `EditSession` as the host of the annotation handle: the hooks that need
//! session internals the handle's crate cannot see.

use crate::edit::*;
use pdfcer_vector::verbs::annot_handle::AnnotHost;

impl AnnotHost for EditSession {
    type Error = EditError;

    fn on_layer_if<T>(
        &mut self,
        page_index: usize,
        layer: Option<ObjId>,
        add: impl FnOnce(&mut Self) -> Result<T, EditError>,
    ) -> Result<T, EditError> {
        crate::edit::content_mark::on_layer_if(self, page_index, layer, add)
    }

    fn delegated_route_for(
        &self,
        annot_id: ObjId,
        target: &pdfcer_annot::annot::Annotation,
    ) -> Option<AnnotationDeletionRoute> {
        crate::edit::authoring::delegated_route_for(self, annot_id, target)
    }

    fn delete_delegated(
        &mut self,
        annot_id: ObjId,
        route: AnnotationDeletionRoute,
    ) -> Result<(), EditError> {
        match route {
            AnnotationDeletionRoute::RedactionMark => {
                self.redaction_mut().delete_redaction_mark(annot_id)
            }
            AnnotationDeletionRoute::Dimension => {
                // Re-resolved rather than threaded through the route enum:
                // the route says WHICH verb, the model says which object.
                let dim = pdfcer_dimension::verbs::read_model(&self.core)
                    .dimensions()
                    .iter()
                    .find(|d| d.annot == Some(annot_id))
                    .map(|d| d.id)
                    .ok_or(EditError::AnnotationNotFound { id: annot_id })?;
                self.dimensions_mut().delete_dimension(dim)
            }
            // `General` is not a route the router returns.
            AnnotationDeletionRoute::General => Ok(()),
        }
    }

    fn page_rotation_at(&self, page_index: usize) -> Result<u16, EditError> {
        crate::edit::page_content::page_rotation_at(self, page_index)
    }

    fn copy_annotation_selection(
        &self,
        page_index: usize,
        annotation_indices: &[usize],
    ) -> Result<crate::vector::ObjectClip, EditError> {
        self.objects()
            .copy_selection(page_index, &[], annotation_indices)
    }

    fn cut_annotation_selection(
        &mut self,
        page_index: usize,
        annotation_indices: &[usize],
    ) -> Result<crate::vector::ObjectClip, EditError> {
        self.objects_mut()
            .cut_selection(page_index, &[], annotation_indices)
    }

    fn add_markup_as_content(
        &mut self,
        page_index: usize,
        spec: &MarkupSpec,
        options: &MarkupOptions,
    ) -> Result<MarkupContentOutcome, EditError> {
        options.validate_values()?;
        markup_author::validate_geometry(spec)?;
        let authored = annot_author::build_appearance_opts(
            spec,
            &annot_author::AppearanceOptions::new(
                self.quad_point_order,
                options.dash.clone(),
                options.highlighter,
            ),
        );
        let clip = markup_content_clip(&authored, options.opacity);
        let before = match self.objects_mut().page_objects(page_index) {
            Ok(objects) => objects.objects.len(),
            Err(EditError::VectorEditNoContents { .. }) => 0,
            Err(e) => return Err(e),
        };
        let marks = content_mark::ContentMarks {
            layer: options.layer,
            hand_signature: options.hand_signature.as_deref(),
            ocr_layer: None,
        };
        let (mut paste, _) = crate::edit::content_mark::marked_if(self, page_index, marks, |s| {
            crate::edit::page_content::paste_objects_unlayered(
                s,
                page_index,
                &clip,
                crate::vector::Matrix::IDENTITY,
            )
        })?;
        if options.note.is_some() {
            paste
                .disclosures
                .push("the note was not written: page content carries no comment text".to_owned());
        }
        let after = self.objects_mut().page_objects(page_index)?.objects.len();
        Ok(MarkupContentOutcome {
            objects: before..after,
            paste,
        })
    }

    fn add_file_attachment_annotation_inner(
        &mut self,
        page_index: usize,
        spec: &FileAttachmentSpec,
        options: &MarkupOptions,
    ) -> Result<ObjId, EditError> {
        crate::edit::authoring::add_file_attachment_annotation_inner(
            self, page_index, spec, options,
        )
    }
}
