//! Optimize on a session: [`OptimizeView`] plans and saves, [`OptimizeMut`]
//! commits; the types live in `pdfcer_optimize::verbs::handle`.

use super::{EditError, EditSession, LayerContentPolicy};
use crate::optimize::verbs::cleanup_session::{self, NamedDestError};
use crate::optimize::verbs::run::OptimizeHost;
use pdfcer_attach::doc_metadata::{MetadataItemId, MetadataRemoval, MetadataRemoveOptions};
use pdfcer_fontsub::font_unembed::UnembedRequest;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::ObjId;
use pdfcer_model::writer::{SaveOptions, SaveReport, WriteError};

/// Read-only optimize verbs.
pub type OptimizeView<'a> = crate::optimize::verbs::handle::OptimizeView<'a, EditSession>;
/// Mutating optimize verbs.
pub type OptimizeMut<'a> = crate::optimize::verbs::handle::OptimizeMut<'a, EditSession>;

impl OptimizeHost for EditSession {
    fn delete_link(&mut self, id: ObjId) -> Result<usize, String> {
        self.annotations_mut()
            .delete_annotation(id)
            .map(|_| 1)
            .map_err(|e| e.to_string())
    }
    fn delete_bookmark(&mut self, id: ObjId) -> Result<usize, String> {
        self.outline_mut()
            .delete_outline_item(id)
            .map_err(|e| e.to_string())
    }
    fn remove_named_destinations(&mut self, names: &[Vec<u8>]) -> Result<usize, String> {
        cleanup_session::remove_named_destinations(self, names)
            .map_err(|e| match e {
                NamedDestError::NotADictionary { id, key } => EditError::NotADictionary { id, key },
                NamedDestError::NameTreeUnsupported => EditError::NameTreeUnsupported,
            })
            .map_err(|e| e.to_string())
    }
    fn catalog_id(&self) -> Option<ObjId> {
        self.graph().catalog_id()
    }
    fn remove_metadata(
        &mut self,
        ids: &[MetadataItemId],
        options: &MetadataRemoveOptions,
    ) -> Result<MetadataRemoval, String> {
        self.redaction_mut()
            .remove_metadata(ids, options)
            .map_err(|e| e.to_string())
    }
    fn unembed_fonts(&mut self, request: &UnembedRequest) -> Result<Option<usize>, String> {
        match self.fonts_mut().unembed_fonts(request) {
            Ok(done) => Ok(Some(done.targets.len())),
            Err(EditError::NoFontsToUnembed { .. }) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }
    fn flatten_layer(&mut self, layer: ObjId) -> Result<(), String> {
        self.layers_mut()
            .delete_layer(layer, LayerContentPolicy::KeepUnlayered)
            .map(drop)
            .map_err(|e| e.to_string())
    }
    fn smooth_page(&mut self, page: ObjId, tolerance: f64) -> Result<(), String> {
        crate::edit::optimize_smooth::smooth_page(self, page, tolerance).map_err(|e| e.to_string())
    }
    fn to_full_bytes(&self, options: &SaveOptions) -> Result<(Vec<u8>, SaveReport), WriteError> {
        EditSession::to_full_bytes(self, options)
    }
}

#[cfg(test)]
#[path = "optimize_resubset_tests.rs"]
mod resubset_tests;

#[cfg(test)]
#[path = "optimize_fonts_tests.rs"]
mod fonts_tests;
