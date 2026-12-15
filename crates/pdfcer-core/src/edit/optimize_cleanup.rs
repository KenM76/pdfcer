//! The navigation clean-up of an optimize run: planning over the session
//! and committing through the existing delete verbs, folded into the run's
//! one undo entry. Definitions are in [`crate::optimize::cleanup`].

use super::{EditError, EditSession};
use crate::graph::ObjectGraph;
use crate::object::ObjId;
use crate::optimize::OptimizeError;
use crate::optimize::cleanup::{CleanupOptions, CleanupPlan};
use crate::optimize::verbs::cleanup_session::{self, NamedDestError};
pub(super) use crate::optimize::verbs::fold::Fold;

impl EditSession {
    /// What `options` would remove, with disclosures for what was not
    /// checked appended to `notes`.
    pub(super) fn plan_cleanup(
        &self,
        options: &CleanupOptions,
        notes: &mut Vec<String>,
    ) -> CleanupPlan {
        cleanup_session::plan_cleanup(&self.core, options, notes)
    }

    /// Commit `plan`'s removals, folding each verb's entry into one undo
    /// entry. Returns the objects removed or rewritten. On a failure every
    /// clean-up already committed is undone.
    pub(super) fn apply_cleanup(
        &mut self,
        plan: &CleanupPlan,
        fold: &mut Fold,
    ) -> Result<usize, OptimizeError> {
        let mut count = 0;
        for link in &plan.links {
            let done = self.annotations_mut().delete_annotation(link.id).map(|_| 1);
            count += fold.after(self, link.id, done)?;
        }
        for bookmark in &plan.bookmarks {
            let done = self.outline_mut().delete_outline_item(bookmark.id);
            count += fold.after(self, bookmark.id, done)?;
        }
        if !plan.destinations.is_empty() {
            let catalog = self.graph().catalog_id().unwrap_or(ObjId::new(0, 0));
            let done = self.remove_named_destinations(&plan.destinations);
            count += fold.after(self, catalog, done)?;
        }
        Ok(count)
    }

    /// Delete `names` from both §12.3.2.3 namespaces as one command.
    fn remove_named_destinations(&mut self, names: &[Vec<u8>]) -> Result<usize, EditError> {
        cleanup_session::remove_named_destinations(self, names).map_err(|e| match e {
            NamedDestError::NotADictionary { id, key } => EditError::NotADictionary { id, key },
            NamedDestError::NameTreeUnsupported => EditError::NameTreeUnsupported,
        })
    }
}
