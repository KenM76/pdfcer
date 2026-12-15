//! The key-set rule for every markup re-bake lives in
//! `pdfcer_forms::verbs::markup_rebake_keys`; this is the session-graph
//! reader that feeds it.

use super::EditSession;
use crate::object::Dict;
use pdfcer_forms::verbs::markup_rebake_keys;
pub(super) use pdfcer_forms::verbs::markup_rebake_keys::{AddedKey, Rewrites};

impl EditSession {
    /// [`markup_rebake_keys::keep_markup_source_keys`] over the session graph.
    pub(super) fn keep_markup_source_keys(
        &self,
        current: &Dict,
        updated: &mut Dict,
        rewrites: &Rewrites,
    ) -> AddedKey {
        markup_rebake_keys::keep_markup_source_keys(&self.graph(), current, updated, rewrites)
    }
}
