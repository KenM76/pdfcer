//! The user-data discard half of optimize (Pass 616.3), through
//! [`EditSession::remove_metadata`].

use super::EditSession;
use super::optimize_cleanup::Fold;
use crate::optimize::OptimizeError;
use pdfcer_attach::doc_metadata::{MetadataItem, MetadataRemoveOptions};

/// Remove `items` inside the run `fold` is collecting. On any failure
/// the whole run is undone.
pub(super) fn apply_discard(
    session: &mut EditSession,
    items: &[MetadataItem],
    fold: &mut Fold,
) -> Result<usize, OptimizeError> {
    let Some(first) = items.first() else {
        return Ok(0);
    };
    let ids: Vec<_> = items.iter().map(|i| i.id.clone()).collect();
    let result = session
        .redaction_mut()
        .remove_metadata(&ids, &MetadataRemoveOptions::default());
    fold.absorb(session);
    let (item, reason) = match result {
        Err(e) => (first.id.clone(), e.to_string()),
        Ok(report) => match report.not_removed.into_iter().next() {
            Some(n) => (n.id, n.reason),
            None => return Ok(report.removed.len()),
        },
    };
    fold.roll_back(session);
    Err(OptimizeError::DiscardFailed { item, reason })
}
