//! Pasting one carried annotation onto a page.

use std::collections::BTreeMap;

use pdfcer_annot::options::QuadPointOrder;
use pdfcer_annot::verbs::AnnotEditError;
use pdfcer_annot::verbs::geometry::translated_geometry;
use pdfcer_forms::annot_author;
use pdfcer_forms::verbs::markup_rebake_keys;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree;
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::carry::{take_markers, unique_name};
use pdfcer_session::fold;
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::materialize::{self, MaterializeError};
use pdfcer_session::session::SessionCore;

use super::ObjectEditError;
use super::markup_regen;
use crate::Matrix;
use crate::clip::{RawAnnotation, transformed_bounds};

/// Keys a paste strips because they name something in the source document.
pub const PASTE_DROPPED_ANNOT_KEYS: &[&[u8]] = &[b"StructParent", b"Popup", b"IRT"];

/// A refusal while pasting an annotation: an object-level one, or one from
/// the page's `/Annots` bookkeeping. Core maps each onto `EditError`.
#[derive(Debug)]
pub enum PasteAnnotError {
    /// See [`ObjectEditError`].
    Object(ObjectEditError),
    /// See [`AnnotEditError`].
    Annot(AnnotEditError),
}

impl From<ObjectEditError> for PasteAnnotError {
    fn from(e: ObjectEditError) -> Self {
        Self::Object(e)
    }
}

impl From<AnnotEditError> for PasteAnnotError {
    fn from(e: AnnotEditError) -> Self {
        Self::Annot(e)
    }
}

impl From<MaterializeError> for PasteAnnotError {
    fn from(e: MaterializeError) -> Self {
        Self::Object(match e {
            MaterializeError::Clip(e) => ObjectEditError::Clip(e),
            MaterializeError::ObjectNumbersExhausted => ObjectEditError::ObjectNumbersExhausted,
        })
    }
}

/// Plant a carried annotation onto `page_index`, placed by `at`.
///
/// The annotation travels with its baked `/AP`. A translation moves `/Rect`
/// and the geometry keys and leaves the appearance byte-identical (ISO
/// 32000-1 §12.5.5 maps the appearance's `/BBox` into `/Rect`). A rotation or
/// scale of a markup pdfcer models re-bakes it at the transformed geometry,
/// folded into the same undo entry; anything else is translated only. Every
/// redraw or omission is pushed onto `disclosures`.
///
/// # Errors
///
/// The page is out of range, the clip is inconsistent, object numbers are
/// exhausted or the page's `/Annots` cannot be extended.
pub fn paste_raw_annotation<H: SessionHost + ?Sized>(
    host: &mut H,
    order: QuadPointOrder,
    page_index: usize,
    raw: &RawAnnotation,
    at: Matrix,
    disclosures: &mut Vec<String>,
) -> Result<(), PasteAnnotError> {
    let slots = page_tree::page_slots(host.core()).map_err(ObjectEditError::from)?;
    let page_id = slots
        .get(page_index)
        .ok_or(ObjectEditError::PageOutOfRange {
            index: page_index,
            count: slots.len(),
        })?
        .id;
    // Allocated first so a self-reference in the clip binds to it.
    let annot_id = ObjId::new(
        host.core_mut()
            .alloc_number()
            .ok_or(ObjectEditError::ObjectNumbersExhausted)?,
        0,
    );
    let mut objects: Vec<ObjectWrite> = Vec::new();
    let mut dict = materialize_clip_dict(host.core_mut(), raw, annot_id, &mut objects)?;
    let regenerate_name = take_markers(
        &mut dict,
        PASTE_DROPPED_ANNOT_KEYS,
        b"NM",
        &mut BTreeMap::new(),
    );
    drop_foreign_destination(host.core(), raw, &mut dict, disclosures);
    let rebake = place_pasted_rect(host.core(), raw, &mut dict, &mut objects, at, disclosures);
    dict.insert(Name::from(b"Type"), Object::Name(Name::from(b"Annot")));
    dict.insert(Name::from(b"P"), Object::Reference(page_id));
    if regenerate_name {
        let taken = pdfcer_forms::verbs::paste_dr::page_annotation_names(host.core(), page_id);
        dict.insert(
            Name::from(b"NM"),
            Object::String(unique_name(annot_id.num, &taken)),
        );
    }
    objects.push(ObjectWrite {
        id: annot_id,
        before: None,
        after: Some(Object::Dict(dict)),
    });
    objects.extend(pdfcer_annot::verbs::annots_append(
        host.core_mut(),
        page_id,
        &[annot_id],
        &slots,
    )?);
    apply::commit(
        host,
        Command {
            kind: CommandKind::PasteObjects,
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );
    if rebake {
        rebake_pasted_markup(host, order, annot_id, &raw.subtype, at, disclosures)?;
    }
    Ok(())
}

/// The clip's annotation dictionary materialised in the session, with every
/// object it reaches appended to `objects`.
fn materialize_clip_dict(
    core: &mut SessionCore,
    raw: &RawAnnotation,
    annot_id: ObjId,
    objects: &mut Vec<ObjectWrite>,
) -> Result<Dict, MaterializeError> {
    let mut imported: BTreeMap<u32, ObjId> = raw
        .objects
        .iter()
        .filter(|(_, o)| {
            matches!(&o.value, Object::Name(n) if n.as_bytes() == pdfcer_session::clip::CLIP_SELF_MARKER)
        })
        .map(|(n, _)| (*n, annot_id))
        .collect();
    Ok(materialize::materialize_value(
        core,
        &raw.objects,
        &Object::Dict(raw.dict.clone()),
        &mut imported,
        objects,
    )?
    .as_dict()
    .cloned()
    .unwrap_or_default())
}

/// Drop a carried `/Dest` or `/A` that names the SOURCE document: a link
/// that looks clickable and goes nowhere is worse than one that plainly does
/// nothing.
fn drop_foreign_destination(
    core: &SessionCore,
    raw: &RawAnnotation,
    dict: &mut Dict,
    disclosures: &mut Vec<String>,
) {
    if raw.carries_destination() && !destination_resolves(core, dict) {
        dict.remove(b"Dest");
        dict.remove(b"A");
        disclosures.push(format!(
            "paste: the /{} annotation's destination named a page in the document it was copied FROM, and that target does not exist here -- it was dropped rather than pasted, because a link that looks clickable and goes nowhere is worse than one that plainly does nothing.",
            raw.subtype
        ));
    }
}

/// Place a pasted annotation's `/Rect` and geometry keys for `at`.
///
/// Returns `true` when the annotation was left at its copied geometry because
/// `at` is not a pure translation and pdfcer models the markup: the caller
/// then re-bakes it. A non-translation on an unmodelled annotation is moved
/// only, and says so.
pub fn place_pasted_rect(
    core: &SessionCore,
    raw: &RawAnnotation,
    dict: &mut Dict,
    objects: &mut [ObjectWrite],
    at: Matrix,
    disclosures: &mut Vec<String>,
) -> bool {
    let Some(bounds) = raw.rect else {
        return false;
    };
    let translation_only = at.b == 0.0 && at.c == 0.0 && at.a == 1.0 && at.d == 1.0;
    if !translation_only {
        if annot_author::spec_from_dict(core, dict).is_ok() {
            return true;
        }
        disclosures.push(format!(
            "paste: the /{} annotation was MOVED but not rotated or scaled. It travels with its own baked appearance, and SS12.5.5 maps that appearance's /BBox into /Rect -- so changing the rectangle's shape would stretch the artwork rather than transform the annotation.",
            raw.subtype
        ));
    }
    let moved = transformed_bounds(bounds, at);
    dict.insert(
        Name::from(b"Rect"),
        Object::Array(vec![
            Object::Real(moved.min.x),
            Object::Real(moved.min.y),
            Object::Real(moved.max.x),
            Object::Real(moved.max.y),
        ]),
    );
    let (dx, dy) = (moved.min.x - bounds.min.x, moved.min.y - bounds.min.y);
    paste_geometry(core, dict, objects, dx, dy);
    false
}

/// Re-bake a just-pasted markup at its geometry transformed by `at`, folded
/// into the paste's undo entry.
///
/// Goes through the restyle/reshape regeneration route, then patches the
/// result back to the source's key set and order (`markup_rebake_keys`). The
/// redraw, an added `/BS`, and a `/Square` or `/Circle` whose rotated shape
/// could only be ENCLOSED (§12.5.2: `/Rect` is axis-aligned) are disclosed.
fn rebake_pasted_markup<H: SessionHost + ?Sized>(
    host: &mut H,
    order: QuadPointOrder,
    annot_id: ObjId,
    subtype: &str,
    at: Matrix,
    disclosures: &mut Vec<String>,
) -> Result<(), PasteAnnotError> {
    let Some(Object::Dict(current)) = host.core().value(annot_id).cloned() else {
        return Ok(());
    };
    let read = annot_author::spec_from_dict(host.core(), &current).map(|spec| {
        let dash = annot_author::read_border_dash(host.core(), &current);
        (spec, dash)
    });
    let Ok((spec, dash)) = read else {
        disclosures.push(format!(
            "paste: the /{subtype} annotation was placed where it was copied from -- its geometry could not be read back to rotate or scale it."
        ));
        return Ok(());
    };
    let (moved, enclosed) = annot_author::transform_spec(&spec, at);
    let authored = annot_author::build_appearance_opts(
        &moved,
        &annot_author::AppearanceOptions::new(order, dash, annot_author::is_highlighter(&current)),
    );
    let mut regen = markup_regen::regenerate_markup_appearance(host, annot_id, &current, authored)?;
    let added = markup_rebake_keys::keep_markup_source_keys(
        host.core(),
        &current,
        &mut regen.updated,
        &markup_rebake_keys::Rewrites::default(),
    );
    markup_regen::commit_regenerated_markup(host, annot_id, regen, CommandKind::PasteObjects)?;
    if !fold::coalesce(host, 2, CommandKind::PasteObjects) {
        disclosures.push(format!(
            "paste: undoing the /{subtype} annotation's paste takes two steps -- the paste and its redraw could not be grouped."
        ));
    }
    disclosures.push(format!(
        "paste: the /{subtype} annotation was rotated or scaled, so pdfcer REDREW its appearance from its geometry; every key it does not draw from was carried unchanged."
    ));
    if added == markup_rebake_keys::AddedKey::BorderStyle {
        disclosures.push(format!(
            "paste: the /{subtype} annotation was scaled, so its border width changed, and it named its width in neither /BS nor /Border -- pdfcer ADDED a /BS entry to record the new width (ISO 32000-1 12.5.4)."
        ));
    }
    if enclosed && (at.b != 0.0 || at.c != 0.0) {
        disclosures.push(format!(
            "paste: a /{subtype} annotation cannot express a rotation -- its geometry is an axis-aligned rectangle (ISO 32000-1 12.5.2 /Rect), so the pasted one ENCLOSES the rotated shape rather than being it."
        ));
    }
    Ok(())
}

/// Move a pasted annotation's geometry keys by the same offset as its
/// `/Rect`. A key held by reference to an object this paste is writing is
/// rewritten in that object, so the paste adds no orphan.
fn paste_geometry(
    core: &SessionCore,
    dict: &mut Dict,
    objects: &mut [ObjectWrite],
    dx: f64,
    dy: f64,
) {
    let resolve = |o: &Object| match o {
        Object::Reference(r) => objects
            .iter()
            .find(|w| w.id == *r)
            .and_then(|w| w.after.clone())
            .unwrap_or_else(|| core.resolve(o).clone()),
        other => other.clone(),
    };
    let moved = translated_geometry(dict, &resolve, dx, dy);
    for (key, value) in moved {
        let held = dict.get(key).and_then(Object::as_reference);
        match objects.iter_mut().find(|w| Some(w.id) == held) {
            Some(write) => write.after = Some(value),
            None => {
                dict.insert(Name::from(key), value);
            }
        }
    }
}

/// Whether a carried annotation's `/Dest` or `/A` names something that exists
/// in THIS document.
///
/// Conservative: an explicit destination resolves only if its first element
/// is a page here, a named one only if the name is in this document's name
/// tree, and anything undecidable does NOT resolve. Only a `/Dest` or a
/// `/GoTo` action's `/D` names a target in this document (§12.6.4.2); every
/// other action resolves as itself.
fn destination_resolves(core: &SessionCore, dict: &Dict) -> bool {
    let action = dict
        .get(b"A")
        .map(|a| core.resolve(a))
        .and_then(Object::as_dict);
    let goto = action.is_some_and(|a| {
        matches!(a.get(b"S").map(|s| core.resolve(s)), Some(Object::Name(n)) if n.as_bytes() == b"GoTo")
    });
    if !dict.contains_key(b"Dest") && !goto {
        return true;
    }
    let dest = dict
        .get(b"Dest")
        .or_else(|| action.and_then(|a| a.get(b"D")))
        .map(|d| core.resolve(d));
    match dest {
        Some(Object::String(name)) => named_destination_exists(core, name),
        Some(Object::Name(name)) => named_destination_exists(core, name.as_bytes()),
        Some(Object::Array(items)) => {
            items
                .first()
                .and_then(Object::as_reference)
                .is_some_and(|page| {
                    page_tree::page_slots(core)
                        .map(|slots| slots.iter().any(|s| s.id == page))
                        .unwrap_or(false)
                })
        }
        _ => false,
    }
}

/// Whether this document's `/Names /Dests` tree holds `name`. A `/Kids`
/// (multi-level) tree answers `false` rather than walking it: the only
/// consumer is the conservative check above.
fn named_destination_exists(core: &SessionCore, name: &[u8]) -> bool {
    let Some(catalog_id) = core.catalog_id() else {
        return false;
    };
    let Some(Object::Dict(catalog)) = core.value(catalog_id).cloned() else {
        return false;
    };
    let Some(names) = core.deref_dict(catalog.get(b"Names")) else {
        return false;
    };
    let Some(node) = core.deref_dict(names.get(b"Dests")) else {
        return false;
    };
    if node.contains_key(b"Kids") {
        return false;
    }
    match core.deref(node.get(b"Names")) {
        Some(Object::Array(arr)) => arr
            .as_chunks::<2>()
            .0
            .iter()
            .any(|pair| matches!(pair, [Object::String(k), _] if k == name)),
        _ => false,
    }
}
