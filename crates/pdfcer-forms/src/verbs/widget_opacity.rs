//! Drawing a field widget's `/CA` into its appearance streams.
//!
//! A reader does not apply `/CA` over an appearance stream (ISO 32000-1
//! Table 170; ISO 32000-2 §12.5.2 Table 166), so a translucent widget carries
//! its opacity in the `/AP` itself, through the construction every annotation
//! verb shares ([`ap_opacity`]). A widget differs from other annotations in
//! two ways handled here: its `/AP` has up to three entries, `/N`, `/R` and
//! `/D`, and a check box or radio button names one stream per appearance
//! state in each (§12.5.5 Table 168). Every one of those streams is drawn at
//! the opacity, so the field fades in whichever state and interaction it is
//! shown.

use std::collections::BTreeSet;

use pdfcer_annot::verbs::ap_opacity::{self, OpacityAppearance, OpacityNotDrawn};
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object, Stream};
use pdfcer_model::page_tree;
use pdfcer_session::history::{ObjectWrite, Removal};
use pdfcer_session::session::SessionCore;

use super::{FieldRefusal, FormEditError};

/// The `/AP` entries a widget may carry (§12.5.5 Table 168).
const AP_KEYS: [&[u8]; 3] = [b"N", b"R", b"D"];

/// One appearance stream a widget names: `/AP /<key>`, or `/AP /<key>
/// /<state>` when that entry is a state dictionary.
struct Slot {
    id: ObjId,
    key: &'static [u8],
    state: Option<Name>,
    /// Whether the widget's own dictionary holds the entry naming `id`
    /// directly, so pointing it at a copy is a write to the widget alone.
    repointable: bool,
}

/// What [`draw_widget_opacity`] does with the streams this command did not
/// write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Untouched {
    /// Redraw them at the widget's opacity: the edit changed `/CA`.
    Redraw,
    /// Leave them: they are another producer's artwork pdfcer keeps.
    Foreign,
}

/// Draw `widget_id`'s `/CA`, as this command leaves it, into every stream its
/// `/AP` names. Streams this command wrote are always drawn at it; the rest
/// follow `untouched`. Opacity 1 or no `/CA` paints each look as it was
/// before any opacity was drawn in, and removes the group form this session
/// created for it.
///
/// # Errors
///
/// [`FieldRefusal::Annot`] when an object number cannot be allocated for a
/// look's group form.
pub fn draw_widget_opacity(
    core: &mut SessionCore,
    widget_id: ObjId,
    untouched: Untouched,
    objects: &mut Vec<ObjectWrite>,
    removals: &mut Vec<Removal>,
) -> Result<OpacityAppearance, FormEditError> {
    let Some(widget) = dict_after(core, objects, widget_id) else {
        return Ok(OpacityAppearance::NoAppearance);
    };
    if !widget.contains_key(b"AP") {
        return Ok(OpacityAppearance::NoAppearance);
    }
    let alpha = ap_opacity::translucent_alpha(core, &widget);
    let mut shared = None;
    let mut repoints = Vec::new();
    let mut result = OpacityAppearance::Drawn;
    for slot in slots_of(core, &widget) {
        let written = objects.iter().any(|w| w.id == slot.id);
        let drawn = if written || untouched == Untouched::Redraw {
            let shared = shared.get_or_insert_with(|| shared_streams(core, widget_id));
            draw_slot(core, &slot, alpha, shared, objects, removals)?
        } else {
            settled(core, &slot, alpha)
        };
        match drawn {
            Drawn::Repoint(copy) => repoints.push((slot, copy)),
            Drawn::Done(OpacityAppearance::Drawn) => {}
            Drawn::Done(other) => {
                if result == OpacityAppearance::Drawn {
                    result = other;
                }
            }
        }
    }
    if !repoints.is_empty() {
        repoint(core, widget_id, widget, &repoints, objects);
    }
    Ok(result)
}

/// The disclosure for a widget left translucent, true to where the opacity
/// shows; `None` when it is opaque or shows everywhere.
#[must_use]
pub fn opacity_disclosure(appearance: OpacityAppearance) -> Option<String> {
    let why = match appearance {
        OpacityAppearance::Drawn => return None,
        OpacityAppearance::NoAppearance => {
            return Some(
                "the widget has no appearance stream, so a reader draws its own look for it and \
                 applies /CA itself; pdfcer's default render draws nothing for it"
                    .to_owned(),
            );
        }
        OpacityAppearance::NotDrawn(OpacityNotDrawn::ForeignAppearance) => {
            "its appearance is artwork pdfcer did not draw and keeps as it is"
        }
        OpacityAppearance::NotDrawn(OpacityNotDrawn::OwnTransparency) => {
            "its appearance already sets its own transparency, and a second opacity over it \
             would not be the value asked for"
        }
        OpacityAppearance::NotDrawn(OpacityNotDrawn::SharedAppearance) => {
            "its appearance is shared with another annotation through an /AP held as its own \
             object, and fading it would fade the other annotation too"
        }
        _ => "its appearance could not be redrawn",
    };
    Some(format!(
        "/CA was written but not drawn into the appearance: {why}; a reader following the \
         standard ignores a widget's /CA when it draws the appearance stream, so this field \
         looks opaque there and in pdfcer's default render"
    ))
}

/// What happened to one slot.
enum Drawn {
    Done(OpacityAppearance),
    /// Drawn into a copy at this id, which the widget must now name.
    Repoint(ObjId),
}

fn draw_slot(
    core: &mut SessionCore,
    slot: &Slot,
    alpha: Option<f64>,
    shared: &BTreeSet<ObjId>,
    objects: &mut Vec<ObjectWrite>,
    removals: &mut Vec<Removal>,
) -> Result<Drawn, FormEditError> {
    let Some(stream) = stream_after(core, objects, slot.id) else {
        return Ok(Drawn::Done(OpacityAppearance::Drawn));
    };
    let written = objects.iter().any(|w| w.id == slot.id);
    let group = ap_opacity::opacity_group_of(core, &stream.dict);
    if let Some(group) = group {
        if written || alpha == Some(group.alpha) {
            return Ok(Drawn::Done(OpacityAppearance::Drawn));
        }
        let look = ap_opacity::opaque_look(core, &stream).unwrap_or_else(|| stream.clone());
        return draw_look(core, slot.id, look, alpha, objects, removals).map(Drawn::Done);
    }
    let Some(alpha) = alpha else {
        return Ok(Drawn::Done(OpacityAppearance::Drawn));
    };
    if ap_opacity::fades_itself(core, &stream.dict) {
        return Ok(Drawn::Done(OpacityAppearance::NotDrawn(
            OpacityNotDrawn::OwnTransparency,
        )));
    }
    if shared.contains(&slot.id) {
        if !slot.repointable {
            return Ok(Drawn::Done(OpacityAppearance::NotDrawn(
                OpacityNotDrawn::SharedAppearance,
            )));
        }
        let copy = ap_opacity::new_object_id(core).map_err(annot_fault)?;
        ap_opacity::stage_stream_at_opacity(core, copy, stream, alpha, objects)
            .map_err(annot_fault)?;
        return Ok(Drawn::Repoint(copy));
    }
    objects.retain(|w| w.id != slot.id);
    ap_opacity::stage_stream_at_opacity(core, slot.id, stream, alpha, objects)
        .map_err(annot_fault)?;
    Ok(Drawn::Done(OpacityAppearance::Drawn))
}

/// Stage `look`, an opaque look recovered from a wrapper at `id`, at `alpha`;
/// at no alpha, write it back as the stream itself and remove the wrapper's
/// group form when this session created it.
fn draw_look(
    core: &mut SessionCore,
    id: ObjId,
    look: Stream,
    alpha: Option<f64>,
    objects: &mut Vec<ObjectWrite>,
    removals: &mut Vec<Removal>,
) -> Result<OpacityAppearance, FormEditError> {
    if let Some(alpha) = alpha {
        ap_opacity::stage_stream_at_opacity(core, id, look, alpha, objects).map_err(annot_fault)?;
        return Ok(OpacityAppearance::Drawn);
    }
    if let Some(Object::Stream(current)) = core.value(id)
        && let Some(group) = ap_opacity::opacity_group_of(core, &current.dict)
        && core.base.get(group.look_id).is_none()
        && !core.deleted.contains(&group.look_id)
        && !removals.iter().any(|r| r.id == group.look_id)
    {
        removals.push(Removal {
            id: group.look_id,
            was_deleted: false,
            is_deleted: true,
        });
    }
    objects.push(core.object_write(id, Object::Stream(look)));
    Ok(OpacityAppearance::Drawn)
}

/// Whether an untouched slot already agrees with `alpha`, or why not.
fn settled(core: &SessionCore, slot: &Slot, alpha: Option<f64>) -> Drawn {
    let Some(Object::Stream(stream)) = core.value(slot.id) else {
        return Drawn::Done(OpacityAppearance::Drawn);
    };
    let agrees = match ap_opacity::opacity_group_of(core, &stream.dict) {
        Some(group) => alpha == Some(group.alpha),
        None => alpha.is_none(),
    };
    Drawn::Done(if agrees {
        OpacityAppearance::Drawn
    } else {
        OpacityAppearance::NotDrawn(OpacityNotDrawn::ForeignAppearance)
    })
}

/// Every appearance stream `widget`'s `/AP` names, in key then state order.
fn slots_of(core: &SessionCore, widget: &Dict) -> Vec<Slot> {
    let ap_direct = matches!(widget.get(b"AP"), Some(Object::Dict(_)));
    let Some(ap) = widget.get(b"AP").and_then(|o| core.resolve(o).as_dict()) else {
        return Vec::new();
    };
    let mut slots = Vec::new();
    for key in AP_KEYS {
        let Some(entry) = ap.get(key) else { continue };
        match entry {
            Object::Reference(id) if core.resolves_to_stream(*id) => slots.push(Slot {
                id: *id,
                key,
                state: None,
                repointable: ap_direct,
            }),
            _ => {
                let Some(states) = core.resolve(entry).as_dict() else {
                    continue;
                };
                let states_direct = ap_direct && matches!(entry, Object::Dict(_));
                for (name, value) in states.iter() {
                    if let Some(id) = value
                        .as_reference()
                        .filter(|id| core.resolves_to_stream(*id))
                    {
                        slots.push(Slot {
                            id,
                            key,
                            state: Some(name.clone()),
                            repointable: states_direct,
                        });
                    }
                }
            }
        }
    }
    slots
}

/// The appearance streams every annotation other than `widget_id` names.
fn shared_streams(core: &SessionCore, widget_id: ObjId) -> BTreeSet<ObjId> {
    let mut out = BTreeSet::new();
    let Ok(pages) = page_tree::page_slots(core) else {
        return out;
    };
    for page in &pages {
        let Some(Object::Dict(page)) = core.value(page.id) else {
            continue;
        };
        let Some(Object::Array(annots)) = page.get(b"Annots").map(|o| core.resolve(o)) else {
            continue;
        };
        for id in annots.iter().filter_map(Object::as_reference) {
            if id == widget_id {
                continue;
            }
            if let Some(Object::Dict(other)) = core.value(id) {
                out.extend(slots_of(core, other).into_iter().map(|s| s.id));
            }
        }
    }
    out
}

/// Point each slot of `widget` at its faded copy, in the widget write this
/// command makes.
fn repoint(
    core: &SessionCore,
    widget_id: ObjId,
    mut widget: Dict,
    repoints: &[(Slot, ObjId)],
    objects: &mut Vec<ObjectWrite>,
) {
    let Some(Object::Dict(mut ap)) = widget.get(b"AP").cloned() else {
        return;
    };
    for (slot, copy) in repoints {
        let target = Object::Reference(*copy);
        match &slot.state {
            None => ap.insert(Name::from(slot.key), target),
            Some(state) => {
                if let Some(Object::Dict(states)) = ap.get(slot.key).cloned() {
                    let mut states = states;
                    states.insert(state.clone(), target);
                    ap.insert(Name::from(slot.key), Object::Dict(states));
                }
            }
        }
    }
    widget.insert(Name::from(b"AP"), Object::Dict(ap));
    match objects.iter_mut().rev().find(|w| w.id == widget_id) {
        Some(write) => write.after = Some(Object::Dict(widget)),
        None => objects.push(core.object_write(widget_id, Object::Dict(widget))),
    }
}

/// `id`'s dictionary as this command leaves it.
fn dict_after(core: &SessionCore, objects: &[ObjectWrite], id: ObjId) -> Option<Dict> {
    match objects.iter().rev().find(|w| w.id == id) {
        Some(write) => write.after.as_ref()?.as_dict().cloned(),
        None => core.value(id)?.as_dict().cloned(),
    }
}

/// `id`'s stream as this command leaves it.
fn stream_after(core: &SessionCore, objects: &[ObjectWrite], id: ObjId) -> Option<Stream> {
    let value = match objects.iter().rev().find(|w| w.id == id) {
        Some(write) => write.after.as_ref()?,
        None => core.value(id)?,
    };
    match value {
        Object::Stream(s) => Some(s.clone()),
        _ => None,
    }
}

fn annot_fault(e: pdfcer_annot::verbs::AnnotEditError) -> FormEditError {
    FieldRefusal::Annot(e).into()
}
