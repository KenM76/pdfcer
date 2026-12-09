//! Adding, placing and deleting a ce dimension.

use pdfcer_annot::annot::AnnotFlags;
use pdfcer_annot::verbs::{annots_append, remove_from_annots};
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree::page_slots;
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, ObjectWrite, Removal};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

use super::anchors::detach_for_delete;
use super::centre::check_centre_kind;
use super::model::{
    appearance_stream, catalog_write, check_document, check_sidecar, commit_model, open_model,
    page_user_unit, read_model, refuse_locked,
};
use super::vertex::check_area_kind;
use super::{DimensionEditError as E, MIN_DIMENSION_ARC_RADIUS};
use crate::{
    DEFAULT_GROUP_ID, DimStandard, DimensionId, DimensionKind, DimensionModel, DimensionStyle,
    GroupId, Resolved, ScaleState, Unit, author_dimension, build_ocg,
};

/// Author `kind` as a ce dimension of `group` on a page, and commit it. The
/// annotation's object id and the ce dimension's id.
///
/// # Errors
///
/// As `pdfcer_core::edit::DimensionsMut::add_dimension`.
pub fn add_dimension<H: SessionHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    group: GroupId,
    kind: DimensionKind,
) -> Result<(ObjId, DimensionId), E> {
    check_area_kind(&kind)?;
    check_centre_kind(&kind)?;
    let core = host.core_mut();
    check_document(core)?;
    let slots = page_slots(core)?;
    let page_id = slots
        .get(page_index)
        .ok_or(E::PageOutOfRange {
            index: page_index,
            count: slots.len(),
        })?
        .id;
    let count = core.base.suppressed_object_count();
    if count > 0 {
        return Err(E::ObjectCreationWouldExposeHiddenObjects { count });
    }
    check_sidecar(core)?;
    let mut model = read_model(core);
    if model.group(group).is_none() {
        return Err(E::no_group(group));
    }
    let dim_id = model.add_dimension(group, kind.clone())?;
    let gid = model
        .dimension(dim_id)
        .map_or(DEFAULT_GROUP_ID, |d| d.group);

    let mut objects: Vec<ObjectWrite> = Vec::new();
    let layer = group_layer(core, &mut model, gid, &mut objects)?;
    let mut authored = author_dimension(&kind, new_style(core, &model, gid, page_id));
    let ap_id = alloc_id(core)?;
    let annot_id = alloc_id(core)?;
    let mut annot = std::mem::take(&mut authored.annot);
    let ap_stream = appearance_stream(core, authored);
    let mut ap = Dict::new();
    ap.insert(Name::from(b"N"), Object::Reference(ap_id));
    annot.insert(Name::from(b"AP"), Object::Dict(ap));
    annot.insert(Name::from(b"P"), Object::Reference(page_id));
    // Print, so the ce dimension is on paper as well as on screen.
    annot.insert(
        Name::from(b"F"),
        Object::Integer(i64::from(AnnotFlags::PRINT)),
    );
    annot.insert(Name::from(b"OC"), Object::Reference(layer));
    if let Some(d) = model.dimension_mut(dim_id) {
        d.annot = Some(annot_id);
        d.ap = Some(ap_id);
    }

    let catalog = catalog_write(core, &model)?;
    let mut annots = annots_append(core, page_id, &[annot_id], &slots)?;
    objects.push(created(ap_id, ap_stream));
    objects.push(created(annot_id, Object::Dict(annot)));
    objects.push(catalog);
    objects.append(&mut annots);
    commit(host, CommandKind::AddDimension, objects, Vec::new());
    Ok((annot_id, dim_id))
}

/// The style a new ce dimension of `group` is drawn with on `page`.
fn new_style(
    core: &SessionCore,
    model: &DimensionModel,
    group: GroupId,
    page: ObjId,
) -> DimensionStyle {
    let fallback = || {
        DimensionStyle::new(
            ScaleState::NeverSet,
            Unit::Millimeter.default_format(),
            DimStandard::default(),
        )
    };
    model
        .group(group)
        .map_or_else(fallback, DimensionStyle::from)
        .on_user_unit(page_user_unit(core, page))
}

/// The layer `group` draws on, created on its first ce dimension.
fn group_layer(
    core: &mut SessionCore,
    model: &mut DimensionModel,
    group: GroupId,
    objects: &mut Vec<ObjectWrite>,
) -> Result<ObjId, E> {
    if let Some(id) = model.group(group).and_then(|g| g.ocg) {
        return Ok(id);
    }
    let id = alloc_id(core)?;
    let name = model
        .group(group)
        .map_or_else(|| "Dimensions".to_owned(), |g| g.name.clone());
    objects.push(created(id, build_ocg(&name)));
    if let Some(g) = model.group_mut(group) {
        g.ocg = Some(id);
    }
    Ok(id)
}

/// Delete a ce dimension: its annotation, its appearance and its record, as
/// one command. The ce dimensions its removal detached.
///
/// # Errors
///
/// As `pdfcer_core::edit::DimensionsMut::delete_dimension`.
pub fn delete_dimension<H: SessionHost + ?Sized>(
    host: &mut H,
    dimension: DimensionId,
) -> Result<Vec<Resolved>, E> {
    let core = host.core();
    let mut model = open_model(core)?;
    let missing = || E::no_dimension(dimension);
    let record = model.dimension(dimension).ok_or_else(missing)?;
    let annot_id = record.annot.ok_or_else(missing)?;
    let ap_id = record.ap.filter(|id| core.resolves_to_stream(*id));
    if let Some(id) = core.first_in_page_tree(&[annot_id])? {
        return Err(E::FieldObjectIsInPageTree {
            name: "the ce dimension".to_owned(),
            object: id.num,
        });
    }

    let page_id = core
        .value(annot_id)
        .and_then(Object::as_dict)
        .and_then(|d| d.get(b"P").and_then(Object::as_reference))
        .ok_or_else(missing)?;
    let Some(Object::Dict(page)) = core.value(page_id) else {
        return Err(E::NotADictionary {
            id: page_id,
            key: "Annots",
        });
    };
    let mut page = page.clone();
    let mut objects = vec![match remove_from_annots(core, &mut page, &[annot_id]) {
        Some(shared) => shared,
        None => core.dict_write(page_id, page),
    }];

    let detached = detach_for_delete(core, &mut model, dimension);
    model.remove_dimension(dimension);
    objects.push(catalog_write(core, &model)?);
    let removals = std::iter::once(annot_id)
        .chain(ap_id)
        .filter(|id| core.base.get(*id).is_some() || core.state.contains_key(id))
        .map(|id| Removal {
            id,
            was_deleted: core.deleted.contains(&id),
            is_deleted: true,
        })
        .collect();
    commit(host, CommandKind::DeleteDimension, objects, removals);
    Ok(detached)
}

/// Move a ce dimension's line and label without changing what it measures.
///
/// # Errors
///
/// As `pdfcer_core::edit::DimensionsMut::place_dimension`.
pub fn place_dimension<H: SessionHost + ?Sized>(
    host: &mut H,
    dimension: DimensionId,
    offset: f64,
    text_along: f64,
) -> Result<(), E> {
    let core = host.core();
    let mut model = open_model(core)?;
    let record = model
        .dimension_mut(dimension)
        .ok_or(E::no_dimension(dimension))?;
    refuse_locked(core, record.annot)?;
    if record.kind.is_centre_geometry() {
        return Err(E::CentreGeometryHasNoLabel { id: dimension.0 });
    }
    place(&mut record.kind, offset, text_along);
    commit_model(host, &model, &[dimension], CommandKind::PlaceDimension)
}

/// Put `kind`'s line at `offset` and its label at `text_along`.
fn place(kind: &mut DimensionKind, to: f64, along: f64) {
    match kind {
        DimensionKind::CentreLine { .. } | DimensionKind::CentreMark { .. } => {}
        DimensionKind::Linear {
            offset, text_along, ..
        }
        | DimensionKind::Perimeter {
            offset, text_along, ..
        } => {
            *offset = to;
            *text_along = along;
        }
        // The sign of an angular drag is which way the operator pulled, not a
        // negative arc.
        DimensionKind::Angular {
            radius, text_along, ..
        } => {
            *radius = to.abs().max(MIN_DIMENSION_ARC_RADIUS);
            *text_along = along;
        }
        // Circular placement is polar: the second number is the leader angle
        // in degrees, the first the label's distance from the rim. Past the
        // far rim (a diameter) or the centre (a radius) the leader would cross
        // itself, so the distance is clamped.
        DimensionKind::Circular {
            fit,
            show_diameter,
            leader_angle,
            text_distance,
            ..
        } => {
            let floor = if *show_diameter {
                -2.0 * fit.radius
            } else {
                -fit.radius
            };
            if along.is_finite() {
                *leader_angle = along.rem_euclid(360.0);
            }
            *text_distance = to.is_finite().then(|| to.max(floor));
        }
    }
}

/// The next object id, for an object about to be created.
fn alloc_id(core: &mut SessionCore) -> Result<ObjId, E> {
    let number = core.alloc_number().ok_or(E::ObjectNumbersExhausted)?;
    Ok(ObjId::new(number, 0))
}

/// The write creating `id` as `value`.
fn created(id: ObjId, value: Object) -> ObjectWrite {
    ObjectWrite {
        id,
        before: None,
        after: Some(value),
    }
}

fn commit<H: SessionHost + ?Sized>(
    host: &mut H,
    kind: CommandKind,
    objects: Vec<ObjectWrite>,
    removals: Vec<Removal>,
) {
    apply::commit(
        host,
        Command {
            kind,
            objects,
            removals,
            trailer: None,
        },
    );
}
