//! The page-tree walk behind [`super::pages_in`] and
//! [`super::pages_tolerant`], and the sharing of inherited `/Resources`.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use super::{
    Inherited, MAX_PAGES, MAX_TREE_DEPTH, Page, PageTreeError, PageTreeRepair, is_pages_node,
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
}

/// The walk's accumulators. `repairs` is `Some` only for [`pages_tolerant`].
pub(super) struct Walk<'r> {
    pub(super) visited: HashSet<ObjId>,
    pub(super) out: Vec<Page>,
    pub(super) repairs: Option<&'r mut Vec<PageTreeRepair>>,
    pub(super) resources: ResourceShare,
}

/// Recursive top-down walk (see module docs for why top-down).
pub(super) fn walk<'a, G: ObjectGraph + ?Sized>(
    doc: &'a G,
    node: &'a Dict,
    inherited: Inherited<'a>,
    depth: usize,
    acc: &mut Walk<'_>,
) -> Result<(), PageTreeError> {
    if depth > MAX_TREE_DEPTH {
        return Err(PageTreeError::TooDeep);
    }
    // Layer this node's own inheritable entries over what came down.
    // Values stay raw here; leaves resolve them (module docs).
    let inherited = Inherited {
        resources: node.get(b"Resources").or(inherited.resources),
        media_box: node.get(b"MediaBox").or(inherited.media_box),
        crop_box: node.get(b"CropBox").or(inherited.crop_box),
        rotate: node.get(b"Rotate").or(inherited.rotate),
    };
    if !is_pages_node(doc, node) {
        // A root that is itself a Page (malformed: a root must be a Pages
        // node); [`pages_tolerant`] reads it as a one-page tree.
        return Err(PageTreeError::BadKid(ObjId::new(0, 0)));
    }
    let kids = node
        .get(b"Kids")
        .map(|o| doc.resolve(o))
        .and_then(Object::as_array)
        .ok_or(PageTreeError::NoPageTreeRoot)?;
    for kid in kids {
        match walk_kid(doc, kid, &inherited, depth, acc) {
            Err(error) if acc.repairs.is_some() && tolerant::is_skippable(&error) => {
                let kid = kid.as_reference();
                if let Some(repairs) = acc.repairs.as_deref_mut() {
                    repairs.push(PageTreeRepair::KidSkipped { kid, error });
                }
            }
            other => other?,
        }
    }
    Ok(())
}

/// One `Kids` element: recurse into a node, or resolve a leaf.
fn walk_kid<'a, G: ObjectGraph + ?Sized>(
    doc: &'a G,
    kid: &'a Object,
    inherited: &Inherited<'a>,
    depth: usize,
    acc: &mut Walk<'_>,
) -> Result<(), PageTreeError> {
    // Kids "shall only be page objects or other page tree nodes",
    // referenced indirectly (Table 29).
    let Some(kid_id) = kid.as_reference() else {
        return Err(PageTreeError::BadKid(ObjId::new(0, 0)));
    };
    if !acc.visited.insert(kid_id) {
        return Err(PageTreeError::Cycle(kid_id));
    }
    let Some(kid_dict) = doc.resolve(kid).as_dict() else {
        return Err(PageTreeError::BadKid(kid_id));
    };
    if is_pages_node(doc, kid_dict) {
        return walk(doc, kid_dict, inherited.clone(), depth + 1, acc);
    }
    if acc.out.len() >= MAX_PAGES {
        return Err(PageTreeError::TooManyPages);
    }
    let page = resolve_page(doc, kid_id, kid_dict, inherited, &mut acc.resources)?;
    acc.out.push(page);
    Ok(())
}
