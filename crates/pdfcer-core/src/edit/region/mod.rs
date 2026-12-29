//! [`EditSession`] as the host of `pdfcer_region::extract_region`: the session
//! verbs region export drives.

use pdfcer_region::RegionHost;

use crate::edit::{EditError, EditSession, LayerContentPolicy};
use crate::layers::{Layer, LayerScan, read_layers_with};
use pdfcer_model::document::Document;
use pdfcer_model::object::ObjId;
use pdfcer_model::writer::{SaveOptions, WriteError};
use pdfcer_pageops::PageOpError;

impl RegionHost for EditSession {
    fn open(doc: Document) -> Self {
        EditSession::new(doc)
    }

    fn to_identity_bytes(&self) -> Result<Vec<u8>, WriteError> {
        Ok(self.to_full_bytes(&SaveOptions::identity())?.0)
    }

    fn catalog_layers(&self) -> Vec<Layer> {
        read_layers_with(&self.graph(), LayerScan::CatalogOnly).layers
    }

    fn delete_layer(
        &mut self,
        id: ObjId,
        policy: LayerContentPolicy,
    ) -> Result<crate::edit::LayerDeleteOutcome, EditError> {
        self.layers_mut().delete_layer(id, policy)
    }

    fn flatten_form_fields(&mut self) -> Result<crate::edit::FlattenOutcome, EditError> {
        self.forms_mut().flatten_fields(None)
    }

    fn flatten_first_page_annotations(
        &mut self,
    ) -> Result<crate::edit::AnnotFlattenOutcome, EditError> {
        self.annotations_mut().flatten_annotations(0, None)
    }

    type Graph<'a> = crate::edit::SessionGraph<'a>;

    fn graph(&self) -> Self::Graph<'_> {
        EditSession::graph(self)
    }

    fn first_page_id(&self) -> Result<Option<ObjId>, PageOpError> {
        let slots = self.revision().page_slots().map_err(PageOpError::from)?;
        Ok(slots.first().map(|slot| slot.id))
    }

    fn add_first_page_redaction(
        &mut self,
        spec: &pdfcer_forms::annot_author::RedactSpec,
    ) -> Result<(), EditError> {
        self.redaction_mut().add_redaction(0, spec).map(drop)
    }
}
