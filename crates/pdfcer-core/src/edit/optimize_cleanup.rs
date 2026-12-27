//! The navigation clean-up of an optimize run: planning over the session
//! and committing through the existing delete verbs, folded into the run's
//! one undo entry. Definitions are in [`crate::optimize::cleanup`].

use super::{EditError, EditSession};
use crate::optimize::OptimizeError;
use crate::optimize::cleanup::CleanupPlan;
use crate::optimize::verbs::cleanup_session::{self, NamedDestError};
pub(super) use crate::optimize::verbs::fold::Fold;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::ObjId;

/// Commit `plan`'s removals, folding each verb's entry into one undo
/// entry. Returns the objects removed or rewritten. On a failure every
/// clean-up already committed is undone.
pub(super) fn apply_cleanup(
    session: &mut EditSession,
    plan: &CleanupPlan,
    fold: &mut Fold,
) -> Result<usize, OptimizeError> {
    let mut count = 0;
    for link in &plan.links {
        let done = session
            .annotations_mut()
            .delete_annotation(link.id)
            .map(|_| 1);
        count += fold.after(session, link.id, done)?;
    }
    for bookmark in &plan.bookmarks {
        let done = session.outline_mut().delete_outline_item(bookmark.id);
        count += fold.after(session, bookmark.id, done)?;
    }
    if !plan.destinations.is_empty() {
        let catalog = session.graph().catalog_id().unwrap_or(ObjId::new(0, 0));
        let done = remove_named_destinations(session, &plan.destinations);
        count += fold.after(session, catalog, done)?;
    }
    Ok(count)
}

/// Delete `names` from both §12.3.2.3 namespaces as one command.
fn remove_named_destinations(
    session: &mut EditSession,
    names: &[Vec<u8>],
) -> Result<usize, EditError> {
    cleanup_session::remove_named_destinations(session, names).map_err(|e| match e {
        NamedDestError::NotADictionary { id, key } => EditError::NotADictionary { id, key },
        NamedDestError::NameTreeUnsupported => EditError::NameTreeUnsupported,
    })
}
