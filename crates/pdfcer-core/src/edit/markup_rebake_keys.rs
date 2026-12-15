//! The key-set rule for every markup re-bake lives in
//! `pdfcer_forms::verbs::markup_rebake_keys`; this is the session-graph
//! reader that feeds it.

use super::EditSession;
use crate::annot_author;
use crate::graph::ObjectGraph;
use crate::object::{Dict, Object};
pub(super) use pdfcer_forms::verbs::markup_rebake_keys::{AddedKey, Rewrites, keep_source_keys};

impl EditSession {
    /// [`keep_source_keys`] with `current`'s `/BS` and width read through
    /// the session graph.
    pub(super) fn keep_markup_source_keys(
        &self,
        current: &Dict,
        updated: &mut Dict,
        rewrites: &Rewrites,
    ) -> AddedKey {
        let graph = self.graph();
        let source_bs = match current.get(b"BS").map(|o| graph.resolve(o)) {
            Some(Object::Dict(bs)) => Some(bs.clone()),
            _ => None,
        };
        let width = annot_author::read_border_width(&graph, current);
        keep_source_keys(current, source_bs.as_ref(), updated, width, rewrites)
    }
}
