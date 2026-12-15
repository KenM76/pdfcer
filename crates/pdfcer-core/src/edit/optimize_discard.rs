//! The user-data discard half of optimize (Pass 616.3), through
//! [`EditSession::remove_metadata`].

use super::EditSession;
use super::optimize_cleanup::Fold;
use crate::doc_metadata::{MetadataItem, MetadataRemoveOptions};
use crate::optimize::verbs::discard_items::plan_discard;
use crate::optimize::{DiscardOptions, OptimizeError};

impl EditSession {
    /// Every inventory item of a kind `options` discards, with the
    /// disclosures the removal will need.
    pub(super) fn plan_discard(
        &self,
        options: DiscardOptions,
        notes: &mut Vec<String>,
    ) -> Vec<MetadataItem> {
        plan_discard(&self.core, options, notes)
    }

    /// Remove `items` inside the run `fold` is collecting. On any failure
    /// the whole run is undone.
    pub(super) fn apply_discard(
        &mut self,
        items: &[MetadataItem],
        fold: &mut Fold,
    ) -> Result<usize, OptimizeError> {
        let Some(first) = items.first() else {
            return Ok(0);
        };
        let ids: Vec<_> = items.iter().map(|i| i.id.clone()).collect();
        let result = self
            .redaction_mut()
            .remove_metadata(&ids, &MetadataRemoveOptions::default());
        fold.absorb(self);
        let (item, reason) = match result {
            Err(e) => (first.id.clone(), e.to_string()),
            Ok(report) => match report.not_removed.into_iter().next() {
                Some(n) => (n.id, n.reason),
                None => return Ok(report.removed.len()),
            },
        };
        fold.roll_back(self);
        Err(OptimizeError::DiscardFailed { item, reason })
    }
}
