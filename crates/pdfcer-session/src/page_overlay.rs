//! Page-resource and overlay helpers shared by every verb that burns content
//! onto a page (ISO 32000-1 §7.7.3.4 inherited resources, §7.8.2 contents).

use std::collections::BTreeSet;

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree::{self, PageSlot};

use crate::history::ObjectWrite;
use crate::session::SessionCore;

/// The `/Resources` in effect for a page: its own, or the nearest ancestor's,
/// cloned. Empty when none is found.
#[must_use]
pub fn effective_resources(core: &SessionCore, page_id: ObjId, slots: &[PageSlot]) -> Dict {
    let mut chain = vec![page_id];
    if let Some(slot) = slots.iter().find(|s| s.id == page_id) {
        chain.extend(slot.ancestors.iter().copied());
    }
    for id in chain {
        if let Some(dict) = core.resolved(id).as_dict()
            && let Some(res) = dict
                .get(b"Resources")
                .map(|o| core.resolve(o))
                .and_then(Object::as_dict)
        {
            return res.clone();
        }
    }
    Dict::new()
}

/// An `/XObject` resource name not already in use on `page_id`.
///
/// ISO 32000-1 §7.8.3: *"The scope of a resource name shall be local to a
/// particular content stream"* — but a page's `/Contents` streams share ONE
/// resource dictionary, so a name already used by the page's existing content
/// would collide with the new image. The **effective** resources are
/// consulted, not just the page's own, because §7.7.3.4 lets a page inherit
/// them from an ancestor.
///
/// The `pdfceIm` prefix makes pdfcer-authored resources identifiable in a
/// saved file, which lets a later Pass, or a human reading the PDF, tell them
/// from the producer's.
#[must_use]
pub fn free_xobject_name(core: &SessionCore, page_id: ObjId, slots: &[PageSlot]) -> Vec<u8> {
    let existing = core
        .value(page_id)
        .and_then(Object::as_dict)
        .and_then(|p| p.get(b"Resources"))
        .map(|o| core.resolve(o))
        .and_then(|o| o.as_dict().cloned())
        .unwrap_or_else(|| effective_resources(core, page_id, slots));
    let xobj = existing
        .get(b"XObject")
        .map(|o| core.resolve(o))
        .and_then(|o| o.as_dict().cloned())
        .unwrap_or_default();
    for n in 1u32.. {
        let candidate = format!("pdfceIm{n}").into_bytes();
        if xobj.get(candidate.as_slice()).is_none() {
            return candidate;
        }
    }
    // `1u32..` is not empty, so this is unreachable; returning a
    // deterministic name is still better than a panic if it ever were.
    b"pdfceIm".to_vec()
}

/// A `/Resources /<category>` name free on `page_id` (own or inherited
/// resources) and not in `taken`: `{prefix}{n}` for the least `n >= 1`.
#[must_use]
pub fn free_page_resource_name(
    core: &SessionCore,
    page_id: ObjId,
    slots: &[PageSlot],
    category: &[u8],
    prefix: &str,
    taken: &BTreeSet<Vec<u8>>,
) -> Vec<u8> {
    let existing = core
        .value(page_id)
        .and_then(Object::as_dict)
        .and_then(|p| p.get(b"Resources"))
        .map(|o| core.resolve(o))
        .and_then(|o| o.as_dict().cloned())
        .unwrap_or_else(|| effective_resources(core, page_id, slots));
    let present = existing
        .get(category)
        .map(|o| core.resolve(o))
        .and_then(|o| o.as_dict().cloned())
        .unwrap_or_default();
    for n in 1u32.. {
        let candidate = format!("{prefix}{n}").into_bytes();
        if present.get(candidate.as_slice()).is_none() && !taken.contains(&candidate) {
            return candidate;
        }
    }
    prefix.as_bytes().to_vec()
}

/// Append an overlay stream to a page's `/Contents`, mutating `updated` in
/// place so sibling page mutations compose into one write. `wrap` is the
/// command's wrapper pair, allocated on first need. `None` when object
/// numbers are exhausted.
pub fn append_page_content(
    core: &mut SessionCore,
    updated: &mut Dict,
    overlay_id: ObjId,
    wrap: &mut Option<page_tree::WrapStreams>,
    objects: &mut Vec<ObjectWrite>,
) -> Option<()> {
    let plan = page_tree::plan_overlay_append(&core.view(), updated.get(b"Contents"));
    let contents = core.finish_overlay(&plan, overlay_id, wrap, objects)?;
    updated.insert(Name::from(b"Contents"), contents);
    Some(())
}

/// Add form-XObject resources to a page's `/Resources /XObject`, mutating
/// `updated` in place and materializing inherited `/Resources` onto the page
/// so the addition never shadows them.
pub fn add_page_xobjects(
    core: &SessionCore,
    updated: &mut Dict,
    page_id: ObjId,
    xobjects: &[(Vec<u8>, ObjId)],
    slots: &[PageSlot],
) {
    let mut resources = updated
        .get(b"Resources")
        .and_then(Object::as_dict)
        .cloned()
        .unwrap_or_else(|| effective_resources(core, page_id, slots));
    // §7.3.10: `/XObject` may be indirect; an unresolved read would rebuild it
    // empty and drop every existing image and form.
    let mut xobj = resources
        .get(b"XObject")
        .map(|o| core.resolve(o).clone())
        .and_then(|o| o.as_dict().cloned())
        .unwrap_or_default();
    for (name, id) in xobjects {
        xobj.insert(Name(name.clone()), Object::Reference(*id));
    }
    resources.insert(Name::from(b"XObject"), Object::Dict(xobj));
    updated.insert(Name::from(b"Resources"), Object::Dict(resources));
}

/// Put `name -> value` in `resources`' `category` sub-dictionary, copying an
/// indirect one (ISO 32000-1 §7.3.10) inline.
pub fn put_resource(
    core: &SessionCore,
    resources: &mut Dict,
    category: &[u8],
    name: &[u8],
    value: Object,
) {
    let mut sub = resources
        .get(category)
        .map(|o| core.resolve(o).clone())
        .and_then(|o| o.as_dict().cloned())
        .unwrap_or_default();
    sub.insert(Name(name.to_vec()), value);
    resources.insert(Name(category.to_vec()), Object::Dict(sub));
}

/// `{prefix}{n}` for the least `n >= 1` not in `resources`' `category`.
#[must_use]
pub fn free_name_in<G: ObjectGraph + ?Sized>(
    graph: &G,
    resources: &Dict,
    category: &[u8],
    prefix: &str,
) -> Vec<u8> {
    let present = resources
        .get(category)
        .map(|o| graph.resolve(o))
        .and_then(|o| o.as_dict().cloned())
        .unwrap_or_default();
    (1u32..)
        .map(|n| format!("{prefix}{n}").into_bytes())
        .find(|c| present.get(c.as_slice()).is_none())
        .unwrap_or_default()
}
