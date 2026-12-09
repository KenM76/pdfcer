//! Deleting pages: splice the tree, repair separations, sweep what only the
//! removed pages reached, renumber the labels.

use std::collections::{BTreeMap, HashMap, HashSet};

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree::{self, PageSlot};
use pdfcer_model::reach::reachable;
use pdfcer_pagemarks::page_labels::{self, DeletedPageLabels};
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, Removal};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::pending::PendingGraph;
use pdfcer_session::session::SessionCore;
use pdfcer_session::signature_status::SignatureImpact;

use super::{PageEditError, check_certification, distinct_sorted};
use crate::page_change::DeleteOutcome;
use crate::references::{DanglingReport, census_dangling};
use crate::separation::{SeparationImpact, SeparationPolicy, plan_repair};

/// `PageOpsMut::delete_pages_with_labels`. `impact` states what an
/// incremental save of the host does to its signatures; it is asked after
/// the delete has been committed.
pub fn delete_pages_with_labels<H: SessionHost + ?Sized>(
    host: &mut H,
    indices: &[usize],
    separations: SeparationPolicy,
    labels: DeletedPageLabels,
    impact: impl Fn(&H) -> SignatureImpact,
) -> Result<DeleteOutcome, PageEditError> {
    let core = host.core();
    check_certification(core)?;

    let slots = page_tree::page_slots(core)?;
    let targets = deletable(indices, slots.len())?;
    if targets.is_empty() {
        return Ok(DeleteOutcome {
            pages_removed: 0,
            objects_freed: 0,
            dangling: DanglingReport::default(),
            separations: SeparationImpact::default(),
            signature: impact(host),
            page_label_ranges: 0,
        });
    }

    let removed_pages: HashSet<ObjId> = targets
        .iter()
        .filter_map(|index| slots.get(*index))
        .map(|slot| slot.id)
        .collect();
    let surviving: Vec<ObjId> = slots
        .iter()
        .filter(|slot| !removed_pages.contains(&slot.id))
        .map(|slot| slot.id)
        .collect();

    // Both censuses run BEFORE the splice: afterwards the removed pages are
    // gone, so nothing can be found pointing at them and their
    // `/DeviceColorant` (§14.11.4) cannot be read.
    let mut dangling = census_dangling(core, &removed_pages, &surviving);
    dangling.page_labels_stale = false;
    let separation_plan = plan_repair(core, &surviving, &removed_pages, separations)?;

    let mut splice = TreeSplice::new(core, &slots, &removed_pages);
    splice.drop_kids(&removed_pages);
    splice.lower_counts();
    // After the splice (survivors are leaves, so nothing in `scratch`
    // collides) and before the sweep, whose liveness test must see the
    // repaired arrays.
    for rewrite in &separation_plan.rewrites {
        splice
            .scratch
            .insert(rewrite.page, Object::Dict(rewrite.dict.clone()));
    }
    splice.sweep(&removed_pages);
    let page_label_ranges =
        delete_page_labels(core, slots.len(), &targets, labels, &mut splice.scratch);

    let command = splice.into_command(targets.len());
    let objects_freed = command.removals.len();
    apply::commit(host, command);

    Ok(DeleteOutcome {
        pages_removed: targets.len(),
        objects_freed,
        dangling,
        separations: separation_plan.impact,
        signature: impact(host),
        page_label_ranges,
    })
}

/// The distinct pages to remove, refusing an index past the end and a
/// selection that leaves no page.
fn deletable(indices: &[usize], total: usize) -> Result<Vec<usize>, PageEditError> {
    let targets = distinct_sorted(indices);
    if let Some(&past) = targets.iter().find(|index| **index >= total) {
        return Err(PageEditError::PageOutOfRange {
            index: past,
            count: total,
        });
    }
    if !targets.is_empty() && targets.len() >= total {
        return Err(PageEditError::WouldRemoveEveryPage {
            removing: targets.len(),
            total,
        });
    }
    Ok(targets)
}

/// A delete's uncommitted rewrite of the page tree.
struct TreeSplice<'a> {
    core: &'a SessionCore,
    /// Objects rewritten so far.
    scratch: BTreeMap<ObjId, Object>,
    /// Objects this delete frees.
    freed: HashSet<ObjId>,
    /// Every `Pages` node above a leaf, in id order.
    touched: Vec<ObjId>,
    /// Leaves under each node before the delete.
    leaves_under: HashMap<ObjId, usize>,
    /// Leaves each node loses.
    lost_under: HashMap<ObjId, usize>,
}

impl<'a> TreeSplice<'a> {
    fn new(core: &'a SessionCore, slots: &[PageSlot], removed: &HashSet<ObjId>) -> Self {
        let mut leaves_under: HashMap<ObjId, usize> = HashMap::new();
        let mut lost_under: HashMap<ObjId, usize> = HashMap::new();
        for slot in slots {
            for ancestor in &slot.ancestors {
                *leaves_under.entry(*ancestor).or_insert(0) += 1;
                if removed.contains(&slot.id) {
                    *lost_under.entry(*ancestor).or_insert(0) += 1;
                }
            }
        }
        let mut touched: Vec<ObjId> = leaves_under.keys().copied().collect();
        touched.sort_unstable();
        Self {
            core,
            scratch: BTreeMap::new(),
            freed: removed.clone(),
            touched,
            leaves_under,
            lost_under,
        }
    }

    /// A dictionary as this splice has it: `scratch` over the session, and
    /// absent once freed.
    fn dict(&self, id: ObjId) -> Option<Dict> {
        if self.freed.contains(&id) {
            return None;
        }
        self.scratch
            .get(&id)
            .or_else(|| self.core.value(id))
            .and_then(Object::as_dict)
            .cloned()
    }

    /// A node's new `/Count`: the leaves under it now minus the loss, never
    /// the file's untrusted `/Count`.
    fn count_after(&self, node: ObjId) -> Object {
        let count = self
            .leaves_under
            .get(&node)
            .copied()
            .unwrap_or(0)
            .saturating_sub(self.lost_under.get(&node).copied().unwrap_or(0));
        Object::Integer(i64::try_from(count).unwrap_or(0))
    }

    /// Drop the removed pages from their parents' `/Kids`, then prune any
    /// node left empty, repeatedly, until nothing more empties. Bounded by
    /// the number of nodes: each pass frees at least one, or stops.
    fn drop_kids(&mut self, removed: &HashSet<ObjId>) {
        let root_id = self
            .core
            .catalog_dict()
            .and_then(|catalog| catalog.get(b"Pages").and_then(Object::as_reference));
        let mut drop_from_parent: HashSet<ObjId> = removed.clone();
        for _ in 0..=self.touched.len() {
            let mut newly_empty: HashSet<ObjId> = HashSet::new();
            for node_id in self.touched.clone() {
                // A kid-less intermediate node is illegal (Table 29), so it
                // goes too, except the root, which the catalog names.
                if self.drop_kids_of(node_id, &drop_from_parent) && Some(node_id) != root_id {
                    newly_empty.insert(node_id);
                }
            }
            if newly_empty.is_empty() {
                break;
            }
            for id in &newly_empty {
                self.scratch.remove(id);
                self.freed.insert(*id);
            }
            drop_from_parent = newly_empty;
        }
    }

    /// Drop `gone` from one node's `/Kids`; whether that left it empty.
    fn drop_kids_of(&mut self, node_id: ObjId, gone: &HashSet<ObjId>) -> bool {
        let Some(mut node) = self.dict(node_id) else {
            return false;
        };
        let Some(kids) = node
            .get(b"Kids")
            .map(|o| self.core.resolve(o))
            .and_then(Object::as_array)
        else {
            return false;
        };
        let kept: Vec<Object> = kids
            .iter()
            .filter(|kid| kid.as_reference().is_none_or(|id| !gone.contains(&id)))
            .cloned()
            .collect();
        if kept.len() == kids.len() {
            return false;
        }
        let empty = kept.is_empty();
        node.insert(Name::from(b"Kids"), Object::Array(kept));
        node.insert(Name::from(b"Count"), self.count_after(node_id));
        self.scratch.insert(node_id, Object::Dict(node));
        empty
    }

    /// Lower `/Count` on every ancestor that lost leaves but whose own
    /// `/Kids` did not change (§7.7.3.2); a reader trusting a stale root
    /// `/Count` shows trailing blanks.
    fn lower_counts(&mut self) {
        for node_id in self.touched.clone() {
            // A node already in `scratch` carries the right count and its
            // freshly spliced `/Kids`.
            if self.scratch.contains_key(&node_id)
                || self.lost_under.get(&node_id).copied().unwrap_or(0) == 0
            {
                continue;
            }
            let Some(mut node) = self.dict(node_id) else {
                continue;
            };
            node.insert(Name::from(b"Count"), self.count_after(node_id));
            self.scratch.insert(node_id, Object::Dict(node));
        }
    }

    /// Free what the removed pages owned exclusively.
    ///
    /// Candidates are what they could reach; live is what the trailer still
    /// reaches after the splice. Only candidate-and-not-live is freed, so
    /// objects orphaned before this edit stay untouched (§5).
    fn sweep(&mut self, removed: &HashSet<ObjId>) {
        let roots: Vec<ObjId> = removed.iter().copied().collect();
        let candidates = reachable(self.core, &roots, removed);
        let live_after = {
            let pending = PendingGraph {
                core: self.core,
                scratch: &self.scratch,
                removed: &self.freed,
            };
            let mut live_roots: Vec<ObjId> = Vec::new();
            live_roots.extend(pending.catalog_id());
            live_roots.extend(
                pending
                    .trailer_entry(b"Info")
                    .and_then(Object::as_reference),
            );
            reachable(&pending, &live_roots, &HashSet::new())
        };
        self.freed
            .extend(candidates.into_iter().filter(|id| !live_after.contains(id)));
    }

    /// The one command this splice commits.
    fn into_command(self, pages_removed: usize) -> Command {
        let core = self.core;
        Command {
            kind: CommandKind::DeletePages {
                count: pages_removed,
            },
            objects: core.object_writes(self.scratch),
            removals: self
                .freed
                .iter()
                .map(|id| Removal {
                    id: *id,
                    was_deleted: core.deleted.contains(id),
                    is_deleted: true,
                })
                .collect(),
            trailer: None,
        }
    }
}

/// Write the `/PageLabels` tree a delete of `deleted` (sorted, distinct)
/// from `total` pages leaves ([`page_labels::removed`]) into the staged
/// catalog, returning its range count; `0`, writing nothing, when the
/// document has no tree.
fn delete_page_labels(
    core: &SessionCore,
    total: usize,
    deleted: &[usize],
    labels: DeletedPageLabels,
    scratch: &mut BTreeMap<ObjId, Object>,
) -> usize {
    super::labels::restage_labels(core, scratch, |target| {
        page_labels::removed(target, total, deleted, labels)
    })
}
