//! Resource-dictionary bindings shared by the object verbs and the text
//! verbs: where a resource is written, and the free names to bind it under.

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};

/// Bind `key` to `bind` in the owner's `/Resources /<category>`, written at the
/// innermost indirect level. Returns the objects to write and whether the
/// patched dictionary may be shared with another owner.
#[doc(hidden)]
pub fn bind_resource<G: ObjectGraph + ?Sized>(
    graph: &G,
    owner_id: ObjId,
    may_inherit: bool,
    category: &[u8],
    key: &[u8],
    bind: Object,
) -> (Vec<(ObjId, Object)>, bool) {
    patch_resource(graph, owner_id, may_inherit, category, |entries| {
        entries.insert(Name(key.to_vec()), bind);
    })
}

/// [`bind_resource`] with any change `patch` makes to the category's
/// dictionary, written where `bind_resource` writes it.
#[doc(hidden)]
pub fn patch_resource<G: ObjectGraph + ?Sized>(
    graph: &G,
    owner_id: ObjId,
    may_inherit: bool,
    category: &[u8],
    patch: impl FnOnce(&mut Dict),
) -> (Vec<(ObjId, Object)>, bool) {
    let mut out: Vec<(ObjId, Object)> = Vec::new();
    let holder = resource_holder(graph, owner_id, may_inherit);
    // A form XObject owner is a STREAM; its dictionary is the owner. Reading
    // it as absent would return a bare `/Resources` as the form's whole
    // dictionary, dropping `/BBox`, `/Matrix` and every existing resource.
    let owner = match graph.value(holder) {
        Some(Object::Dict(d)) => d.clone(),
        Some(Object::Stream(s)) => s.dict.clone(),
        _ => Dict::new(),
    };

    let (res_ref, mut resources) = dict_entry(graph, owner.get(b"Resources"));
    let (cat_ref, mut entries) = dict_entry(graph, resources.get(category));
    patch(&mut entries);

    let shared = res_ref.is_some() || cat_ref.is_some() || holder != owner_id;

    if let Some(fid) = cat_ref {
        out.push((fid, Object::Dict(entries)));
        return (out, shared);
    }
    resources.insert(Name(category.to_vec()), Object::Dict(entries));
    if let Some(rid) = res_ref {
        out.push((rid, Object::Dict(resources)));
        return (out, shared);
    }
    let mut owner = owner;
    owner.insert(Name::from(b"Resources"), Object::Dict(resources));
    out.push((holder, Object::Dict(owner)));
    (out, shared)
}

/// The object holding the `/Resources` that `owner_id` uses: itself, or with
/// `may_inherit` the nearest `/Parent` that has one, else `owner_id` (where
/// creating a direct `/Resources` shadows nothing).
fn resource_holder<G: ObjectGraph + ?Sized>(
    graph: &G,
    owner_id: ObjId,
    may_inherit: bool,
) -> ObjId {
    if !may_inherit {
        return owner_id;
    }
    let mut cursor = owner_id;
    for _ in 0..pdfcer_annot::outline::MAX_OUTLINE_DEPTH {
        let Some(Object::Dict(d)) = graph.value(cursor) else {
            break;
        };
        if d.get(b"Resources").is_some() {
            return cursor;
        }
        match d.get(b"Parent") {
            Some(Object::Reference(r)) if *r != cursor => cursor = *r,
            _ => break,
        }
    }
    owner_id
}

/// A dictionary-valued entry: the object holding it when indirect, and its
/// value. One that does not resolve to a dictionary reads as ABSENT, not an
/// error, matching `outline_root` on a damaged `/Outlines`: refusing an edit
/// because a broken file carries `/Resources 7` is the worse outcome.
fn dict_entry<G: ObjectGraph + ?Sized>(
    graph: &G,
    value: Option<&Object>,
) -> (Option<ObjId>, Dict) {
    match value {
        Some(Object::Reference(r)) => match graph.value(*r) {
            Some(Object::Dict(d)) => (Some(*r), d.clone()),
            _ => (Some(*r), Dict::new()),
        },
        Some(Object::Dict(d)) => (None, d.clone()),
        _ => (None, Dict::new()),
    }
}

/// `{prefix}{n}` for the least `n >= 1` not in `resources`' `category`.
#[doc(hidden)]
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

/// The `/ExtGState` named `name` in a page's resources.
#[doc(hidden)]
#[must_use]
pub fn ext_gstate<G: ObjectGraph + ?Sized>(
    graph: &G,
    resources: &Dict,
    name: &[u8],
) -> Option<Dict> {
    let table = graph
        .resolve(resources.get(b"ExtGState")?)
        .as_dict()?
        .clone();
    graph.resolve(table.get(name)?).as_dict().cloned()
}
