//! The session's side of the placing verbs in
//! [`pdfcer_import::verbs`](pdfcer_import::verbs): the gates, page and
//! name lookups and annotation append they cannot reach themselves.

use std::collections::BTreeMap;

use super::content_mark::{AddedContentSnapshot, ContentMarks};
use super::{EditError, EditSession, ObjectWrite};
use pdfcer_import::image_import::ImportedImage;
use pdfcer_import::verbs::image_add::ImageAddHost;
use pdfcer_import::verbs::place::{PlaceGate, PlaceHost};
use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::object::{ObjId, Object};
use pdfcer_model::page_tree::PageSlot;
use pdfcer_model::view::DocumentView;

impl PlaceHost for EditSession {
    type Error = EditError;

    fn on_layer_if<T>(
        &mut self,
        page_index: usize,
        layer: Option<ObjId>,
        add: impl FnOnce(&mut Self) -> Result<T, EditError>,
    ) -> Result<T, EditError> {
        EditSession::on_layer_if(self, page_index, layer, add)
    }

    fn check_gate(&self, gate: PlaceGate) -> Result<(), EditError> {
        let bit = match gate {
            PlaceGate::Content | PlaceGate::ArtworkStamp => PermissionBit::ModifyContents,
            PlaceGate::Stamp => PermissionBit::Annotate,
        };
        if crate::encryption_gate::forbids(&self.core.base, &[bit]) {
            return Err(EditError::DocumentEncrypted);
        }
        match gate {
            PlaceGate::Content => {
                self.check_certification()?;
                self.forbid_hidden_objects()
            }
            PlaceGate::Stamp => {
                self.check_certification_for_annotation()?;
                self.forbid_hidden_objects()
            }
            PlaceGate::ArtworkStamp => self.check_certification_for_annotation(),
        }
    }

    fn page_slots(&self) -> Result<Vec<PageSlot>, EditError> {
        Ok(self.revision().page_slots()?)
    }

    fn free_xobject_name(&self, page_id: ObjId, slots: &[PageSlot]) -> Vec<u8> {
        pdfcer_session::page_overlay::free_xobject_name(&self.core, page_id, slots)
    }

    fn annots_append(
        &mut self,
        page_id: ObjId,
        new_ids: &[ObjId],
        slots: &[PageSlot],
    ) -> Result<Vec<ObjectWrite>, EditError> {
        EditSession::annots_append(self, page_id, new_ids, slots)
    }

    fn stage_image_xobject(
        &mut self,
        img: &ImportedImage,
        objects: &mut Vec<ObjectWrite>,
    ) -> Result<(ObjId, Option<ObjId>), EditError> {
        EditSession::stage_image_xobject(self, img, objects)
    }

    fn import_value(
        &mut self,
        source: &DocumentView<'_>,
        value: &Object,
        mapping: &mut BTreeMap<ObjId, ObjId>,
        scratch: &mut BTreeMap<ObjId, Object>,
    ) -> Result<Object, EditError> {
        EditSession::import_value(self, source, value, mapping, scratch)
    }

    fn source_annotations(source: &DocumentView<'_>, page: ObjId) -> (usize, usize) {
        let annots = pdfcer_annot::annot::page_annotations(source.graph(), page);
        let widgets = annots.iter().filter(|a| a.is_widget()).count();
        (annots.len(), widgets)
    }
}

impl EditSession {
    /// Refuse creating an object while the base revision still hides some,
    /// which the new object could expose.
    fn forbid_hidden_objects(&self) -> Result<(), EditError> {
        let suppressed = self.core.base.suppressed_object_count();
        if suppressed > 0 {
            return Err(EditError::ObjectCreationWouldExposeHiddenObjects { count: suppressed });
        }
        Ok(())
    }
}

impl ImageAddHost for EditSession {
    type Marked = AddedContentSnapshot;

    fn snapshot_marks(
        &mut self,
        page_index: usize,
        layer: Option<ObjId>,
        hand_signature: Option<&str>,
    ) -> Result<AddedContentSnapshot, EditError> {
        let marks = ContentMarks {
            layer,
            hand_signature,
            ocr_layer: None,
        };
        self.added_content_snapshot(page_index, marks)
    }

    fn apply_marks(
        &mut self,
        page_index: usize,
        before: &AddedContentSnapshot,
        layer: Option<ObjId>,
        hand_signature: Option<&str>,
    ) -> Result<(), EditError> {
        let marks = ContentMarks {
            layer,
            hand_signature,
            ocr_layer: None,
        };
        self.mark_added_content(page_index, before, marks)
    }

    fn document_is_tagged(&self) -> bool {
        EditSession::document_is_tagged(self)
    }
}
