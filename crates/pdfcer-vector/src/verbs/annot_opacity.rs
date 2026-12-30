//! Redrawing an existing appearance stream at a new `/CA`.
//!
//! ISO 32000-1 Table 170: `/CA` is not used over an appearance stream, and a
//! regenerated appearance "may incorporate the CA value into the stream's
//! content". The look itself is kept; only the opacity it is painted at
//! changes, so this works on an appearance another program drew.

use pdfcer_annot::verbs::{AnnotEditError, ap_opacity, existing_appearance_id};
use pdfcer_forms::verbs::markup_ap::{self, AppearanceSlot};
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::session::SessionCore;

/// Where an annotation's opacity shows after `EditSession::set_annot_opacity`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum OpacityAppearance {
    /// The annotation has no appearance stream: a reader draws it from its
    /// dictionary and applies `/CA` itself (ISO 32000-1 Table 170).
    NoAppearance,
    /// The appearance stream paints its look at the opacity now on the
    /// dictionary, so every reader shows it.
    Drawn,
    /// The appearance stream was left as it is, and a reader that follows the
    /// standard does not apply `/CA` over it (ISO 32000-2 §12.5.2).
    NotDrawn(OpacityNotDrawn),
}

/// Why an appearance stream was not redrawn at the new opacity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum OpacityNotDrawn {
    /// `/AP /N` is a dictionary of appearance states (§12.5.5), or `/AP` is
    /// not a direct dictionary naming one stream.
    AppearanceStates,
    /// The look already fades itself with its own graphics state; a second
    /// opacity over it would not be the value asked for.
    OwnTransparency,
}

/// The answer when `annot`'s appearance needs no redraw to agree with its
/// `/CA`; `None` when it has to be redrawn.
pub(super) fn settled(core: &SessionCore, annot: &Dict) -> Option<OpacityAppearance> {
    if !annot.contains_key(b"AP") {
        return Some(OpacityAppearance::NoAppearance);
    }
    let states = OpacityAppearance::NotDrawn(OpacityNotDrawn::AppearanceStates);
    let Some(Object::Stream(current)) = existing_appearance_id(annot).map(|id| core.value(id))?
    else {
        return Some(states);
    };
    let alpha = ap_opacity::translucent_alpha(core, annot);
    match ap_opacity::opacity_group_of(core, &current.dict) {
        Some(group) => (alpha == Some(group.alpha)).then_some(OpacityAppearance::Drawn),
        None if ap_opacity::fades_itself(core, &current.dict) => Some(OpacityAppearance::NotDrawn(
            OpacityNotDrawn::OwnTransparency,
        )),
        None => alpha.is_none().then_some(OpacityAppearance::Drawn),
    }
}

/// Redraw the appearance of `annot_id`, whose dictionary will be `updated`
/// (its `/CA` already set or removed), at that `/CA`. Pushes the appearance
/// writes onto `objects` and repoints `/AP /N` in `updated` when the stream
/// was shared and had to be copied.
pub(super) fn redraw_at_opacity(
    core: &mut SessionCore,
    annot_id: ObjId,
    updated: &mut Dict,
    objects: &mut Vec<ObjectWrite>,
) -> Result<OpacityAppearance, AnnotEditError> {
    if let Some(appearance) = settled(core, updated) {
        return Ok(appearance);
    }
    let Some(Object::Stream(current)) =
        existing_appearance_id(updated).and_then(|id| core.value(id))
    else {
        return Ok(OpacityAppearance::NotDrawn(
            OpacityNotDrawn::AppearanceStates,
        ));
    };
    let look = ap_opacity::opaque_look(core, current).unwrap_or_else(|| current.clone());
    let slot = match markup_ap::appearance_slot(core, annot_id, updated)? {
        AppearanceSlot::Reuse(id) => id,
        AppearanceSlot::Allocate => {
            let id = ap_opacity::new_object_id(core)?;
            let mut ap = updated.get(b"AP").and_then(Object::as_dict).cloned();
            if let Some(ap) = ap.as_mut() {
                ap.insert(Name::from(b"N"), Object::Reference(id));
            }
            updated.insert(Name::from(b"AP"), Object::Dict(ap.unwrap_or_default()));
            id
        }
    };
    ap_opacity::stage_look_of(core, updated, slot, Object::Stream(look), objects)?;
    Ok(OpacityAppearance::Drawn)
}
