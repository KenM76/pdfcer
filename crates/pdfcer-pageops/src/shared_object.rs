//! Viewports, annotations and article beads (and the arrays holding them) that a page scale
//! shares with pages it does not scale: they are copied for the scaled page
//! so the unscaled page's own objects stay as they were.

use std::collections::HashSet;

use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree::Page;
use pdfcer_session::carry::{Strip, clone_then_patch};
use pdfcer_session::clip::Closure;
use pdfcer_session::session::SessionCore;

use crate::shared_measure::flatten;

/// Keys that must be unique to one annotation, so a copy does not carry them.
const ANNOT_UNIQUE: [&[u8]; 2] = [b"StructParent", b"NM"];

/// Keys that link an annotation to another one; a copy would leave the other
/// side pointing at the original.
const ANNOT_LINKS: [&[u8]; 3] = [b"Popup", b"IRT", b"Parent"];

/// The indirect `/VP`, `/Annots` and `/B` arrays of `page`, and the indirect
/// viewports, annotations and beads in them.
pub(crate) fn page_objects(core: &SessionCore, page: &Page) -> Vec<ObjId> {
    let Some(Object::Dict(dict)) = core.value(page.id) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for key in [&b"VP"[..], b"Annots", b"B"] {
        let Some(held) = dict.get(key) else { continue };
        let array = match held {
            Object::Reference(r) => {
                out.push(*r);
                core.value(*r)
            }
            direct => Some(direct),
        };
        if let Some(Object::Array(items)) = array {
            out.extend(items.iter().filter_map(Object::as_reference));
        }
    }
    out
}

/// The objects of [`page_objects`] for every page outside `targets`.
pub(crate) fn outside_objects(
    core: &SessionCore,
    pages: &[Page],
    targets: &[usize],
) -> HashSet<ObjId> {
    pages
        .iter()
        .enumerate()
        .filter(|(i, _)| !targets.contains(i))
        .flat_map(|(_, page)| page_objects(core, page))
        .collect()
}

/// Whether `dict` is tied to another annotation or a form field (`/Popup`,
/// `/IRT`, `/Parent`, a pop-up or widget), which a copy cannot keep intact.
pub(crate) fn is_linked_annotation(dict: &Dict) -> bool {
    ANNOT_LINKS.iter().any(|k| dict.get(k).is_some())
        || dict
            .get(b"Subtype")
            .and_then(Object::as_name)
            .is_some_and(|n| matches!(n.as_bytes(), b"Popup" | b"Widget"))
}

fn has_reference(o: &Object) -> bool {
    match o {
        Object::Reference(_) => true,
        Object::Array(items) => items.iter().any(has_reference),
        Object::Dict(d) => d.iter().any(|(_, v)| has_reference(v)),
        _ => false,
    }
}

/// A copy of `src`: direct values cloned through the session's one carry,
/// values that hold references (appearance streams, a measure) kept as the
/// same references, `strip_keys` dropped and `patch` entries set.
fn copy_dict(
    core: &SessionCore,
    src: &Dict,
    strip_keys: &[&[u8]],
    patch: Vec<(Name, Object)>,
) -> Option<Dict> {
    let mut direct = Dict::new();
    let mut kept = patch;
    for (key, value) in src.iter() {
        if strip_keys.contains(&key.as_bytes()) || kept.iter().any(|(k, _)| k == key) {
            continue;
        }
        if has_reference(value) {
            kept.push((key.clone(), value.clone()));
        } else {
            direct.insert(key.clone(), flatten(core, value, 0));
        }
    }
    let strip: Vec<(&[u8], Strip)> = strip_keys.iter().map(|k| (*k, Strip::Silent)).collect();
    let view = core.view();
    let mut closure = Closure::new(&view);
    clone_then_patch(&direct, &mut closure, &strip, kept).ok()
}

/// The copy of annotation `src` that belongs on page `page`.
pub(crate) fn copy_annotation(core: &SessionCore, src: &Dict, page: ObjId) -> Option<Dict> {
    copy_dict(
        core,
        src,
        &ANNOT_UNIQUE,
        vec![(Name::from(b"P"), Object::Reference(page))],
    )
}

/// The copy of viewport `src`; its `/Measure` stays the same reference.
pub(crate) fn copy_viewport(core: &SessionCore, src: &Dict) -> Option<Dict> {
    copy_dict(core, src, &[], Vec::new())
}

/// `dict` with its `/IRT` and, for a pop-up, `/Parent` moved from a key of
/// `remap` to its value; `None` when neither names one. The second is how
/// many links moved.
pub(crate) fn repoint_links(
    dict: &Dict,
    remap: &std::collections::HashMap<ObjId, ObjId>,
) -> Option<(Dict, usize)> {
    let is_popup = dict
        .get(b"Subtype")
        .and_then(Object::as_name)
        .is_some_and(|n| n.as_bytes() == b"Popup");
    let mut out = dict.clone();
    let mut moved = 0;
    for key in [&b"IRT"[..], b"Parent"] {
        if key == b"Parent" && !is_popup {
            continue;
        }
        let to = dict
            .get(key)
            .and_then(Object::as_reference)
            .and_then(|r| remap.get(&r));
        if let Some(to) = to {
            out.insert(Name::from(key), Object::Reference(*to));
            moved += 1;
        }
    }
    (moved > 0).then_some((out, moved))
}
