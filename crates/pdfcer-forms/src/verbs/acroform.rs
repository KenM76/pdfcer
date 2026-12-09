//! Read-modify-write of the catalog's `/AcroForm` as one command's writes.

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::session::SessionCore;

use super::FormEditError;

/// Read-modify-write the catalog's `/AcroForm`, wherever it lives.
///
/// # Why one closure rather than one write per job
///
/// Two whole-dictionary writes to the same object inside ONE command do
/// not compose: each is computed from the pre-command state, so the second
/// silently discards the first. A paste needs to touch `/Fields`, `/DR`,
/// `/CO` and `/SigFlags` at once, so the branch that answers *"is the
/// `/AcroForm` inline or indirect?"* is factored out here and every job
/// runs inside one patch.
pub fn acroform_write(
    core: &SessionCore,
    patch: &mut dyn FnMut(&mut Dict),
) -> Result<Vec<ObjectWrite>, FormEditError> {
    let (main, held) = acroform_write_parts(core, patch)?;
    Ok(std::iter::once(main).chain(held).collect())
}

/// [`acroform_write`] split into the write to the object holding
/// the `/AcroForm` (the form itself, or the catalog when it is inline)
/// and the writes to any indirect `/Fields`, `/CO`, `/DR` or `/DR /Font`
/// the patch changed.
///
/// The patch sees those entries resolved, as direct values; each is then
/// written back to its own object and the reference restored (§7.3.10
/// lets any of them be indirect, and another dictionary may share it).
/// Replacing the reference with the patched copy would drop everything
/// the patch did not re-add: every existing field, every `/DR` font.
pub fn acroform_write_parts(
    core: &SessionCore,
    patch: &mut dyn FnMut(&mut Dict),
) -> Result<(ObjectWrite, Vec<ObjectWrite>), FormEditError> {
    let graph = core;
    let catalog_id = graph.catalog_id().ok_or(FormEditError::NotADictionary {
        id: ObjId::new(0, 0),
        key: "Root",
    })?;
    let catalog = graph
        .resolved(catalog_id)
        .as_dict()
        .ok_or(FormEditError::NotADictionary {
            id: catalog_id,
            key: "AcroForm",
        })?
        .clone();
    let existing = catalog.get(b"AcroForm").cloned();
    let (af_id, mut af) = match existing {
        Some(Object::Reference(af_id)) => {
            let af = graph
                .resolved(af_id)
                .as_dict()
                .ok_or(FormEditError::NotADictionary {
                    id: af_id,
                    key: "AcroForm",
                })?
                .clone();
            (Some(af_id), af)
        }
        Some(Object::Dict(d)) => (None, d),
        _ => (None, Dict::new()),
    };

    let fields = inline_held(graph, &mut af, b"Fields");
    let co = inline_held(graph, &mut af, b"CO");
    let dr = inline_held(graph, &mut af, b"DR");
    let font = match af.get(b"DR") {
        Some(Object::Dict(d)) => {
            let mut d = d.clone();
            let held = inline_held(graph, &mut d, b"Font");
            af.insert(Name::from(b"DR"), Object::Dict(d));
            held
        }
        _ => None,
    };

    patch(&mut af);

    // Innermost first, so `/DR` is compared with its `/Font` reference
    // already restored.
    let mut held_writes = Vec::new();
    if let Some(h) = font
        && let Some(Object::Dict(mut d)) = af.get(b"DR").cloned()
    {
        restore_held(core, &mut d, b"Font", h, &mut held_writes);
        af.insert(Name::from(b"DR"), Object::Dict(d));
    }
    for (key, h) in [(&b"DR"[..], dr), (&b"CO"[..], co), (&b"Fields"[..], fields)] {
        if let Some(h) = h {
            restore_held(core, &mut af, key, h, &mut held_writes);
        }
    }

    let main = match af_id {
        Some(af_id) => ObjectWrite {
            id: af_id,
            before: core.state.get(&af_id).cloned(),
            after: Some(Object::Dict(af)),
        },
        None => {
            let mut cat = catalog;
            cat.insert(Name::from(b"AcroForm"), Object::Dict(af));
            ObjectWrite {
                id: catalog_id,
                before: core.state.get(&catalog_id).cloned(),
                after: Some(Object::Dict(cat)),
            }
        }
    };
    Ok((main, held_writes))
}

/// Put `held` back behind its reference at `key`, writing its object when
/// the patch changed it. An entry the patch removed stays removed.
fn restore_held(
    core: &SessionCore,
    dict: &mut Dict,
    key: &[u8],
    held: Held,
    writes: &mut Vec<ObjectWrite>,
) {
    let Some(now) = dict.get(key) else {
        return;
    };
    if *now != held.original {
        writes.push(ObjectWrite {
            id: held.id,
            before: core.state.get(&held.id).cloned(),
            after: Some(now.clone()),
        });
    }
    dict.insert(Name::from(key), Object::Reference(held.id));
}

/// An indirect dictionary or array entry, resolved for a patch.
struct Held {
    id: ObjId,
    original: Object,
}

/// Replace a reference at `key` with the dictionary or array it points to,
/// returning what `restore_held` needs to put it back.
fn inline_held<G: ObjectGraph + ?Sized>(graph: &G, dict: &mut Dict, key: &[u8]) -> Option<Held> {
    let Some(Object::Reference(id)) = dict.get(key) else {
        return None;
    };
    let id = *id;
    let original = graph.resolved(id).clone();
    if !matches!(original, Object::Dict(_) | Object::Array(_)) {
        return None;
    }
    dict.insert(Name::from(key), original.clone());
    Some(Held { id, original })
}
