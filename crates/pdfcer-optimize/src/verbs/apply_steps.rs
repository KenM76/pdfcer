//! The session steps of an optimize run that go through other features'
//! verbs: clean-up, metadata discard, object discard and font unembedding.
//! Each commits through the host, then folds into the run's one undo entry.

use pdfcer_attach::doc_metadata::{MetadataItem, MetadataRemoveOptions};
use pdfcer_model::object::ObjId;

use super::discard_objects::{self_measured, stage_item};
use super::fold::Fold;
use super::live::live_objects;
use super::merge_fragments::merge_page_fragments;
use super::run::OptimizeHost;
use crate::{CleanupPlan, DiscardObject, ObjectDiscard, OptimizeError, OptimizePlan};
use pdfcer_attach::verbs::metadata_stage::{self as stage, Staged};

/// Remove the broken links, bookmarks and named destinations of `plan`.
pub(super) fn apply_cleanup<H: OptimizeHost>(
    host: &mut H,
    plan: &CleanupPlan,
    fold: &mut Fold,
) -> Result<usize, OptimizeError> {
    let mut count = 0;
    for link in &plan.links {
        let done = host.delete_link(link.id);
        count += fold.after(host, link.id, done)?;
    }
    for bookmark in &plan.bookmarks {
        let done = host.delete_bookmark(bookmark.id);
        count += fold.after(host, bookmark.id, done)?;
    }
    if !plan.destinations.is_empty() {
        let catalog = host.catalog_id().unwrap_or(ObjId::new(0, 0));
        let done = host.remove_named_destinations(&plan.destinations);
        count += fold.after(host, catalog, done)?;
    }
    Ok(count)
}

/// Remove the metadata `items`; one that cannot be removed undoes the step.
pub(super) fn apply_discard<H: OptimizeHost>(
    host: &mut H,
    items: &[MetadataItem],
    fold: &mut Fold,
) -> Result<usize, OptimizeError> {
    let Some(first) = items.first() else {
        return Ok(0);
    };
    let ids: Vec<_> = items.iter().map(|i| i.id.clone()).collect();
    let result = host.remove_metadata(&ids, &MetadataRemoveOptions::default());
    fold.absorb(host);
    let (item, reason) = match result {
        Err(e) => (first.id.clone(), e),
        Ok(report) => match report.not_removed.into_iter().next() {
            Some(n) => (n.id, n.reason),
            None => return Ok(report.removed.len()),
        },
    };
    fold.roll_back(host);
    Err(OptimizeError::DiscardFailed { item, reason })
}

/// Apply the object discards of `items`: the keyed ones staged together, then
/// the self-measured ones (layer flatten, line smoothing, fragment merge).
pub(super) fn apply_discard_objects<H: OptimizeHost>(
    host: &mut H,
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
        if let Err(reason) = stage_item(host.core(), item, &mut st) {
            fold.roll_back(host);
            return Err(OptimizeError::ObjectDiscardFailed {
                object: item.object,
                owner: item.owner,
                reason,
            });
        }
    }
    stage::commit_metadata_edits(host, st);
    fold.absorb(host);
    let refs = if own
        .iter()
        .any(|i| i.object == DiscardObject::MergeImageFragments)
    {
        crate::fragments::referrers(&host.core().view(), &live_objects(host.core()))
    } else {
        Default::default()
    };
    for item in own {
        let result = match item.object {
            DiscardObject::FlattenLayers => host.flatten_layer(item.owner),
            DiscardObject::SmoothLines => host.smooth_page(item.owner, smooth_tolerance),
            _ => merge_page_fragments(host, item.owner, &refs, fold).map_err(|e| e.to_string()),
        };
        fold.absorb(host);
        if let Err(reason) = result {
            fold.roll_back(host);
            return Err(OptimizeError::ObjectDiscardFailed {
                object: item.object,
                owner: item.owner,
                reason,
            });
        }
    }
    Ok(items.len())
}

/// Unembed the fonts the plan lists.
pub(super) fn apply_unembed<H: OptimizeHost>(
    host: &mut H,
    plan: &OptimizePlan,
    fold: &mut Fold,
) -> Result<usize, OptimizeError> {
    let (Some(request), Some(planned)) = (&plan.unembed_request, &plan.unembed) else {
        return Ok(0);
    };
    if planned.is_empty() {
        return Ok(0);
    }
    match host.unembed_fonts(request) {
        Ok(Some(targets)) => {
            fold.absorb(host);
            Ok(targets)
        }
        Ok(None) => Ok(0),
        Err(reason) => {
            fold.roll_back(host);
            Err(OptimizeError::UnembedFailed { reason })
        }
    }
}
