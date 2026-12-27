//! The image-fragment merge of an optimize run, run by
//! [`pdfcer_optimize::verbs::merge_fragments`] through [`FragmentHost`].

use std::collections::BTreeSet;
use std::sync::Arc;

use super::optimize_cleanup::Fold;
use super::{EditError, EditSession, ObjectWrite};
use crate::optimize::fragments::Referrers;
use crate::optimize::verbs::merge_fragments::{self, FragmentHost};
use pdfcer_model::content::ContentStream;
use pdfcer_model::object::{ObjId, Object};
use pdfcer_model::page_tree::{Page, PageTreeError};
use pdfcer_model::span::ByteSpan;

/// Merge every run of image strips on `page` as the run now holds it;
/// see [`merge_fragments::merge_page_fragments`].
pub(super) fn merge_page_fragments(
    session: &mut EditSession,
    page: ObjId,
    refs: &Referrers,
    fold: &mut Fold,
) -> Result<(), EditError> {
    merge_fragments::merge_page_fragments(session, page, refs, fold)
}

impl FragmentHost for EditSession {
    type Error = EditError;

    fn pages(&self) -> Result<Vec<Page>, PageTreeError> {
        EditSession::pages(self)
    }
    fn page_content(&mut self, page: &Page) -> Result<Arc<ContentStream>, EditError> {
        crate::edit::page_content::page_content_and_objects(self, page).map(|(content, _)| content)
    }
    fn next_object_number(&mut self) -> Result<u32, EditError> {
        crate::edit::authoring::alloc_number(self)
    }
    fn repoint_image_placement(
        &mut self,
        page_index: usize,
        span: ByteSpan,
        image_id: ObjId,
        prior: Vec<ObjectWrite>,
        invocation: &dyn Fn(&[u8]) -> Vec<u8>,
    ) -> Result<(), EditError> {
        crate::edit::image_replace::repoint_image_placement(
            self,
            super::CommandKind::ReplaceImage,
            page_index,
            span,
            image_id,
            prior,
            invocation,
        )
        .map(drop)
    }
    fn remove_xobject_entries(&self, page: ObjId, names: &[Vec<u8>]) -> Vec<(ObjId, Object)> {
        crate::text_edit::addtext::patch_resource(
            &self.graph(),
            page,
            true,
            b"XObject",
            |entries| {
                for n in names {
                    entries.remove(n);
                }
            },
        )
        .0
    }
    fn reachable_from(&self, seeds: &[ObjId]) -> Vec<ObjId> {
        super::reachable(&self.graph(), seeds, &std::collections::HashSet::new())
            .into_iter()
            .collect()
    }
    fn live_objects(&self) -> BTreeSet<ObjId> {
        crate::edit::optimize_objects::live_objects(self)
    }
}
