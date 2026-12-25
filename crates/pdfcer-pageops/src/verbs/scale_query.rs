//! The read-only question a page scale asks before it runs: which
//! measurement scales do the pages to scale share with pages left alone.

use std::collections::{BTreeMap, HashSet};

use pdfcer_model::object::{ObjId, Object};
use pdfcer_model::page_tree::{self, Rect};
use pdfcer_session::session::SessionCore;

use super::boxes::normalize_media_box;
use super::scale::ScaleWork;
use super::{PageEditError, distinct_sorted};
use crate::scale::ScaleRequest;
use crate::shared_measure::{self, SharedMeasureFinding};

/// `PageOps::shared_measures`: every indirect rectilinear `/Measure` that a
/// page in `indices` shares with a page outside it, with the factor
/// `scale_pages` would give the scaled pages (the same placement, so the
/// same number). Nothing is written.
pub fn shared_measures(
    core: &SessionCore,
    indices: &[usize],
    request: &ScaleRequest,
) -> Result<Vec<SharedMeasureFinding>, PageEditError> {
    normalize_media_box(Rect {
        llx: 0.0,
        lly: 0.0,
        urx: request.width,
        ury: request.height,
    })?;
    let targets = distinct_sorted(indices);
    if targets.is_empty() {
        return Ok(Vec::new());
    }
    let pages = page_tree::pages_in(core)?;
    let outside = shared_measure::outside_users(core, &pages, &targets);
    let work = ScaleWork::new(*request, HashSet::new());
    let resolve = |o: &Object| match o {
        Object::Reference(r) => core.value(*r).cloned().unwrap_or(Object::Null),
        other => other.clone(),
    };

    // One finding per (measure, factor bits); outside pages are filled in last.
    let mut found: BTreeMap<(ObjId, u64), SharedMeasureFinding> = BTreeMap::new();
    for &index in &targets {
        let page = pages.get(index).ok_or(PageEditError::PageOutOfRange {
            index,
            count: pages.len(),
        })?;
        let dict = match core.value(page.id) {
            Some(Object::Dict(d)) => d,
            _ => continue,
        };
        let (_, placement) = work.placement(core, dict, page)?;
        for id in shared_measure::page_measures(core, page) {
            if !outside.contains(&id) {
                continue;
            }
            let Some(Object::Dict(m)) = core.value(id) else {
                continue;
            };
            let Some((c, unit)) = shared_measure::rectilinear(&resolve, m) else {
                continue;
            };
            let factor = c / placement.scale;
            let entry =
                found
                    .entry((id, factor.to_bits()))
                    .or_insert_with(|| SharedMeasureFinding {
                        id,
                        unit,
                        factor,
                        scaled_pages: Vec::new(),
                        outside_pages: Vec::new(),
                    });
            if entry.scaled_pages.last() != Some(&index) {
                entry.scaled_pages.push(index);
            }
        }
    }

    Ok(found
        .into_values()
        .map(|mut finding| {
            finding.outside_pages = pages
                .iter()
                .enumerate()
                .filter(|(i, p)| {
                    !targets.contains(i)
                        && shared_measure::page_measures(core, p).contains(&finding.id)
                })
                .map(|(i, _)| i)
                .collect();
            finding
        })
        .collect())
}
