//! The document-object half of the optimize discard (Pass 616.3): the
//! page-level applies. Planning and staging live in `pdfcer-optimize`.

use std::collections::BTreeSet;

use super::optimize_cleanup::Fold;
use super::{EditSession, LayerContentPolicy};
use crate::optimize::OptimizeError;
use crate::optimize::objects::{DiscardObject, ObjectDiscard};
use crate::optimize::verbs::discard_objects::{self_measured, stage_item};
use pdfcer_attach::verbs::metadata_stage::{self as stage, Staged};
use pdfcer_model::object::ObjId;

/// Delete `items` inside the run `fold` is collecting, with every object
/// only they reached. On a failure the whole run is undone.
pub(super) fn apply_discard_objects(
    session: &mut EditSession,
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
        if let Err(reason) = stage_item(&session.core, item, &mut st) {
            fold.roll_back(session);
            return Err(OptimizeError::ObjectDiscardFailed {
                object: item.object,
                owner: item.owner,
                reason,
            });
        }
    }
    stage::commit_metadata_edits(session, st);
    fold.absorb(session);
    let refs = if own
        .iter()
        .any(|i| i.object == DiscardObject::MergeImageFragments)
    {
        crate::optimize::fragments::referrers(&session.view(), &live_objects(session))
    } else {
        Default::default()
    };
    for item in own {
        let result = match item.object {
            DiscardObject::FlattenLayers => session
                .layers_mut()
                .delete_layer(item.owner, LayerContentPolicy::KeepUnlayered)
                .map(drop),
            DiscardObject::SmoothLines => {
                crate::edit::optimize_smooth::smooth_page(session, item.owner, smooth_tolerance)
            }
            _ => crate::edit::optimize_fragments::merge_page_fragments(
                session, item.owner, &refs, fold,
            ),
        };
        fold.absorb(session);
        if let Err(e) = result {
            fold.roll_back(session);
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
pub(super) fn live_objects(session: &EditSession) -> BTreeSet<ObjId> {
    crate::optimize::verbs::live::live_objects(&session.core)
}
