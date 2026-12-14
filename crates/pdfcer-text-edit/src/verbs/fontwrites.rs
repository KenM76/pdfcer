//! The object writes a text edit rides with: revised font programs, a created
//! font resource, and fill-opacity `/ExtGState` entries, all bound into the
//! same command as the edit so one undo removes the lot.

use pdfcer_model::object::{Dict, ObjId, Object, Stream};
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::session::SessionCore;

use super::splice::alloc_number;
use crate::addtext::bind_font_resource;
use crate::cause::UnsupportedCause;
use crate::edit::{EditError, FontWrites};
use crate::fallback::SHARED_RESOURCES_NOTE;
use crate::format::CreatedFont;
use crate::opacity::{CreatedAlpha, SHARED_NOTE, merge_alphas};

/// Stage `writes` (revised font programs) as object writes.
///
/// A program this session minted is replaced in place, never stacked (decision
/// 173 section 6): its numbers are reused.
pub fn revisions(
    core: &mut SessionCore,
    mut writes: FontWrites,
) -> Result<Vec<ObjectWrite>, EditError> {
    writes.assign(|old| match old.filter(|id| core.base.get(*id).is_none()) {
        Some(id) => Ok(id),
        None => core
            .alloc_number()
            .map(|n| ObjId::new(n, 0))
            .ok_or(EditError::Unsupported(
                UnsupportedCause::ObjectNumbersExhausted,
            )),
    })?;
    let mut objects = writes.objects;
    for (id, dict, bytes) in writes.streams {
        let data_span = core.stage_bytes(&bytes);
        objects.push((id, Object::Stream(Stream { dict, data_span })));
    }
    Ok(objects
        .into_iter()
        .map(|(id, after)| ObjectWrite {
            id,
            before: core.state.get(&id).cloned(),
            after: Some(after),
        })
        .collect())
}

/// Bind the `/Font` resource `created` into `owner_id`'s `/Resources`, and
/// say whether that dictionary is shared. The error is a message because the
/// callers phrase their own refusal around it.
pub fn font_resource_writes(
    core: &mut SessionCore,
    owner_id: ObjId,
    may_inherit: bool,
    created: &CreatedFont,
) -> Result<(Vec<ObjectWrite>, bool), String> {
    let font_id = ObjId::new(alloc_number(core).map_err(|e| e.to_string())?, 0);
    for _ in 1..created.object_count() {
        alloc_number(core).map_err(|e| e.to_string())?;
    }
    let (font, rest) = created.build(font_id, |bytes| core.stage_bytes(bytes))?;
    // Bound against the session, not the base revision: the resource
    // dictionary may already have been edited this session, and binding
    // against the base would drop those edits when this write replaces it.
    let (mut objects, shared) =
        bind_font_resource(&*core, owner_id, may_inherit, &created.key, font_id, font);
    objects.extend(rest);
    let writes = objects
        .into_iter()
        .map(|(id, value)| ObjectWrite {
            id,
            before: core.state.get(&id).cloned(),
            after: Some(value),
        })
        .collect();
    Ok((writes, shared))
}

/// [`font_resource_writes`] for a form XObject, which owns its `/Resources`
/// (ISO 32000-1 8.10.1) and has no parent chain to inherit from. The form's
/// own dictionary, when the binder patches it, is folded into `form_dict`
/// rather than written as a plain dictionary: a form is a stream.
pub fn form_fallback_writes(
    core: &mut SessionCore,
    form_id: ObjId,
    form_dict: &mut Dict,
    created: &CreatedFont,
    disclosures: &mut Vec<String>,
) -> Result<Vec<ObjectWrite>, EditError> {
    let (writes, shared) = font_resource_writes(core, form_id, false, created)
        .map_err(|detail| EditError::Unsupported(UnsupportedCause::CommitFailed { detail }))?;
    if shared {
        disclosures.push(SHARED_RESOURCES_NOTE.to_owned());
    }
    let mut out = Vec::new();
    for w in writes {
        match (w.id == form_id, w.after) {
            (true, Some(Object::Dict(d))) => *form_dict = d,
            (_, after) => out.push(ObjectWrite { after, ..w }),
        }
    }
    Ok(out)
}

/// Bind a format plan's fill-opacity `/ExtGState` resources into `prior`,
/// the same command as the restyle.
pub fn bind_alpha_writes(
    core: &SessionCore,
    prior: &mut Vec<ObjectWrite>,
    owner_id: ObjId,
    may_inherit: bool,
    created: &[CreatedAlpha],
    disclosures: &mut Vec<String>,
) {
    if created.is_empty() {
        return;
    }
    let mut writes: Vec<(ObjId, Object)> = prior
        .iter()
        .filter_map(|w| w.after.clone().map(|a| (w.id, a)))
        .collect();
    let shared = merge_alphas(core, &mut writes, owner_id, may_inherit, created);
    for (id, value) in writes {
        match prior.iter_mut().find(|w| w.id == id) {
            Some(w) => w.after = Some(value),
            None => prior.push(ObjectWrite {
                id,
                before: core.state.get(&id).cloned(),
                after: Some(value),
            }),
        }
    }
    if shared {
        disclosures.push(SHARED_NOTE.to_owned());
    }
}

/// [`bind_alpha_writes`] for a form: the form's dictionary is patched in
/// place in `form_dict` instead of being written as a plain dictionary.
pub fn bind_form_alpha_writes(
    core: &SessionCore,
    extra: &mut Vec<ObjectWrite>,
    form_id: ObjId,
    form_dict: &mut Dict,
    created: &[CreatedAlpha],
    disclosures: &mut Vec<String>,
) {
    if created.is_empty() {
        return;
    }
    extra.push(ObjectWrite {
        id: form_id,
        before: None,
        after: Some(Object::Dict(form_dict.clone())),
    });
    bind_alpha_writes(core, extra, form_id, false, created, disclosures);
    if let Some(pos) = extra.iter().position(|w| w.id == form_id)
        && let Some(Object::Dict(d)) = extra.remove(pos).after
    {
        *form_dict = d;
    }
}
