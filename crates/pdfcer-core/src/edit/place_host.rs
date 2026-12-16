//! The session's side of the placing verbs in
//! [`pdfcer_import::verbs`](pdfcer_import::verbs): the gates, page and
//! name lookups and annotation append they cannot reach themselves.

use std::collections::BTreeMap;

use super::{EditError, EditSession, ObjectWrite};
use crate::crypto::PermissionBit;
use crate::image_import::ImportedImage;
use crate::object::{ObjId, Object};
use crate::page_tree::PageSlot;
use crate::view::DocumentView;
use pdfcer_import::verbs::place::{PlaceFault, PlaceGate, PlaceHost};

impl From<PlaceFault> for EditError {
    fn from(fault: PlaceFault) -> Self {
        match fault {
            PlaceFault::RectDegenerate { w, h } => EditError::ImageRectDegenerate { w, h },
            PlaceFault::PageOutOfRange { index, count } => {
                EditError::PageOutOfRange { index, count }
            }
            PlaceFault::SourcePageOutOfRange { index, count } => {
                EditError::SourcePageOutOfRange { index, count }
            }
            PlaceFault::SourceContent(e) => EditError::VectorEditContent(e),
            PlaceFault::NotADictionary { id, key } => EditError::NotADictionary { id, key },
            PlaceFault::ObjectNumbersExhausted => EditError::ObjectNumbersExhausted,
        }
    }
}

impl PlaceHost for EditSession {
    type Error = EditError;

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
        Ok(EditSession::page_slots(self)?)
    }

    fn free_xobject_name(&self, page_id: ObjId, slots: &[PageSlot]) -> Vec<u8> {
        EditSession::free_xobject_name(self, page_id, slots)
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
        let annots = crate::annot::page_annotations(source.graph(), page);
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
