//! Copying another document's pages into the session and splicing them into
//! the page tree, without committing, plus the `/PageLabels` trees that
//! result.

use std::collections::BTreeMap;

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Name, ObjId, Object};
use pdfcer_model::page_tree::{self, PageSlot, PageTreeError};
use pdfcer_model::view::DocumentView;
use pdfcer_pagemarks::page_labels;
use pdfcer_session::session::SessionCore;

use super::PageEditError;
use super::import::{PageImportHost, begin_page_import, import_pages};
use crate::separation::SeparationPolicy;
use crate::{InsertPosition, InsertedPageLabels};

/// What [`copy_and_splice`] produced, before any command is committed.
///
/// Exists so an insert and a merge share one copy path. They differ only in
/// what happens NEXT — the merge folds document-level structures into the
/// same `scratch` before committing — and two implementations of a page
/// copy would be two things that must agree about object identity, which is
/// the one thing a copy cannot get slightly wrong.
#[derive(Debug)]
pub struct PageSplice {
    /// Objects this operation will write, keyed by their NEW id.
    pub scratch: BTreeMap<ObjId, Object>,
    /// Source id → new id for everything copied so far.
    ///
    /// The load-bearing field for a merge. Importing a field dictionary
    /// AFTER the pages reuses this table, so the field's `/Kids` resolve to
    /// the widgets the pages already brought across rather than to fresh
    /// duplicates. Copying the field first, or with a second mapping, would
    /// silently double every widget.
    pub mapping: BTreeMap<ObjId, ObjId>,
    /// The source's page slots, carried rather than recomputed.
    ///
    /// An insert needs them again for its unrecoverable-orphan count, and a
    /// second walk could in principle disagree with the one the copy used;
    /// the count must describe the pages that were ACTUALLY copied.
    pub source_slots: Vec<PageSlot>,
    /// The new page objects, in the order they were spliced.
    pub new_page_ids: Vec<ObjId>,
}

/// Copy `source_pages` into the session and splice them into the page tree
/// at `position`, WITHOUT committing. `None` when nothing was inserted.
///
/// # Errors
///
/// [`PageEditError::PageOutOfRange`] for a source index past the source,
/// [`PageEditError::PageTree`], and what [`import_pages`] raises.
pub fn copy_and_splice<H: PageImportHost + ?Sized>(
    host: &mut H,
    source: &DocumentView<'_>,
    source_pages: &[usize],
    position: InsertPosition,
    separations: SeparationPolicy,
) -> Result<Option<PageSplice>, PageEditError> {
    if source_pages.is_empty() {
        return Ok(None);
    }

    let source_slots = page_tree::page_slots(source.graph())?;
    let source_count = source_slots.len();
    if let Some(&past) = source_pages.iter().find(|i| **i >= source_count) {
        return Err(PageEditError::PageOutOfRange {
            index: past,
            count: source_count,
        });
    }

    let target_slots = page_tree::page_slots(host.core())?;
    let at = position.slot(target_slots.len());

    // The node that will own the arrivals, and where in its /Kids they go.
    // Splicing beside an existing sibling keeps the tree's shape: minting a
    // new intermediate /Pages node would be a structural change to objects
    // this operation was not asked to touch.
    let (parent_id, kids_index) = insertion_point(&target_slots, at)?;

    let mut scratch: BTreeMap<ObjId, Object> = BTreeMap::new();
    let mut mapping: BTreeMap<ObjId, ObjId> = BTreeMap::new();
    begin_page_import(host, &source_slots, source_pages, separations);
    let new_page_ids = import_pages(
        host,
        source,
        &source_slots,
        source_pages,
        parent_id,
        &mut mapping,
        &mut scratch,
    )?;
    if new_page_ids.is_empty() {
        return Ok(None);
    }

    let core = host.core();
    let parent = core
        .staged_dict(parent_id, &scratch)
        .ok_or(PageEditError::PageTree(PageTreeError::NoPageTreeRoot))?;
    let mut kids = parent
        .get(b"Kids")
        .map(|o| core.resolve(o))
        .and_then(Object::as_array)
        .map(<[Object]>::to_vec)
        .unwrap_or_default();
    let cut = kids_index.min(kids.len());
    for (offset, id) in new_page_ids.iter().enumerate() {
        kids.insert(cut + offset, Object::Reference(*id));
    }
    let mut parent = parent;
    parent.insert(Name::from(b"Kids"), Object::Array(kids));
    scratch.insert(parent_id, Object::Dict(parent));

    // /Count on the owning node and every ancestor above it. Nodes off this
    // chain are untouched, which is what keeps the incremental save minimal.
    bump_counts(
        core,
        &target_slots,
        at,
        parent_id,
        new_page_ids.len(),
        &mut scratch,
    );
    Ok(Some(PageSplice {
        scratch,
        mapping,
        source_slots,
        new_page_ids,
    }))
}

/// Which `/Pages` node receives the arrivals, and at which `/Kids` index.
///
/// A document with no pages has no sibling to splice beside, so the root is
/// the only answer.
fn insertion_point(slots: &[PageSlot], at: usize) -> Result<(ObjId, usize), PageEditError> {
    let missing = || PageEditError::PageTree(PageTreeError::NoPageTreeRoot);
    if at >= slots.len() {
        let last = slots.last().ok_or_else(missing)?;
        return Ok((last.parent.ok_or_else(missing)?, last.index_in_parent + 1));
    }
    let slot = slots.get(at).ok_or_else(missing)?;
    Ok((slot.parent.ok_or_else(missing)?, slot.index_in_parent))
}

/// Add `added` to `/Count` on the owning node and each of its ancestors.
fn bump_counts(
    core: &SessionCore,
    slots: &[PageSlot],
    at: usize,
    parent_id: ObjId,
    added: usize,
    scratch: &mut BTreeMap<ObjId, Object>,
) {
    let mut chain: Vec<ObjId> = vec![parent_id];
    let probe = at.min(slots.len().saturating_sub(1));
    if let Some(slot) = slots.get(probe) {
        for ancestor in &slot.ancestors {
            if *ancestor != parent_id && !chain.contains(ancestor) {
                chain.push(*ancestor);
            }
        }
    }
    let delta = i64::try_from(added).unwrap_or(0);
    for node_id in chain {
        let Some(mut node) = core.staged_dict(node_id, scratch) else {
            continue;
        };
        let current = node
            .get(b"Count")
            .map(|o| core.resolve(o))
            .and_then(|o| match o {
                Object::Integer(n) => Some(*n),
                _ => None,
            })
            .unwrap_or(0);
        node.insert(
            Name::from(b"Count"),
            Object::Integer(current.saturating_add(delta)),
        );
        scratch.insert(node_id, Object::Dict(node));
    }
}

/// The target's `/PageLabels` ranges and the source's, from the staged
/// catalog; `None` when the session has no catalog dictionary.
fn label_ranges(
    core: &SessionCore,
    source: &DocumentView<'_>,
    scratch: &BTreeMap<ObjId, Object>,
) -> Option<(
    ObjId,
    pdfcer_model::object::Dict,
    Vec<page_labels::Range>,
    Vec<page_labels::Range>,
)> {
    let catalog_id = core.catalog_id()?;
    let catalog = core.staged_dict(catalog_id, scratch)?;
    let target = catalog
        .get(b"PageLabels")
        .map(|t| page_labels::ranges(core, t))
        .unwrap_or_default();
    let source_ranges = source
        .graph()
        .catalog_dict()
        .and_then(|c| c.get(b"PageLabels"))
        .map(|t| page_labels::ranges(source.graph(), t))
        .unwrap_or_default();
    Some((catalog_id, catalog, target, source_ranges))
}

/// Write `ranges` as the staged catalog's `/PageLabels`, returning their
/// count; `0`, writing nothing, when empty.
fn write_label_tree(
    catalog_id: ObjId,
    mut catalog: pdfcer_model::object::Dict,
    ranges: &[page_labels::Range],
    scratch: &mut BTreeMap<ObjId, Object>,
) -> usize {
    if ranges.is_empty() {
        return 0;
    }
    catalog.insert(Name::from(b"PageLabels"), page_labels::tree(ranges));
    scratch.insert(catalog_id, Object::Dict(catalog));
    ranges.len()
}

/// Write the spliced `/PageLabels` tree ([`page_labels::splice`]) into the
/// staged catalog, returning its range count; `0`, writing nothing, when
/// neither document has a tree.
pub fn merge_page_labels(
    core: &SessionCore,
    source: &DocumentView<'_>,
    target_count: usize,
    source_count: usize,
    at: usize,
    scratch: &mut BTreeMap<ObjId, Object>,
) -> usize {
    let Some((catalog_id, catalog, target, source_ranges)) = label_ranges(core, source, scratch)
    else {
        return 0;
    };
    let spliced = page_labels::splice(&target, target_count, &source_ranges, source_count, at);
    write_label_tree(catalog_id, catalog, &spliced, scratch)
}

/// Where an insert's pages land and how many pages each document has.
#[derive(Debug, Clone, Copy)]
pub struct InsertLabelSpan<'a> {
    /// Source page indices that were copied, in order.
    pub source_pages: &'a [usize],
    /// Pages in the source document.
    pub source_count: usize,
    /// Pages in the target before the insert.
    pub target_count: usize,
    /// The target slot the pages land at.
    pub at: usize,
}

/// Write the `/PageLabels` tree an insert leaves ([`page_labels::inserted`])
/// into the staged catalog, returning its range count; `0`, writing
/// nothing, when the result is empty.
pub fn insert_page_labels(
    core: &SessionCore,
    source: &DocumentView<'_>,
    span: InsertLabelSpan<'_>,
    labels: InsertedPageLabels,
    scratch: &mut BTreeMap<ObjId, Object>,
) -> usize {
    let Some((catalog_id, catalog, target, source_ranges)) = label_ranges(core, source, scratch)
    else {
        return 0;
    };
    let ranges = page_labels::inserted(
        &target,
        span.target_count,
        &source_ranges,
        span.source_count,
        span.source_pages,
        span.at,
        labels,
    );
    write_label_tree(catalog_id, catalog, &ranges, scratch)
}
