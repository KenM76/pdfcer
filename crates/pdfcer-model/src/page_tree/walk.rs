//! The page-tree walk behind [`super::pages_in`] and
//! [`super::pages_tolerant`], and the sharing of inherited `/Resources`.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use super::{
    Inherited, MAX_PAGES, MAX_TREE_NODES, Page, PageTreeError, PageTreeRepair, is_pages_node,
    resolve_page, tolerant,
};
use crate::graph::ObjectGraph;
use crate::object::{Dict, ObjId, Object};

/// One `Arc` per resources dictionary met during a walk, so every page
/// inheriting the same `/Resources` shares one copy instead of holding its
/// own (a tree of 5,000 pages under one 50,000-entry dictionary was 250
/// million entries). Keyed by address: every dictionary is borrowed from
/// the graph for the whole walk.
#[derive(Default)]
pub(super) struct ResourceShare(HashMap<*const Dict, Arc<Dict>>);

impl ResourceShare {
    /// The page's `/Resources` (its own, else the inherited one), and
    /// whether it was absent and defaulted to empty (Table 30).
    pub(super) fn page_resources<G: ObjectGraph + ?Sized>(
        &mut self,
        doc: &G,
        page: &Dict,
        inherited: Option<&Object>,
    ) -> Result<(Arc<Dict>, bool), PageTreeError> {
        match page.get(b"Resources").or(inherited).map(|o| doc.resolve(o)) {
            Some(Object::Dict(d)) => {
                let shared = self.0.entry(std::ptr::from_ref(d));
                Ok((
                    Arc::clone(shared.or_insert_with(|| Arc::new(d.clone()))),
                    false,
                ))
            }
            None | Some(Object::Null) => Ok((Arc::new(Dict::new()), true)),
            Some(_) => Err(PageTreeError::BadResources),
        }
    }

    /// The shared copy of `resources` when it resolves to a dictionary.
    pub(super) fn dict_of<G: ObjectGraph + ?Sized>(
        &mut self,
        doc: &G,
        resources: Option<&Object>,
    ) -> Option<Arc<Dict>> {
        let d = doc.resolve(resources?).as_dict()?;
        let shared = self.0.entry(std::ptr::from_ref(d));
        Some(Arc::clone(shared.or_insert_with(|| Arc::new(d.clone()))))
    }
}

/// The walk's accumulators. `repairs` is `Some` only for [`pages_tolerant`].
pub(super) struct Walk<'r> {
    pub(super) visited: HashSet<ObjId>,
    pub(super) out: Vec<Page>,
    pub(super) repairs: Option<&'r mut Vec<PageTreeRepair>>,
    pub(super) resources: ResourceShare,
}

/// One `Pages` node being walked: its `Kids`, the next one to visit, and
/// what it passes down.
struct Frame<'a> {
    kids: &'a [Object],
    next: usize,
    inherited: Inherited<'a>,
}

/// Enter `node`: layer its own inheritable entries over what came down
/// (values stay raw here; leaves resolve them, module docs) and find its
/// `Kids`.
fn enter<'a, G: ObjectGraph + ?Sized>(
    doc: &'a G,
    node: &'a Dict,
    inherited: &Inherited<'a>,
) -> Result<Frame<'a>, PageTreeError> {
    let inherited = Inherited {
        resources: node.get(b"Resources").or(inherited.resources),
        media_box: node.get(b"MediaBox").or(inherited.media_box),
        crop_box: node.get(b"CropBox").or(inherited.crop_box),
        rotate: node.get(b"Rotate").or(inherited.rotate),
    };
    let kids = node
        .get(b"Kids")
        .map(|o| doc.resolve(o))
        .and_then(Object::as_array)
        .ok_or(PageTreeError::NoPageTreeRoot)?;
    Ok(Frame {
        kids,
        next: 0,
        inherited,
    })
}

/// Top-down walk (see module docs for why top-down), in document order.
///
/// Iterative, with an explicit stack: ISO 32000-2 §7.7.3 sets no depth
/// limit, and a legitimate tree a million levels deep must not overflow
/// the call stack. What stops a hostile tree is the cycle guard (each
/// object is visited once), [`MAX_TREE_NODES`] and [`MAX_PAGES`].
///
/// An error from one kid (or from entering it) ends the walk, unless the
/// walk is tolerant and the error [`tolerant::is_skippable`]: then that
/// kid is recorded as skipped in the frame that named it and the walk
/// goes on with its next sibling.
pub(super) fn walk<'a, G: ObjectGraph + ?Sized>(
    doc: &'a G,
    root: &'a Dict,
    acc: &mut Walk<'_>,
) -> Result<(), PageTreeError> {
    if !is_pages_node(doc, root) {
        // A root that is itself a Page (malformed: a root must be a Pages
        // node); [`pages_tolerant`] reads it as a one-page tree.
        return Err(PageTreeError::BadKid(ObjId::new(0, 0)));
    }
    let mut stack = vec![enter(doc, root, &Inherited::default())?];
    while let Some(frame) = stack.last_mut() {
        let Some(kid) = frame.kids.get(frame.next) else {
            stack.pop();
            continue;
        };
        frame.next += 1;
        let inherited = frame.inherited.clone();
        match visit_kid(doc, kid, &inherited, acc) {
            Ok(Some(child)) => stack.push(child),
            Ok(None) => {}
            Err(error) if acc.repairs.is_some() && tolerant::is_skippable(&error) => {
                if let Some(repairs) = acc.repairs.as_deref_mut() {
                    let kid = kid.as_reference();
                    repairs.push(PageTreeRepair::KidSkipped { kid, error });
                }
            }
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

/// One `Kids` element: the frame to descend into for a node, or `None`
/// once a leaf is resolved into `acc.out`.
fn visit_kid<'a, G: ObjectGraph + ?Sized>(
    doc: &'a G,
    kid: &'a Object,
    inherited: &Inherited<'a>,
    acc: &mut Walk<'_>,
) -> Result<Option<Frame<'a>>, PageTreeError> {
    // Kids "shall only be page objects or other page tree nodes",
    // referenced indirectly (Table 29).
    let Some(kid_id) = kid.as_reference() else {
        return Err(PageTreeError::BadKid(ObjId::new(0, 0)));
    };
    if !acc.visited.insert(kid_id) {
        return Err(PageTreeError::Cycle(kid_id));
    }
    if acc.visited.len() > MAX_TREE_NODES {
        return Err(PageTreeError::TooManyNodes);
    }
    let Some(kid_dict) = doc.resolve(kid).as_dict() else {
        return Err(PageTreeError::BadKid(kid_id));
    };
    if is_pages_node(doc, kid_dict) {
        return enter(doc, kid_dict, inherited).map(Some);
    }
    if acc.out.len() >= MAX_PAGES {
        return Err(PageTreeError::TooManyPages);
    }
    let lenient = acc.repairs.as_deref_mut();
    let page = resolve_page(doc, kid_id, kid_dict, inherited, &mut acc.resources, lenient)?;
    acc.out.push(page);
    Ok(None)
}
