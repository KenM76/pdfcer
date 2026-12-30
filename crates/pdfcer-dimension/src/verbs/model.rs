//! Reading and writing the sidecar, and the one path that rebuilds an
//! authored ce dimension's objects.

use pdfcer_annot::annot::{AnnotFlags, page_annotations};
use pdfcer_annot::verbs::{AnnotEditError, ap_opacity};
use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::graph::ObjectGraph as _;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree::page_slots;
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::{SessionCore, encryption_forbids};
use pdfcer_session::signature_status::census;

use super::DimensionEditError as E;
use crate::measure_dict::rebuild_ocproperties;
use crate::reconcile::{adopt_sidecarless_forms, reconcile_model};
use crate::{
    AUTHORED_ANNOT_KEYS, AUTHORED_MEASURE_KEY, AuthoredDimension, DimensionId, DimensionModel,
    DimensionRecord, DimensionStyle, Group, SIDECAR_VERSION, author_dimension_with_label,
    deserialize_model, piece_info, resolve_style, sidecar_version,
};

/// Refuse when the encryption dictionary or a certification signature
/// forbids the edit.
pub(super) fn check_document(core: &SessionCore) -> Result<(), E> {
    if encryption_forbids(&core.base, &[PermissionBit::ModifyContents]) {
        return Err(E::DocumentEncrypted);
    }
    match census(core).structural_refusal() {
        Some(permission) => Err(E::CertificationForbidsChange { permission }),
        None => Ok(()),
    }
}

/// The guards every ce dimension edit opens with, then the model it edits.
pub(super) fn open_model(core: &SessionCore) -> Result<DimensionModel, E> {
    check_document(core)?;
    check_sidecar(core)?;
    Ok(read_model(core))
}

/// Refuse a sidecar a newer pdfcer wrote: rewriting it would drop what this
/// build cannot read.
///
/// # Errors
///
/// [`DimensionEditError::SidecarWrittenByNewerBuild`](E::SidecarWrittenByNewerBuild).
pub fn check_sidecar(core: &SessionCore) -> Result<(), E> {
    match piece_info::locate(core).and_then(|s| sidecar_version(&s.private)) {
        Some(found) if found > SIDECAR_VERSION => Err(E::SidecarWrittenByNewerBuild {
            found,
            supported: SIDECAR_VERSION,
        }),
        _ => Ok(()),
    }
}

/// The session's ce dimension model; empty when the document has none.
#[must_use]
pub fn read_model(core: &SessionCore) -> DimensionModel {
    try_read_model(core).unwrap_or_default()
}

/// The session's ce dimension model from its sidecar, plus the annotations
/// that carry their own form without a sidecar record. `None` when there is
/// neither.
#[must_use]
pub fn try_read_model(core: &SessionCore) -> Option<DimensionModel> {
    let read = piece_info::locate(core).and_then(|found| {
        let mut model = deserialize_model(&found.private)?;
        if !found.own {
            reconcile_model(&mut model, |id| core.value(id)?.as_dict().cloned());
        }
        Some(model)
    });
    let annots: Vec<_> = (page_slots(core).unwrap_or_default().iter())
        .flat_map(|slot| page_annotations(core, slot.id))
        .filter_map(|a| a.id)
        .collect();
    adopt_sidecarless_forms(read, annots, |id| core.value(id).cloned())
}

/// The catalog write that stores `model`: its sidecar under pdfcer's
/// `/PieceInfo` key (ISO 32000-1 §14.5) and its groups' layers in
/// `/OCProperties`. Other products' keys and layers are kept.
///
/// # Errors
///
/// [`DimensionEditError::NotADictionary`](E::NotADictionary) when the
/// document has no catalog dictionary.
pub fn catalog_write(core: &SessionCore, model: &DimensionModel) -> Result<ObjectWrite, E> {
    let no_root = |id| E::NotADictionary { id, key: "Root" };
    let catalog_id = core.catalog_id().ok_or_else(|| no_root(ObjId::new(0, 0)))?;
    let Some(Object::Dict(catalog)) = core.value(catalog_id) else {
        return Err(no_root(catalog_id));
    };
    let mut catalog = catalog.clone();

    let existing = core.deref_dict(catalog.get(b"PieceInfo"));
    let mut piece = existing.unwrap_or_default();
    piece_info::store(&mut piece, Some(piece_info::stamp()), model);
    let layers: Vec<(ObjId, bool)> = model
        .groups()
        .iter()
        .filter_map(|g| g.ocg.map(|o| (o, g.visible)))
        .collect();
    let properties = rebuild_ocproperties(catalog.get(b"OCProperties"), &layers, &[], &|id| {
        core.value(id).cloned()
    });

    catalog.insert(Name::from(b"PieceInfo"), Object::Dict(piece));
    if let Some(properties) = properties {
        catalog.insert(Name::from(b"OCProperties"), properties);
    }
    Ok(core.dict_write(catalog_id, catalog))
}

/// Store `model`, redraw `redraw`, and commit both as one `kind` command.
pub(super) fn commit_model<H: SessionHost + ?Sized>(
    host: &mut H,
    model: &DimensionModel,
    redraw: &[DimensionId],
    kind: CommandKind,
) -> Result<(), E> {
    let mut objects = regenerate_writes(host.core_mut(), model, redraw)?;
    objects.push(catalog_write(host.core(), model)?);
    apply::commit(
        host,
        Command {
            kind,
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );
    Ok(())
}

/// The writes that redraw `ids` from `model`: each one's appearance stream
/// and annotation dictionary. A record wired into no page is skipped.
///
/// The only place a ce dimension is redrawn after authoring, so the only
/// place its style cascade and label override can be honoured or dropped.
///
/// # Errors
///
/// [`DimensionEditError::Annot`](E::Annot) when any member's annotation is
/// locked, before any write is built, so a group-wide change is never half
/// applied; [`DimensionEditError::CarrierIsNotAStream`](E::CarrierIsNotAStream)
/// when a record's appearance id names something else; a missing ce dimension
/// or group.
pub fn regenerate_writes(
    core: &mut SessionCore,
    model: &DimensionModel,
    ids: &[DimensionId],
) -> Result<Vec<ObjectWrite>, E> {
    ids.iter()
        .filter_map(|&id| model.dimension(id))
        .filter(|r| r.ap.is_some())
        .try_for_each(|r| refuse_locked(core, r.annot))?;
    let mut objects = Vec::new();
    for &id in ids {
        let record = model.dimension(id).ok_or(E::no_dimension(id))?;
        let (Some(annot_id), Some(ap_id)) = (record.annot, record.ap) else {
            continue;
        };
        let group = group_of(model, record)?;
        let authored = author_dimension_with_label(
            &record.kind,
            style_of(core, group, record),
            record.label_override.as_deref(),
        );
        // The id comes from the sidecar, which any writer can edit: redrawing
        // must not overwrite the page tree or any other non-stream object.
        refuse_if_occupied_by_non_stream(core, ap_id)?;
        let annot = reauthored_annot(core, annot_id, &authored.annot);
        stage_look(core, ap_id, authored, &annot, &mut objects)?;
        objects.push(core.dict_write(annot_id, annot));
    }
    Ok(objects)
}

/// Stage `authored`'s appearance as the stream `ap_id` of the ce dimension
/// whose dictionary is `annot`, drawn at its `/CA` when the style is
/// translucent (ISO 32000-1 Table 170: a reader does not apply `/CA` over an
/// appearance stream).
pub(super) fn stage_look(
    core: &mut SessionCore,
    ap_id: ObjId,
    authored: AuthoredDimension,
    annot: &Dict,
    objects: &mut Vec<ObjectWrite>,
) -> Result<(), E> {
    let alpha = ap_opacity::translucent_alpha(core, annot);
    let (look, content) = (authored.ap_dict, &authored.ap_content);
    ap_opacity::stage_appearance(core, ap_id, look, content, alpha, objects)?;
    Ok(())
}

/// The annotation dictionary after a redraw: the existing one, so `/P`,
/// `/OC`, `/F` and any foreign key survive, with only the keys authoring owns
/// overwritten. A key authoring did not produce (an uncalibrated group has no
/// `/Measure`) is removed rather than left claiming a scale that no longer
/// applies.
fn reauthored_annot(core: &SessionCore, annot_id: ObjId, authored: &Dict) -> Dict {
    let mut annot = core
        .value(annot_id)
        .and_then(Object::as_dict)
        .cloned()
        .unwrap_or_default();
    for key in AUTHORED_ANNOT_KEYS
        .into_iter()
        .chain(std::iter::once(AUTHORED_MEASURE_KEY))
    {
        match authored.get(key) {
            Some(v) => {
                annot.insert(Name::from(key), v.clone());
            }
            None => {
                annot.remove(key);
            }
        }
    }
    annot
}

/// Refuse a redraw that would replace an object of another kind. An id with
/// no object yet passes: that is an appearance about to be authored.
fn refuse_if_occupied_by_non_stream(core: &SessionCore, id: ObjId) -> Result<(), E> {
    let what = match core.value(id) {
        None | Some(Object::Null | Object::Stream(_)) => return Ok(()),
        Some(Object::Dict(d)) => match d.get(b"Type").and_then(Object::as_name) {
            Some(t) if t.0 == b"Catalog" => "the document catalog",
            Some(t) if t.0 == b"Pages" => "a page-tree node",
            Some(t) if t.0 == b"Page" => "a page",
            Some(t) if t.0 == b"Annot" => "an annotation",
            _ => "a dictionary",
        },
        Some(Object::Array(_)) => "an array",
        Some(Object::Name(_)) => "a name",
        Some(Object::String(_)) => "a string",
        Some(Object::Integer(_) | Object::Real(_)) => "a number",
        Some(Object::Boolean(_)) => "a boolean",
        Some(_) => "not a stream",
    };
    Err(E::CarrierIsNotAStream {
        key: "the ce-dimension sidecar's /Ap",
        id,
        what,
        verb: "regenerating a ce dimension's appearance",
    })
}

/// Refuse to change a ce dimension whose annotation is locked (ISO 32000-1
/// §12.5.3 Table 165 bit 8 names position among what it forbids changing).
pub(super) fn refuse_locked(core: &SessionCore, annot: Option<ObjId>) -> Result<(), E> {
    let Some(id) = annot else {
        return Ok(());
    };
    let Some(Object::Dict(d)) = core.value(id) else {
        return Ok(());
    };
    let flags = match d.get(b"F") {
        Some(Object::Integer(f)) => u32::try_from(*f).unwrap_or(0),
        _ => 0,
    };
    if !AnnotFlags(flags).locked() {
        return Ok(());
    }
    let subtype = match d.get(b"Subtype") {
        Some(Object::Name(n)) => String::from_utf8_lossy(n.as_bytes()).into_owned(),
        _ => String::new(),
    };
    Err(E::Annot(AnnotEditError::AnnotationLocked { id, subtype }))
}

/// `record`'s group.
pub(super) fn group_of<'m>(
    model: &'m DimensionModel,
    record: &DimensionRecord,
) -> Result<&'m Group, E> {
    model.group(record.group).ok_or(E::no_group(record.group))
}

/// `record`'s resolved style, on its page's user unit.
pub(super) fn style_of(
    core: &SessionCore,
    group: &Group,
    record: &DimensionRecord,
) -> DimensionStyle {
    resolve_style(group, &record.style).on_user_unit(user_unit(core, record))
}

/// `page`'s `/UserUnit` (ISO 32000-1 §7.7.3.3 Table 30): 1 when absent or not
/// a positive number.
pub(super) fn page_user_unit(core: &SessionCore, page: ObjId) -> f64 {
    core.resolved(page)
        .as_dict()
        .and_then(|d| d.get(b"UserUnit"))
        .and_then(|o| core.resolve(o).as_number())
        .filter(|u| u.is_finite() && *u > 0.0)
        .unwrap_or(1.0)
}

/// The `/UserUnit` of the page `record`'s annotation is on.
#[must_use]
pub fn user_unit(core: &SessionCore, record: &DimensionRecord) -> f64 {
    record
        .annot
        .and_then(|annot| core.resolved(annot).as_dict())
        .and_then(|d| d.get(b"P"))
        .and_then(Object::as_reference)
        .map_or(1.0, |page| page_user_unit(core, page))
}
