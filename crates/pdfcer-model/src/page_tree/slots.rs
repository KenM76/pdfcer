//! [`page_slots`]: where each page lives in the tree, for structural edits.

use std::collections::HashSet;

use super::{MAX_PAGES, MAX_TREE_DEPTH, PageTreeError, is_pages_node};
use crate::graph::ObjectGraph;
use crate::object::{Dict, ObjId, Object};

/// One page's **structural** position in the tree: which node holds it,
/// where in that node's `Kids`, and what its ancestors are.
///
/// [`Page`](super::Page) answers *"what does this page look like?"*; this answers
/// *"where does this page live?"*, which is the only question a
/// structural operation asks. Splitting them keeps the renderer's type
/// free of bookkeeping it has no use for, and keeps this type free of
/// the expensive attribute resolution a delete does not need.
///
/// `inherited` carries the **raw, unresolved** values an ancestor
/// supplies for the four inheritable attributes (§7.7.3.4), and it is
/// the reason this type is worth building at all. When a page moves to a
/// different parent — a reorder across nodes, an extract into a fresh
/// document — the attributes it used to inherit may no longer reach it.
/// Writing the *raw* value back onto the page (usually a single
/// reference) preserves rendering exactly, whereas writing a *resolved*
/// value would inline an entire resource dictionary and change bytes far
/// beyond the edit.
#[derive(Debug, Clone)]
pub struct PageSlot {
    /// The page object's identity.
    pub id: ObjId,
    /// The `Pages` node whose `Kids` array holds this page, if the walk
    /// reached that node by reference (it always does in a well-formed
    /// file — Table 29 requires `Kids` elements to be indirect).
    pub parent: Option<ObjId>,
    /// This page's index within `parent`'s `Kids` array.
    pub index_in_parent: usize,
    /// Every ancestor `Pages` node, **root first**, excluding the page
    /// itself. A delete must decrement `/Count` on all of them.
    pub ancestors: Vec<ObjId>,
    /// What the ancestors supply for the four inheritable attributes,
    /// unresolved. `None` for an attribute no ancestor sets.
    pub inherited: InheritedRaw,
}

/// The raw inheritable-attribute values an ancestor chain supplies
/// (§7.7.3.4 — exactly four attributes; see the module docs).
///
/// Deliberately **not** merged with the page's own entries: the whole
/// point is to know what would be *lost* if the page left this chain.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InheritedRaw {
    /// Nearest ancestor `/Resources`.
    pub resources: Option<Object>,
    /// Nearest ancestor `/MediaBox`.
    pub media_box: Option<Object>,
    /// Nearest ancestor `/CropBox`.
    pub crop_box: Option<Object>,
    /// Nearest ancestor `/Rotate`.
    pub rotate: Option<Object>,
}

impl InheritedRaw {
    /// The `(key, value)` pairs a page would need written onto it to
    /// keep these attributes after leaving this ancestor chain.
    ///
    /// Only entries the page does not already carry itself are
    /// returned, because a page's own entry always wins (§7.7.3.4) and
    /// restating it would modify an object pdfcer was not asked to
    /// modify (§5).
    #[must_use]
    pub fn materialize_for(&self, page: &Dict) -> Vec<(&'static [u8], Object)> {
        let mut out = Vec::new();
        for (key, value) in [
            (&b"Resources"[..], &self.resources),
            (&b"MediaBox"[..], &self.media_box),
            (&b"CropBox"[..], &self.crop_box),
            (&b"Rotate"[..], &self.rotate),
        ] {
            // `contains_key` collapses a null-valued entry to absent
            // (§7.3.7), which is the right test: a page carrying
            // `/Rotate null` inherits, exactly as one with no entry does.
            if let Some(v) = value
                && !page.contains_key(key)
            {
                out.push((key, v.clone()));
            }
        }
        out
    }
}

/// Walk the page tree recording each page's **structural position**
/// rather than its resolved appearance.
///
/// Same traversal, same guards, same tolerance as [`pages_in`](super::pages_in) — and
/// deliberately a separate function rather than an extra field on
/// [`Page`](super::Page), because resolving `Resources`/`MediaBox` can *fail* for a
/// damaged file (`MissingRequired`) and a structural operation should
/// not be blocked by an attribute it never reads. A page with no
/// `MediaBox` anywhere is still a page that can be deleted.
///
/// # Errors
///
/// [`PageTreeError`] — structural damage or a guard violation. Notably
/// **not** [`PageTreeError::MissingRequired`], which this walk cannot
/// produce.
pub fn page_slots<G: ObjectGraph + ?Sized>(graph: &G) -> Result<Vec<PageSlot>, PageTreeError> {
    let catalog = graph.catalog_dict().ok_or(PageTreeError::NoPageTreeRoot)?;
    let root_id = catalog
        .get(b"Pages")
        .and_then(Object::as_reference)
        .ok_or(PageTreeError::NoPageTreeRoot)?;
    let root = graph
        .resolved(root_id)
        .as_dict()
        .ok_or(PageTreeError::NoPageTreeRoot)?;

    let mut out = Vec::new();
    let mut visited: HashSet<ObjId> = [root_id].into_iter().collect();
    walk_slots(
        graph,
        root_id,
        root,
        &InheritedRaw::default(),
        &[],
        0,
        &mut visited,
        &mut out,
    )?;
    Ok(out)
}

/// Recursive half of [`page_slots`].
#[allow(clippy::too_many_arguments)] // every argument is walk state; a
// struct here would only rename the same eight values.
fn walk_slots<G: ObjectGraph + ?Sized>(
    graph: &G,
    node_id: ObjId,
    node: &Dict,
    inherited: &InheritedRaw,
    ancestors: &[ObjId],
    depth: usize,
    visited: &mut HashSet<ObjId>,
    out: &mut Vec<PageSlot>,
) -> Result<(), PageTreeError> {
    if depth > MAX_TREE_DEPTH {
        return Err(PageTreeError::TooDeep);
    }
    let here = InheritedRaw {
        resources: node
            .get(b"Resources")
            .cloned()
            .or_else(|| inherited.resources.clone()),
        media_box: node
            .get(b"MediaBox")
            .cloned()
            .or_else(|| inherited.media_box.clone()),
        crop_box: node
            .get(b"CropBox")
            .cloned()
            .or_else(|| inherited.crop_box.clone()),
        rotate: node
            .get(b"Rotate")
            .cloned()
            .or_else(|| inherited.rotate.clone()),
    };
    let mut chain = ancestors.to_vec();
    chain.push(node_id);

    let Some(kids) = node
        .get(b"Kids")
        .map(|o| graph.resolve(o))
        .and_then(Object::as_array)
    else {
        return Err(PageTreeError::NoPageTreeRoot);
    };

    for (index, kid) in kids.iter().enumerate() {
        let Some(kid_id) = kid.as_reference() else {
            return Err(PageTreeError::BadKid(ObjId::new(0, 0)));
        };
        if !visited.insert(kid_id) {
            return Err(PageTreeError::Cycle(kid_id));
        }
        let Some(kid_dict) = graph.resolved(kid_id).as_dict() else {
            return Err(PageTreeError::BadKid(kid_id));
        };
        if is_pages_node(graph, kid_dict) {
            walk_slots(
                graph,
                kid_id,
                kid_dict,
                &here,
                &chain,
                depth + 1,
                visited,
                out,
            )?;
        } else {
            if out.len() >= MAX_PAGES {
                return Err(PageTreeError::TooManyPages);
            }
            out.push(PageSlot {
                id: kid_id,
                parent: Some(node_id),
                index_in_parent: index,
                ancestors: chain.clone(),
                inherited: here.clone(),
            });
        }
    }
    Ok(())
}
