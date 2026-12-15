//! The document-object half of the optimize discard (Pass 616.3): the
//! page-level applies. Planning and staging live in `pdfcer-optimize`.

use std::collections::BTreeSet;

use super::optimize_cleanup::Fold;
use super::{EditSession, LayerContentPolicy};
use crate::object::ObjId;
use crate::optimize::objects::{DiscardObject, ObjectDiscard};
use crate::optimize::verbs::discard_objects::{plan_discard_objects, self_measured, stage_item};
use crate::optimize::{OptimizeError, OptimizeSettings};
use pdfcer_attach::verbs::metadata_stage::{self as stage, Staged};

impl EditSession {
    /// Every carrier of an object class `options` discards, each measured.
    /// A certification forbidding deletions is noted by `plan_discard`.
    pub(super) fn plan_discard_objects(
        &self,
        settings: &OptimizeSettings,
        notes: &mut Vec<String>,
    ) -> Vec<ObjectDiscard> {
        plan_discard_objects(&self.core, settings, notes)
    }

    /// Delete `items` inside the run `fold` is collecting, with every object
    /// only they reached. On a failure the whole run is undone.
    pub(super) fn apply_discard_objects(
        &mut self,
        items: &[ObjectDiscard],
        smooth_tolerance: f64,
        fold: &mut Fold,
    ) -> Result<usize, OptimizeError> {
        if items.is_empty() {
            return Ok(0);
        }
        let (own, keyed): (Vec<_>, Vec<_>) = items.iter().partition(|i| self_measured(i.object));
        let mut st = Staged::default();
        for item in keyed {
            if let Err(reason) = stage_item(&self.core, item, &mut st) {
                fold.roll_back(self);
                return Err(OptimizeError::ObjectDiscardFailed {
                    object: item.object,
                    owner: item.owner,
                    reason,
                });
            }
        }
        stage::commit_metadata_edits(self, st);
        fold.absorb(self);
        let refs = if own
            .iter()
            .any(|i| i.object == DiscardObject::MergeImageFragments)
        {
            crate::optimize::fragments::referrers(&self.view(), &self.live_objects())
        } else {
            Default::default()
        };
        for item in own {
            let result = match item.object {
                DiscardObject::FlattenLayers => self
                    .delete_layer(item.owner, LayerContentPolicy::KeepUnlayered)
                    .map(drop),
                DiscardObject::SmoothLines => self.smooth_page(item.owner, smooth_tolerance),
                _ => self.merge_page_fragments(item.owner, &refs, fold),
            };
            fold.absorb(self);
            if let Err(e) = result {
                fold.roll_back(self);
                return Err(OptimizeError::ObjectDiscardFailed {
                    object: item.object,
                    owner: item.owner,
                    reason: e.to_string(),
                });
            }
        }
        Ok(items.len())
    }

    /// Every object reachable from the trailer's `/Root` and `/Info`.
    pub(super) fn live_objects(&self) -> BTreeSet<ObjId> {
        crate::optimize::verbs::live::live_objects(&self.core)
    }
}
